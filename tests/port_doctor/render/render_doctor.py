#!/usr/bin/python3
"""Offscreen golden renderer for the CachyOS Port Doctor frontend.

Boots the real Port Doctor host (HostBridge + HostConfig + CachyPortDoctor.qml
via app.build_engine) against tests/port_doctor/fake_scanner.py and renders the
eight pages plus the three topology modes to docs/evidence/screens/.

Usage (from the repo root):
    QT_QPA_PLATFORM=offscreen PYTHONDONTWRITEBYTECODE=1 \
        /usr/bin/python3 -B tests/port_doctor/render/render_doctor.py

Everything that could write near the user's home is redirected into a
TemporaryDirectory (CACHY_PORTS_CONFIG_DIR, XDG_* dirs, QML disk cache off).
FAKE_SCANNER_LAN / FAKE_SCANNER_MACHINE carry the deterministic two-host
fake_scanner payloads with scannedAt pinned to a far-future timestamp so
Palette.ageText() always renders "just now" instead of a wall-clock age.

The script exits non-zero on failed state checks, unexpected image size,
non-deterministic errors, QML warnings or Qt warnings.
"""
import importlib.util
import json
import os
import stat
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
OUT_DIR = ROOT / "docs" / "evidence" / "screens"
SCANNER = ROOT / "tests" / "port_doctor" / "fake_scanner.py"
FIXED_SCANNED_AT = "2099-01-01T00:00:00+00:00"
FIXED_BUTTON_LABEL = "just now"  # P.ageText(FIXED_SCANNED_AT) before 2099

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
os.environ["QML_DISABLE_DISK_CACHE"] = "1"
os.environ["CACHY_PORTS_NO_TRAY"] = "1"
os.environ["CACHY_PORTS_SCANNER"] = str(SCANNER)

sys.path.insert(0, str(ROOT / "src"))

from PySide6.QtCore import QEventLoop, QTimer, QtMsgType, qInstallMessageHandler  # noqa: E402
from PySide6.QtGui import QImage  # noqa: E402
from PySide6.QtQuick import QQuickWindow  # noqa: F401,E402  (registers grabWindow wrapper)
from PySide6.QtWidgets import QApplication  # noqa: E402

from cachy_port_doctor.app import (  # noqa: E402
    HostBridge,
    build_engine,
    scanner_path,
)
from cachy_port_doctor.config import HostConfig, config_dir  # noqa: E402


# --------------------------------------------------------------- fixtures

def load_fake_scanner():
    spec = importlib.util.spec_from_file_location("port_doctor_fake_scanner", SCANNER)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def write_override_fixtures(tmp: Path) -> tuple[Path, Path]:
    fake = load_fake_scanner()
    lan = json.loads(json.dumps(fake.LAN))
    lan["scannedAt"] = FIXED_SCANNED_AT

    # Deterministic machine payload for the Machine page: keep the base
    # fake_scanner record (hostname cachy-lab, python3 :8080, 1.1.1.1:443)
    # and add the scope/remoteKind fields the real scanner emits plus two
    # more listeners/connections so every machine-page region is populated.
    machine = json.loads(json.dumps(fake.MACHINE))
    machine["scannedAt"] = FIXED_SCANNED_AT
    machine["listeners"] = [
        {"ip": "0.0.0.0", "port": 22, "proto": "tcp", "family": "ipv4",
         "pid": 812, "process": "sshd", "user": "root", "service": "ssh",
         "class": "remote", "scope": "all interfaces"},
        {"ip": "0.0.0.0", "port": 8080, "proto": "tcp", "family": "ipv4",
         "pid": 4242, "process": "python3", "user": "demo", "service": "http-alt",
         "class": "web", "scope": "all interfaces"},
        {"ip": "127.0.0.1", "port": 631, "proto": "tcp", "family": "ipv4",
         "pid": 900, "process": "cupsd", "user": "root", "service": "ipp",
         "class": "print", "scope": "loopback only"},
    ]
    machine["connections"] = [
        {"localIp": "192.168.1.10", "localPort": 50000, "remoteIp": "192.168.1.1",
         "remotePort": 53, "state": "established", "proto": "udp", "pid": 700,
         "process": "systemd-resolve", "user": "systemd-resolve",
         "remoteKind": "lan", "remoteName": "router.local"},
        {"localIp": "192.168.1.10", "localPort": 50001, "remoteIp": "1.1.1.1",
         "remotePort": 443, "state": "established", "proto": "tcp", "pid": 4242,
         "process": "python3", "user": "demo",
         "remoteKind": "internet", "remoteName": ""},
        {"localIp": "127.0.0.1", "localPort": 51234, "remoteIp": "127.0.0.1",
         "remotePort": 631, "state": "established", "proto": "tcp", "pid": 900,
         "process": "cupsd", "user": "root",
         "remoteKind": "loopback", "remoteName": ""},
    ]
    machine["stats"] = {"listeners": 3, "connections": 3}

    lan_path = tmp / "lan.json"
    machine_path = tmp / "machine.json"
    lan_path.write_text(json.dumps(lan), encoding="utf-8")
    machine_path.write_text(json.dumps(machine), encoding="utf-8")
    return lan_path, machine_path


# ---------------------------------------------------------------- checks

def check(condition, message):
    if not condition:
        raise AssertionError(message)


def qval(value):
    return value.toVariant() if hasattr(value, "toVariant") else value


def pump(ms):
    loop = QEventLoop()
    timer = QTimer()
    timer.setSingleShot(True)
    timer.timeout.connect(loop.quit)
    timer.start(ms)
    loop.exec()


def wait_until(predicate, timeout_ms=8000, interval_ms=20):
    deadline = time.monotonic() + timeout_ms / 1000.0
    while time.monotonic() < deadline:
        if predicate():
            return True
        pump(interval_ms)
    return bool(predicate())


def gather_texts(item, out):
    for child in item.childItems():
        try:
            visible = child.property("visible")
        except Exception:  # noqa: BLE001 - non-visual helper items
            visible = True
        if visible is False:
            continue
        text = child.property("text")
        if isinstance(text, str) and text != "":
            out.append(text)
        gather_texts(child, out)
    return out


def visible_texts(win):
    return gather_texts(win.contentItem(), [])


def expect_texts(texts, include=(), exclude=(), substrings=()):
    have = set(texts)
    joined = "\n".join(texts)
    for text in include:
        check(text in have, "missing visible text %r" % (text,))
    for text in exclude:
        check(text not in have, "unexpected visible text %r" % (text,))
    for sub in substrings:
        check(sub in joined, "missing visible substring %r" % (sub,))


# ------------------------------------------------------------- app helpers

def find_app_view(win):
    stack = [win.contentItem()]
    while stack:
        item = stack.pop()
        if item is None:
            continue
        try:
            page = item.property("page")
            topo = item.property("topoMode")
            hosts = item.property("visibleHosts")
        except Exception:  # noqa: BLE001
            page = topo = hosts = None
        if isinstance(page, str) and isinstance(topo, str) and hosts is not None:
            return item
        stack.extend(item.childItems())
    return None


def root_snapshot(win):
    return {
        "title": win.property("title"),
        "width": win.property("width"),
        "height": win.property("height"),
        "minimumWidth": win.property("minimumWidth"),
        "minimumHeight": win.property("minimumHeight"),
        "hostsAll": len(qval(win.property("hostsAll")) or []),
        "onlineCount": win.property("onlineCount"),
        "openPorts": win.property("openPorts"),
        "listeners": len(qval(win.property("listeners")) or []),
        "connections": len(qval(win.property("connections")) or []),
        "history": len(qval(win.property("history")) or []),
        "scanning": win.property("scanning"),
        "lanFailed": win.property("lanFailed"),
        "machineFailed": win.property("machineFailed"),
        "lanScannedAt": win.property("lanScannedAt"),
        "machineScannedAt": win.property("machineScannedAt"),
        "machineHostname": win.property("machineHostname"),
        "profile": win.property("profile"),
    }


def check_common(snap, texts):
    check(snap["title"] == "Port Doctor", "unexpected title %r" % (snap["title"],))
    check(snap["width"] == 1280 and snap["height"] == 820,
          "window is %rx%r, expected 1280x820" % (snap["width"], snap["height"]))
    check(snap["minimumWidth"] == 1080 and snap["minimumHeight"] == 680,
          "minimum size %rx%r != 1080x680" % (snap["minimumWidth"], snap["minimumHeight"]))
    check(snap["hostsAll"] == 2 and snap["onlineCount"] == 2 and snap["openPorts"] == 3,
          "unexpected LAN fixture state: %r" % (snap,))
    check(snap["listeners"] == 3 and snap["connections"] == 3,
          "unexpected machine fixture state: %r" % (snap,))
    check(snap["history"] == 1, "history length %r != 1" % (snap["history"],))
    check(snap["scanning"] is False, "LAN scan should be idle before capture")
    check(snap["lanFailed"] is False and snap["machineFailed"] is False,
          "scan failure flags set: %r" % (snap,))
    check(snap["lanScannedAt"] == FIXED_SCANNED_AT and snap["machineScannedAt"] == FIXED_SCANNED_AT,
          "scannedAt not pinned: %r / %r" % (snap["lanScannedAt"], snap["machineScannedAt"]))
    expect_texts(
        texts,
        include=["Port Doctor", "192.168.1.0/24", "2 hosts · 3 open ports · " + FIXED_BUTTON_LABEL,
                 "Network Map", "Devices", "Open Ports", "Services", "cachy-lab",
                 "Vulnerabilities", "History", "Settings", "Standard Scan", FIXED_BUTTON_LABEL],
        substrings=["LAST SCAN"],
    )


def check_topology_map(texts, app):
    check(app.property("page") == "topology" and app.property("topoMode") == "map",
          "router is not on topology/map")
    expect_texts(
        texts,
        include=["Map", "List", "Table", "Devices on Your Network", "2 devices",
                 "router", "192.168.1.1", "cachy-lab", "192.168.1.10",
                 "TestNet", "Test", "Online", "All  2", "Online  2", "Offline  0",
                 "With Open Ports  2", "just now"],
    )


def check_topology_list(texts, app):
    check(app.property("page") == "topology" and app.property("topoMode") == "list",
          "router is not on topology/list")
    expect_texts(
        texts,
        include=["192.168.1.1", "router", "2 open", "192.168.1.10", "cachy-lab", "1 open"],
        exclude=["Devices on Your Network", "IP ADDRESS"],
    )


def check_topology_table(texts, app):
    check(app.property("page") == "topology" and app.property("topoMode") == "table",
          "router is not on topology/table")
    expect_texts(
        texts,
        include=["IP ADDRESS ▲", "DEVICE NAME", "VENDOR", "OPEN PORTS", "LAST SEEN", "STATUS",
                 "router", "cachy-lab", "TestNet", "Test", "Online", "just now"],
        exclude=["Devices on Your Network"],
    )


def check_devices(texts, app):
    check(app.property("page") == "devices", "router is not on devices")
    expect_texts(
        texts,
        include=["Devices on Your Network", "2 devices", "All  2", "Online  2",
                 "Offline  0", "With Open Ports  2",
                 "router", "cachy-lab", "TestNet", "Test", "Online", "just now"],
        exclude=["Map", "List", "Table"],
    )


def check_ports(texts, app):
    check(app.property("page") == "ports", "router is not on ports")
    expect_texts(
        texts,
        include=["Open Ports", "3 listening services found", "PORT ▲", "SERVICE", "APPLICATION", "CLASS",
                 "HOST", "DEVICE", "http", "https", "ssh", "80", "443", "22",
                 "192.168.1.1", "192.168.1.10", "router", "cachy-lab", "web", "remote"],
    )


def check_services(texts, app):
    check(app.property("page") == "services", "router is not on services")
    expect_texts(
        texts,
        include=["Services", "http", "https", "ssh",
                 "1 host · port 80", "1 host · port 443", "1 host · port 22",
                 "192.168.1.1", "192.168.1.10"],
        substrings=["3 distinct services"],
    )


def check_machine(texts, app):
    check(app.property("page") == "machine", "router is not on machine")
    expect_texts(
        texts,
        include=["cachy-lab", "live · just now", "LISTENING", "TALKING", "LAN PEERS",
                 "LISTENING · 3", "TALKING TO · 3", "8080", "http-alt",
                 "22", "ssh", "631", "ipp", "LAN", "local",
                 "systemd-resolve", "router:53", "1.1.1.1:443", "127.0.0.1:631",
                 "INTERNET", "LOOPBACK", "1 lan", "1 internet", "1 loopback"],
        substrings=["python3"],
    )


def check_watch(texts, app):
    check(app.property("page") == "watch", "router is not on watch")
    expect_texts(
        texts,
        include=["Vulnerabilities", "0 observations"],
        substrings=["Connect-scan observations", "Nothing stands out in the latest scan."],
    )


def check_history(texts, app):
    check(app.property("page") == "history", "router is not on history")
    expect_texts(
        texts,
        include=["History", "TIME", "PROFILE", "HOSTS",
                 "OPEN PORTS", "CHANGES", "DURATION", "2099-01-01 00:00:00", "Standard", "2", "3", "0.0 s"],
        substrings=["kept in memory for this session"],
    )


def check_settings(texts, app):
    check(app.property("page") == "settings", "router is not on settings")
    expect_texts(
        texts,
        include=["Settings", "Scan profile", "Standard Scan", "Quick Scan",
                 "Common ports, fast", "Discovery ports only, fastest", "Automatic rescan interval",
                 "Network sources", "Test Connections", "User rules & privacy",
                 "Port Doctor 0.5.0 · CachyOS KDE Suite (cachy-ports)"],
        substrings=["currently 5 min (300s)"],
    )


STATES = [
    {"name": "topology-map", "file": "port-doctor-topology-map.png",
     "page": "topology", "topoMode": "map", "check": check_topology_map},
    {"name": "topology-list", "file": "port-doctor-topology-list.png",
     "page": "topology", "topoMode": "list", "check": check_topology_list},
    {"name": "topology-table", "file": "port-doctor-topology-table.png",
     "page": "topology", "topoMode": "table", "check": check_topology_table},
    {"name": "devices", "file": "port-doctor-devices.png",
     "page": "devices", "topoMode": "map", "check": check_devices},
    {"name": "ports", "file": "port-doctor-ports.png",
     "page": "ports", "topoMode": "map", "check": check_ports},
    {"name": "services", "file": "port-doctor-services.png",
     "page": "services", "topoMode": "map", "check": check_services},
    {"name": "machine", "file": "port-doctor-machine.png",
     "page": "machine", "topoMode": "map", "check": check_machine},
    {"name": "watch", "file": "port-doctor-watch.png",
     "page": "watch", "topoMode": "map", "check": check_watch},
    {"name": "history", "file": "port-doctor-history.png",
     "page": "history", "topoMode": "map", "check": check_history},
    {"name": "settings", "file": "port-doctor-settings.png",
     "page": "settings", "topoMode": "map", "check": check_settings},
]


# ---------------------------------------------------------------- runtime

qt_warnings = []


def qt_message_handler(mode, context, message):
    if mode in (QtMsgType.QtWarningMsg, QtMsgType.QtCriticalMsg, QtMsgType.QtFatalMsg):
        qt_warnings.append(message)
        print("QT WARNING: %s" % message, file=sys.stderr, flush=True)


def main():
    qInstallMessageHandler(qt_message_handler)
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    tmp = tempfile.TemporaryDirectory(prefix="cachy-port-doctor-render-")
    tmp_root = Path(tmp.name)
    config_home = tmp_root / "config"
    cache_home = tmp_root / "cache"
    data_home = tmp_root / "data"
    runtime_dir = tmp_root / "runtime"
    for directory in (config_home, cache_home, data_home, runtime_dir):
        directory.mkdir(parents=True, exist_ok=True)
    runtime_dir.chmod(stat.S_IRWXU)

    lan_path, machine_path = write_override_fixtures(tmp_root)
    os.environ["FAKE_SCANNER_LAN"] = str(lan_path)
    os.environ["FAKE_SCANNER_MACHINE"] = str(machine_path)
    os.environ["CACHY_PORTS_CONFIG_DIR"] = str(config_home / "cachy-ports")
    os.environ["XDG_CONFIG_HOME"] = str(config_home)
    os.environ["XDG_CACHE_HOME"] = str(cache_home)
    os.environ["XDG_DATA_HOME"] = str(data_home)
    os.environ["XDG_RUNTIME_DIR"] = str(runtime_dir)

    app = QApplication(["port-doctor-render"])
    app.setQuitOnLastWindowClosed(False)
    bridge = HostBridge(scanner_path(), False)
    config = HostConfig(config_dir())
    engine = build_engine(bridge, config)
    qml_warnings = []
    engine.warnings.connect(lambda ws: [qml_warnings.append(w.toString()) for w in ws])
    roots = engine.rootObjects()
    if not roots:
        print("ERROR: failed to load CachyPortDoctor.qml", file=sys.stderr)
        tmp.cleanup()
        return 1
    win = roots[0]
    if app.platformName() != "offscreen":
        print("ERROR: expected QT_QPA_PLATFORM=offscreen, got %r" % app.platformName(),
              file=sys.stderr)
        tmp.cleanup()
        return 1

    def booted():
        snap = root_snapshot(win)
        return (snap["hostsAll"] == 2 and snap["scanning"] is False
                and snap["history"] == 1 and snap["listeners"] == 3
                and snap["connections"] == 3 and snap["machineHostname"] == "cachy-lab")

    if not wait_until(booted, timeout_ms=10000):
        print("ERROR: Port Doctor did not finish its initial scans: %r" % (root_snapshot(win),),
              file=sys.stderr)
        tmp.cleanup()
        return 1
    app_view = find_app_view(win)
    if app_view is None:
        print("ERROR: AppView item not found in the window tree", file=sys.stderr)
        tmp.cleanup()
        return 1
    pump(200)

    failures = []
    results = []
    for state in STATES:
        name = state["name"]
        try:
            win.setPage(state["page"])
            app_view.setProperty("topoMode", state["topoMode"])
            app_view.setProperty("searchText", "")
            app_view.setProperty("selectedIp", "")
            # Outlast the 80-110 ms color transitions and let the map canvas repaint.
            pump(320)
            if not wait_until(booted, timeout_ms=4000):
                raise AssertionError("scan state changed while preparing %s" % name)

            snap = root_snapshot(win)
            texts = visible_texts(win)
            check_common(snap, texts)
            state["check"](texts, app_view)
            check(
                (win.property("width") == 1280 and win.property("height") == 820),
                "window resized to %rx%r" % (win.property("width"), win.property("height")),
            )

            img = win.grabWindow()
            check(not img.isNull(), "grabWindow() returned a null image")
            check(img.width() == 1280 and img.height() == 820,
                  "grabbed %dx%d, expected 1280x820" % (img.width(), img.height()))
            out = OUT_DIR / state["file"]
            check(bool(img.save(str(out), "PNG")), "could not save %s" % out)
            check(out.is_file() and out.stat().st_size > 0, "saved PNG is empty: %s" % out)
            saved = QImage(str(out))
            check(not saved.isNull(), "saved PNG is unreadable: %s" % out)
            check(saved.width() == 1280 and saved.height() == 820,
                  "saved PNG is %dx%d, expected 1280x820" % (saved.width(), saved.height()))

            results.append((name, state["file"], saved.width(), saved.height()))
            print("OK   %-15s %-42s %dx%d %d bytes" % (
                name, str(out.relative_to(ROOT)), saved.width(), saved.height(),
                out.stat().st_size), flush=True)
        except Exception as exc:  # noqa: BLE001 - report every state, then fail
            failures.append("%s: %s" % (name, exc))
            print("FAIL %-15s %s" % (name, exc), file=sys.stderr, flush=True)

    # Stop the machine poll timer before tearing down the QProcess objects.
    win.setProperty("visible", False)
    pump(120)

    if qml_warnings:
        print("QML WARNINGS:", file=sys.stderr)
        for warning in qml_warnings:
            print("  %s" % warning, file=sys.stderr)
    if qt_warnings:
        print("QT WARNINGS (%d):" % len(qt_warnings), file=sys.stderr)
        for warning in qt_warnings:
            print("  %s" % warning, file=sys.stderr)
    if failures:
        print("FAILED: %d state(s)" % len(failures), file=sys.stderr)
        return 1
    if qml_warnings or qt_warnings:
        print("FAILED: warnings were emitted during rendering", file=sys.stderr)
        return 1

    print("RENDERED %d/%d screenshots -> %s (no QML/Qt warnings)" % (
        len(results), len(STATES), OUT_DIR.relative_to(ROOT)), flush=True)
    del win, app_view, roots, engine, bridge, config
    pump(50)
    tmp.cleanup()
    return 0


if __name__ == "__main__":
    sys.exit(main())
