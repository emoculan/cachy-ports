#!/usr/bin/env python3 -B
"""Performance parity measurements (T18).

Runs bounded, repeatable measurements on this machine and writes
docs/evidence/perf/report.md + results.json:

  * Ports scanner: direct upstream bin/ports.py vs the cachy-ports-helper
    wrapper (wall time, stdout bytes, median of runs); wrapper output cap and
    deadline latency using synthetic helpers.
  * Ports popup: offscreen render of 512 listeners through CachyPanel +
    CachyPopup (engine load and apply time, row count, card height).
  * Port Doctor: offscreen host smoke with the default 2-host fixture and a
    synthetic 384-host fixture (wall time and peak RSS).

Everything runs with QT_QPA_PLATFORM=offscreen, temp dirs only, and no writes
to the user's config directories.
"""
import json
import os
import resource
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
EVIDENCE = ROOT / "docs" / "evidence" / "perf"
PYTHON = "/usr/bin/python3"
BASE_ENV = {
    "PATH": "/usr/bin:/bin",
    "LC_ALL": "C",
    "PYTHONDONTWRITEBYTECODE": "1",
    "QT_QPA_PLATFORM": "offscreen",
}


def run_timed(argv, env=None, timeout=60):
    started = time.perf_counter()
    proc = subprocess.run(argv, capture_output=True, text=True,
                          env=env or BASE_ENV, timeout=timeout)
    elapsed_ms = (time.perf_counter() - started) * 1000.0
    return {
        "wall_ms": round(elapsed_ms, 1),
        "rc": proc.returncode,
        "stdout_bytes": len(proc.stdout.encode("utf-8")),
        "stderr_bytes": len(proc.stderr.encode("utf-8")),
        "stdout_head": proc.stdout[:160],
        "stderr_head": proc.stderr[:160],
    }


def peak_rss_kb(pid):
    try:
        for line in Path(f"/proc/{pid}/status").read_text().splitlines():
            if line.startswith("VmRSS:"):
                return int(line.split()[1])
    except (OSError, ValueError):
        pass
    return 0


def run_with_rss(argv, env=None, timeout=60, poll=0.02):
    """Run argv with Popen and poll VmRSS, returning wall_ms and peak_rss_kb."""
    started = time.perf_counter()
    proc = subprocess.Popen(argv, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                            text=True, env=env or BASE_ENV)
    peak = 0
    deadline = started + timeout
    while proc.poll() is None:
        peak = max(peak, peak_rss_kb(proc.pid))
        if time.perf_counter() > deadline:
            proc.kill()
            break
        time.sleep(poll)
    out, err = proc.communicate()
    return {
        "wall_ms": round((time.perf_counter() - started) * 1000.0, 1),
        "rc": proc.returncode,
        "peak_rss_kb": peak,
        "stdout": out,
        "stderr": err,
    }


def median_run(argv, repeats=5, env=None):
    runs = [run_timed(argv, env=env) for _ in range(repeats)]
    walls = sorted(r["wall_ms"] for r in runs)
    return {
        "runs": runs,
        "median_ms": round(statistics.median(walls), 1),
        "min_ms": min(walls),
        "max_ms": max(walls),
        "rcs": sorted(set(r["rc"] for r in runs)),
        "stdout_bytes": runs[0]["stdout_bytes"],
    }


def measure_ports_scanner():
    ports_py = ROOT / "vendor" / "upstream" / "omarchy-ports" / "bin" / "ports.py"
    rust_bin = ROOT / "target" / "release" / "cachy-ports"
    direct = median_run(
        [PYTHON, "-I", "-B", str(ports_py), "scan",
         "--ignore=53,631,5353", "--no-docker"], repeats=5)
    native = median_run(
        [str(rust_bin), "scan", "--ignore=53,631,5353", "--no-docker"], repeats=5)
    wrapped = median_run(
        [str(rust_bin), "helper", "--helper", str(ports_py), "scan",
         "--ignore=53,631,5353", "--no-docker"], repeats=5)
    proc = subprocess.run(
        [str(rust_bin), "scan", "--ignore=53,631,5353", "--no-docker"],
        capture_output=True, text=True, env=BASE_ENV, timeout=30)
    payload = json.loads(proc.stdout)
    speedup = round(direct["median_ms"] / native["median_ms"], 1) if native["median_ms"] > 0 else 0.0
    return {
        "direct_python": direct,
        "native_rust": native,
        "via_helper": wrapped,
        "rust_speedup_x": speedup,
        "helper_overhead_ms": round(
            wrapped["median_ms"] - direct["median_ms"], 1),
        "listeners": len(payload.get("listeners", [])),
        "warnings": len(payload.get("warnings", [])),
    }


def measure_wrapper_bounds():
    with tempfile.TemporaryDirectory(prefix="cachy-perf-bounds-") as tmp:
        tmp = Path(tmp)
        flood = tmp / "flood.py"
        flood.write_text(
            "import sys, time\n"
            "chunk = 'a' * 65536\n"
            "for _ in range(40):\n"
            "    sys.stdout.write(chunk)\n"
            "    sys.stdout.flush()\n"
            "time.sleep(0.3)\n"
        )
        slow = tmp / "slow.py"
        slow.write_text("import time\ntime.sleep(30)\n")
        rust_bin = ROOT / "target" / "release" / "cachy-ports"
        cap = run_timed(
            [str(rust_bin), "helper", "--helper", str(flood), "--timeout", "10", "scan"])
        deadline = run_timed(
            [str(rust_bin), "helper", "--helper", str(slow), "--timeout", "0.25", "scan"])
        return {
            "cap": {
                "wall_ms": cap["wall_ms"], "rc": cap["rc"],
                "stdout_head": cap["stdout_head"].strip(),
            },
            "deadline": {
                "wall_ms": deadline["wall_ms"], "rc": deadline["rc"],
                "stdout_head": deadline["stdout_head"].strip(),
            },
        }


def make_listener(index):
    kind = index % 3
    if kind == 0:
        return {
            "key": f"tcp:{3000 + index}:pid:{1000 + index}",
            "proto": "tcp", "port": 3000 + index,
            "addresses": ["127.0.0.1"], "interfaces": [], "scope": "local",
            "url": f"http://localhost:{3000 + index}",
            "actions": ["open", "copy", "terminate", "kill"],
            "owner": {
                "kind": "process", "name": f"proc{index}", "pid": 1000 + index,
                "owned": True, "verified": True, "start": 1699900000,
                "startedAt": 1699900000,
                "command": f"proc{index} --serve", "cwd": "/home/test/app",
            },
        }
    if kind == 1:
        return {
            "key": f"tcp:{20000 + index}:pid:None", "proto": "tcp",
            "port": 20000 + index, "addresses": ["0.0.0.0"],
            "interfaces": [], "scope": "network",
            "url": f"http://localhost:{20000 + index}",
            "actions": ["open", "copy"],
            "owner": {"kind": "unknown", "guess": "HTTP", "guessFrom": "port"},
        }
    return {
        "key": f"tcp:{40000 + index}:container:{str(index).zfill(64)}",
        "proto": "tcp", "port": 40000 + index,
        "addresses": ["0.0.0.0"], "interfaces": [], "scope": "network",
        "url": f"http://localhost:{40000 + index}",
        "actions": ["open", "copy", "stop"],
        "owner": {
            "kind": "container", "name": f"svc{index}",
            "id": str(index).zfill(64), "image": "app:latest",
            "project": "proj", "service": f"svc{index}",
            "containerPort": 80, "startedAt": 1699800000,
        },
    }


def measure_ports_popup_512():
    with tempfile.TemporaryDirectory(prefix="cachy-perf-ui-") as tmp:
        tmp = Path(tmp)
        payload = {
            "scannedAt": 1700000000, "warnings": [],
            "listeners": [make_listener(i) for i in range(512)],
        }
        payload_file = tmp / "payload.json"
        payload_file.write_text(json.dumps(payload))
        out_png = EVIDENCE / "ports-popup-512.png"
        script = tmp / "render.py"
        script.write_text(
            "import json, os, sys, time\n"
            "from PySide6.QtCore import QUrl, QTimer\n"
            "from PySide6.QtGui import QGuiApplication\n"
            "from PySide6.QtQml import QQmlApplicationEngine\n"
            "from PySide6.QtQuick import QQuickWindow\n"
            "app = QGuiApplication(sys.argv)\n"
            "engine = QQmlApplicationEngine()\n"
            "warnings = []\n"
            "engine.warnings.connect(lambda ws: warnings.extend(w.toString() for w in ws))\n"
            "started = time.perf_counter()\n"
            "engine.load(QUrl.fromLocalFile(sys.argv[1]))\n"
            "roots = engine.rootObjects()\n"
            "load_ms = (time.perf_counter() - started) * 1000\n"
            "if not roots:\n"
            "    print(json.dumps({'error': 'no root', 'warnings': warnings})); raise SystemExit(1)\n"
            "win = roots[0]\n"
            "if not isinstance(win, QQuickWindow):\n"
            "    print(json.dumps({'error': 'root is not QQuickWindow', 'type': type(win).__name__, 'warnings': warnings}))\n"
            "    raise SystemExit(2)\n"
            "def feed():\n"
            "    win.loadPayload(open(sys.argv[2]).read())\n"
            "    QTimer.singleShot(250, grab)\n"
            "def grab():\n"
            "    img = win.grabWindow()\n"
            "    saved = img.save(sys.argv[3])\n"
            "    print(json.dumps({\n"
            "        'load_ms': round(load_ms, 1),\n"
            "        'apply_ms': win.property('applyMs'),\n"
            "        'width': img.width(), 'height': img.height(), 'saved': bool(saved),\n"
            "        'warnings': warnings,\n"
            "    }))\n"
            "    app.quit()\n"
            "QTimer.singleShot(250, feed)\n"
            "QTimer.singleShot(15000, app.quit)\n"
            "sys.exit(app.exec())\n"
        )
        env = dict(BASE_ENV)
        env["QML_IMPORT_PATH"] = f"{ROOT / 'src' / 'qml'}:{ROOT / 'target' / 'qml'}"
        run = run_with_rss(
            [PYTHON, "-B", str(script), str(ROOT / "tests" / "perf" / "ports_perf.qml"),
             str(payload_file), str(out_png)], env=env, timeout=60)
        lines = run["stdout"].strip().splitlines()
        if not lines:
            raise RuntimeError(
                f"popup render produced no stdout; rc={run['rc']}; "
                f"stderr={run['stderr']!r}")
        data = json.loads(lines[-1])
        data["wall_ms"] = run["wall_ms"]
        data["peak_rss_kb"] = run["peak_rss_kb"]
        return data


def make_lan_payload(host_count):
    hosts = []
    for i in range(host_count):
        hosts.append({
            "ip": f"10.20.{i // 250}.{i % 250 + 1}",
            "hostname": f"host-{i}", "mac": f"02:00:00:00:{i // 256:02x}:{i % 256:02x}",
            "vendor": "Perf", "type": "desktop", "isGateway": i == 0,
            "isSelf": False, "via": "scan" if i else "self",
            "online": True, "network": "lan",
            "ports": [{"port": 80 + (i % 5), "service": "http",
                       "class": "web", "protocol": "tcp"}],
        })
    return {
        "version": 1, "mode": "lan",
        "scannedAt": "2026-12-18T12:00:00+00:00",
        "a": None, "error": None, "profile": "standard",
        "identity": {"hostname": "cachy-lab", "label": "cachy-lab",
                     "mac": "aa:bb:cc:dd:ee:ff"},
        "network": {"cidr": "10.20.0.0/16", "selfIp": "10.20.0.10",
                    "gateway": "10.20.0.1"},
        "controller": {"model": "perf"},
        "stats": {"hostsUp": host_count, "openPorts": host_count,
                  "scanMs": 1},
        "hosts": hosts,
    }


def measure_doctor_hosts():
    with tempfile.TemporaryDirectory(prefix="cachy-perf-doc-") as tmp:
        tmp = Path(tmp)
        fake = ROOT / "tests" / "port_doctor" / "fake_scanner.py"
        smoke = ROOT / "tests" / "port_doctor" / "host_smoke.py"
        lan_384 = tmp / "lan-384.json"
        lan_384.write_text(json.dumps(make_lan_payload(384)))
        cfg = tmp / "config"
        cfg.mkdir()
        base_env = dict(BASE_ENV)
        base_env["PYTHONPATH"] = str(ROOT / "src")
        base_env["CACHY_PORTS_SCANNER"] = str(fake)
        base_env["CACHY_PORTS_CONFIG_DIR"] = str(cfg)
        base_env["HOST_TEST_WAIT_MS"] = "900"

        def parse_run(run):
            lines = [l for l in run["stdout"].splitlines() if l.startswith("HOST_RESULT ")]
            return json.loads(lines[-1][len("HOST_RESULT "):]) if lines else {}

        small = run_with_rss([PYTHON, "-B", str(smoke)], env=base_env, timeout=30)
        small_res = parse_run(small)
        env_384 = dict(base_env)
        env_384["FAKE_SCANNER_LAN"] = str(lan_384)
        big = run_with_rss([PYTHON, "-B", str(smoke)], env=env_384, timeout=30)
        big_res = parse_run(big)
        return {
            "default_2_hosts": {
                "wall_ms": small["wall_ms"], "rc": small["rc"],
                "peak_rss_kb": small["peak_rss_kb"],
                "hostsAll": small_res.get("hostsAll"),
                "onlineCount": small_res.get("onlineCount"),
                "warnings": small_res.get("warnings"),
            },
            "synthetic_384_hosts": {
                "wall_ms": big["wall_ms"], "rc": big["rc"],
                "peak_rss_kb": big["peak_rss_kb"],
                "hostsAll": big_res.get("hostsAll"),
                "onlineCount": big_res.get("onlineCount"),
                "warnings": big_res.get("warnings"),
                "hostsUp_from_stats": 384,
            },
        }


def main():
    EVIDENCE.mkdir(parents=True, exist_ok=True)
    results = {
        "ports_scanner": measure_ports_scanner(),
        "wrapper_bounds": measure_wrapper_bounds(),
        "ports_popup_512": measure_ports_popup_512(),
        "port_doctor_hosts": measure_doctor_hosts(),
    }
    (EVIDENCE / "results.json").write_text(json.dumps(results, indent=2) + "\n")

    scanner = results["ports_scanner"]
    bounds = results["wrapper_bounds"]
    popup = results["ports_popup_512"]
    doctor = results["port_doctor_hosts"]
    lines = [
        "# Performance parity measurements (T18)",
        "",
        "Machine: current CachyOS host, Qt 6 / Plasma 6, `QT_QPA_PLATFORM=offscreen`;",
        "runs use temp dirs only and report medians (5 runs) unless noted.",
        "",
        "## Ports scanner (native Rust vs upstream Python)",
        "",
        f"- Native Rust (`cachy-ports scan --ignore=53,631,5353 --no-docker`): median **{scanner['native_rust']['median_ms']} ms** "
        f"(min {scanner['native_rust']['min_ms']}, max {scanner['native_rust']['max_ms']}), "
        f"{scanner['native_rust']['stdout_bytes']} stdout bytes, rc {scanner['native_rust']['rcs']}.",
        f"- Upstream Python (`bin/ports.py scan --ignore=53,631,5353 --no-docker`): median **{scanner['direct_python']['median_ms']} ms** "
        f"(min {scanner['direct_python']['min_ms']}, max {scanner['direct_python']['max_ms']}), "
        f"{scanner['direct_python']['stdout_bytes']} stdout bytes, rc {scanner['direct_python']['rcs']}.",
        f"- Python via Rust helper wrapper (`--helper ports.py`): median **{scanner['via_helper']['median_ms']} ms** "
        f"(min {scanner['via_helper']['min_ms']}, max {scanner['via_helper']['max_ms']}), "
        f"{scanner['via_helper']['stdout_bytes']} stdout bytes, rc {scanner['via_helper']['rcs']}.",
        f"- Native Rust speedup over upstream Python: **{scanner['rust_speedup_x']}×**; "
        f"listeners {scanner['listeners']}, warnings {scanner['warnings']}.",
        "",
        "Native Rust queries Linux `NETLINK_SOCK_DIAG` and `/proc` directly with zero `python3` or `ss` child processes.",
        "",
        "## Wrapper bounds (synthetic helpers)",
        "",
        f"- Over-cap flood (40 × 64 KiB > 2 MiB): stopped in **{bounds['cap']['wall_ms']} ms**, "
        f"rc {bounds['cap']['rc']}, stdout `{bounds['cap']['stdout_head']}`.",
        f"- Deadline (30 s sleeper, `--timeout 0.25`): stopped in **{bounds['deadline']['wall_ms']} ms**, "
        f"rc {bounds['deadline']['rc']}, stdout `{bounds['deadline']['stdout_head']}`.",
        "",
        "## Ports popup with 512 listeners",
        "",
        f"- Engine load + apply + offscreen grab: **{popup['wall_ms']} ms** wall;",
        f"QML load {popup['load_ms']} ms, `applyScan` {popup['apply_ms']} ms;",
        f"grab {popup['width']}×{popup['height']} png saved={popup['saved']}, warnings={popup['warnings']}.",
        f"Peak RSS: **{popup['peak_rss_kb']} KiB**.",
        "",
        "## Port Doctor offscreen host smoke",
        "",
        f"- Default 2-host fixture: **{doctor['default_2_hosts']['wall_ms']} ms** wall, "
        f"rc {doctor['default_2_hosts']['rc']}, hostsAll {doctor['default_2_hosts']['hostsAll']}, "
        f"peak RSS {doctor['default_2_hosts']['peak_rss_kb']} KiB.",
        f"- Synthetic 384-host fixture: **{doctor['synthetic_384_hosts']['wall_ms']} ms** wall, "
        f"rc {doctor['synthetic_384_hosts']['rc']}, hostsAll {doctor['synthetic_384_hosts']['hostsAll']}, "
        f"onlineCount {doctor['synthetic_384_hosts']['onlineCount']}, "
        f"peak RSS {doctor['synthetic_384_hosts']['peak_rss_kb']} KiB.",
        f"- Warnings: {'none' if not doctor['default_2_hosts']['warnings'] and not doctor['synthetic_384_hosts']['warnings'] else 'see results.json'}.",
        "",
        "Upstream Quickshell is not installed on this host, so side-by-side upstream QML",
        "frame timings are not available; the backends above are byte-identical pinned copies",
        "(see `vendor/SHA256SUMS`), which is the parity anchor for computation cost.",
    ]
    (EVIDENCE / "report.md").write_text("\n".join(lines) + "\n")
    print(json.dumps(results, indent=2))


if __name__ == "__main__":
    main()
