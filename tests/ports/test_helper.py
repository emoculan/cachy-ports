#!/usr/bin/env python3
"""Tests for the Rust cachy-ports-helper runner (bounds, environment, argv, native scan)."""
import json
import os
import socket
import stat
import subprocess
import tempfile
import time
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
STDOUT_LIMIT = 2 * 1024 * 1024
MSG_SCAN_TIMEOUT = "The scan took too long, so it was stopped."
MSG_SCAN_CAP = "The scan printed too much output, so it was stopped."
MSG_ACTION_TIMEOUT = "That took too long, so it was stopped."
MSG_ACTION_CAP = "The action printed too much output, so it was stopped."


def find_bin() -> str:
    override = os.environ.get("CACHY_PORTS_BIN")
    if override and Path(override).is_file():
        return override
    for candidate in (
        ROOT / "target" / "release" / "cachy-ports",
        ROOT / "target" / "debug" / "cachy-ports",
    ):
        if candidate.is_file():
            return str(candidate)
    raise FileNotFoundError("cachy-ports Rust binary not found; run cargo build --release")


BIN = find_bin()


def _pid_is_alive(pid: int) -> bool:
    """Return False if PID is gone or already a dead zombie (Z/X/x)."""
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    try:
        stat_text = Path(f"/proc/{pid}/stat").read_text(encoding="utf-8")
    except OSError:
        return False
    rparen = stat_text.rfind(")")
    if rparen == -1:
        return True
    fields = stat_text[rparen + 2:].split()
    if fields and fields[0] in ("Z", "X", "x"):
        return False
    return True


def run_wrapper(args, env=None, timeout=20, executable=None):
    exe = executable or BIN
    argv = [exe, *args] if executable else [exe, "helper", *args]
    return subprocess.run(
        argv,
        capture_output=True, text=True, env=env, timeout=timeout,
    )


class HelperProcessTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(prefix="cachy-helper-")
        self.addCleanup(self.tmp.cleanup)
        self.dir = Path(self.tmp.name)

    def write_script(self, name, body):
        path = self.dir / name
        path.write_text("#!/usr/bin/env python3\n" + body)
        path.chmod(path.stat().st_mode | stat.S_IXUSR)
        return path

    def test_multicall_symlink_dispatch(self):
        link = self.dir / "cachy-ports-helper"
        link.symlink_to(BIN)
        res = run_wrapper(["--env-json"], env={"HOME": "/home/demo"}, executable=str(link))
        self.assertEqual(res.returncode, 0, res.stderr)
        data = json.loads(res.stdout)
        self.assertEqual(data["HOME"], "/home/demo")
        self.assertIn("DOCKER_HOST", data)

    def test_panel_env_json_probe(self):
        result = run_wrapper(["--panel-env-json"], env={
            "HOME": "/home/demo",
            "DOCKER_HOST": "unix:///run/x.sock",
            "DOCKER_CONTEXT": "ctx",
            "DOCKER_CONFIG": "/cfg",
            "CACHY_PORTS_HELPER": "/opt/helper",
            "CACHY_PORTS_PORTS_PY": "/opt/ports.py",
        })
        self.assertEqual(result.returncode, 0)
        self.assertEqual(json.loads(result.stdout), {
            "HOME": "/home/demo",
            "DOCKER_HOST": "unix:///run/x.sock",
            "DOCKER_CONTEXT": "ctx",
            "DOCKER_CONFIG": "/cfg",
            "CACHY_PORTS_HELPER": "/opt/helper",
            "CACHY_PORTS_PORTS_PY": "/opt/ports.py",
        })

    def test_native_rust_scan_in_process(self):
        result = run_wrapper(["scan", "--ignore=53,631,5353", "--no-docker"])
        self.assertEqual(result.returncode, 0, result.stderr)
        payload = json.loads(result.stdout)
        self.assertIsInstance(payload["scannedAt"], int)
        self.assertIsInstance(payload["listeners"], list)
        self.assertIsInstance(payload["warnings"], list)

    def test_child_runs_isolated_without_bytecode_and_argv_intact(self):
        script = self.write_script("probe.py", (
            "import json, sys\n"
            "print(json.dumps({'argv': sys.argv[1:], 'isolated': sys.flags.isolated,"
            " 'dont_write_bytecode': sys.flags.dont_write_bytecode}))\n"
        ))
        result = run_wrapper([
            "--helper", str(script), "scan", "--ignore=53,631,5353", "--no-docker",
        ])
        self.assertEqual(result.returncode, 0, result.stderr)
        payload = json.loads(result.stdout)
        self.assertEqual(payload["argv"], ["scan", "--ignore=53,631,5353", "--no-docker"])
        self.assertEqual(payload["isolated"], 1)
        self.assertEqual(payload["dont_write_bytecode"], 1)

    def test_environment_whitelist_reaches_child(self):
        script = self.write_script("env.py", (
            "import json, os\n"
            "print(json.dumps(dict(os.environ), sort_keys=True))\n"
        ))
        base = {"HOME": "/home/secret", "PATH": "/evil/bin", "PYTHONPATH": "/evil",
                "XDG_RUNTIME_DIR": "/run/user/1000"}
        cases = [
            ({**base, "DOCKER_HOST": "tcp://192.0.2.1:2375", "DOCKER_CONTEXT": "prod",
              "DOCKER_CONFIG": "/secret"},
             {"LC_ALL": "C", "PATH": "/usr/bin:/bin"}),
            ({**base, "DOCKER_HOST": "unix:///run/user/1000/docker.sock",
              "DOCKER_CONTEXT": "prod"},
             {"DOCKER_HOST": "unix:///run/user/1000/docker.sock",
              "LC_ALL": "C", "PATH": "/usr/bin:/bin"}),
            ({**base, "DOCKER_CONTEXT": "rootless", "DOCKER_CONFIG": "/tmp/cfg"},
             {"DOCKER_CONFIG": "/tmp/cfg", "DOCKER_CONTEXT": "rootless",
              "LC_ALL": "C", "PATH": "/usr/bin:/bin"}),
        ]
        for env, expected in cases:
            with self.subTest(env=env):
                result = run_wrapper(["--helper", str(script), "scan"], env=env)
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(json.loads(result.stdout), expected)

    def test_scan_timeout_kills_process_group(self):
        pidfile = self.dir / "child.pid"
        script = self.write_script("slow.py", (
            "import subprocess, time\n"
            "child = subprocess.Popen(['/bin/sleep', '30'])\n"
            f"open({str(pidfile)!r}, 'w').write(str(child.pid))\n"
            "time.sleep(30)\n"
        ))
        started = time.monotonic()
        result = run_wrapper(["--helper", str(script), "--timeout", "0.35", "scan"])
        elapsed = time.monotonic() - started
        self.assertEqual(result.returncode, 124)
        self.assertEqual(json.loads(result.stdout), {"error": MSG_SCAN_TIMEOUT})
        self.assertLess(elapsed, 3.0)
        child_pid = int(pidfile.read_text())
        deadline = time.monotonic() + 2.0
        alive = True
        while time.monotonic() < deadline:
            if not _pid_is_alive(child_pid):
                alive = False
                break
            time.sleep(0.05)
        self.assertFalse(alive, "grandchild survived the process-group kill")

    def test_action_timeout_payload(self):
        script = self.write_script("slow_action.py", "import time\ntime.sleep(5)\n")
        result = run_wrapper(["--helper", str(script), "--timeout", "0.25", "signal",
                              "--pid", "1", "--start", "1", "--signal", "term"])
        self.assertEqual(result.returncode, 124)
        self.assertEqual(json.loads(result.stdout),
                         {"ok": False, "error": MSG_ACTION_TIMEOUT})

    def test_timeout_env_override(self):
        script = self.write_script("slow_env.py", "import time\ntime.sleep(5)\n")
        env = dict(os.environ, CACHY_PORTS_HELPER_TIMEOUT="0.25")
        result = run_wrapper(["--helper", str(script), "scan"], env=env)
        self.assertEqual(result.returncode, 124)
        self.assertEqual(json.loads(result.stdout), {"error": MSG_SCAN_TIMEOUT})

    def test_deadline_applies_when_child_closes_output_streams(self):
        pidfile = self.dir / "closed.pid"
        script = self.write_script("closed_fds.py", (
            "import os, subprocess, time\n"
            "child = subprocess.Popen(['/bin/sleep', '30'])\n"
            f"open({str(pidfile)!r}, 'w').write(str(child.pid))\n"
            "os.close(1)\n"
            "os.close(2)\n"
            "time.sleep(30)\n"
        ))
        started = time.monotonic()
        result = run_wrapper(["--helper", str(script), "--timeout", "0.3", "scan"])
        elapsed = time.monotonic() - started
        self.assertEqual(result.returncode, 124)
        self.assertEqual(json.loads(result.stdout), {"error": MSG_SCAN_TIMEOUT})
        self.assertLess(elapsed, 2.0)
        child_pid = int(pidfile.read_text())
        deadline = time.monotonic() + 2.0
        alive = True
        while time.monotonic() < deadline:
            if not _pid_is_alive(child_pid):
                alive = False
                break
            time.sleep(0.05)
        self.assertFalse(alive, "grandchild survived the process-group kill")

    def test_stdout_cap_scan_and_action(self):
        script = self.write_script("flood.py", (
            "import sys, time\n"
            "chunk = 'a' * 65536\n"
            "for _ in range(40):\n"
            "    sys.stdout.write(chunk)\n"
            "    sys.stdout.flush()\n"
            "time.sleep(0.2)\n"
        ))
        scan = run_wrapper(["--helper", str(script), "--timeout", "5", "scan"])
        self.assertEqual(scan.returncode, 1)
        self.assertEqual(json.loads(scan.stdout), {"error": MSG_SCAN_CAP})
        action = run_wrapper(["--helper", str(script), "--timeout", "5", "signal"])
        self.assertEqual(action.returncode, 1)
        self.assertEqual(json.loads(action.stdout),
                         {"ok": False, "error": MSG_ACTION_CAP})

    def test_stdout_exactly_at_cap_is_allowed(self):
        script = self.write_script("exact.py", (
            "import sys\n"
            f"sys.stdout.write('a' * {STDOUT_LIMIT})\n"
            "sys.stdout.flush()\n"
        ))
        result = run_wrapper(["--helper", str(script), "--timeout", "10", "scan"])
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(len(result.stdout), STDOUT_LIMIT)

    def test_stdout_one_byte_over_cap_is_stopped(self):
        script = self.write_script("over.py", (
            "import sys\n"
            f"sys.stdout.write('a' * {STDOUT_LIMIT + 1})\n"
            "sys.stdout.flush()\n"
        ))
        result = run_wrapper(["--helper", str(script), "--timeout", "10", "scan"])
        self.assertEqual(result.returncode, 1)
        self.assertEqual(json.loads(result.stdout), {"error": MSG_SCAN_CAP})

    def test_exit_code_stdout_and_stderr_pass_through(self):
        script = self.write_script("exit3.py", (
            "import sys\n"
            "sys.stdout.write('out_line\\n')\n"
            "sys.stderr.write('err_line\\n')\n"
            "raise SystemExit(3)\n"
        ))
        result = run_wrapper(["--helper", str(script), "scan"])
        self.assertEqual(result.returncode, 3)
        self.assertEqual(result.stdout, "out_line\n")
        self.assertEqual(result.stderr, "err_line\n")

    def test_missing_helper_and_subcommand(self):
        missing = self.dir / "nope.py"
        scan = run_wrapper(["--helper", str(missing), "scan"])
        self.assertEqual(scan.returncode, 2)
        self.assertEqual(json.loads(scan.stdout),
                         {"error": f"ports helper not found: {missing}"})
        action = run_wrapper(["--helper", str(missing), "signal"])
        self.assertEqual(action.returncode, 2)
        self.assertEqual(json.loads(action.stdout),
                         {"ok": False, "error": f"ports helper not found: {missing}"})
        directory = run_wrapper(["--helper", str(self.dir), "scan"])
        self.assertEqual(directory.returncode, 2)
        self.assertIn("not found", json.loads(directory.stdout)["error"])
        empty = run_wrapper([])
        self.assertEqual(empty.returncode, 2)
        self.assertEqual(json.loads(empty.stdout),
                         {"error": "ports helper: missing subcommand"})

    def test_env_json_probe(self):
        result = run_wrapper(["--env-json"], env={
            "HOME": "/home/x", "DOCKER_HOST": "unix:///run/x.sock",
            "DOCKER_CONTEXT": "ctx", "DOCKER_CONFIG": "/cfg",
        })
        self.assertEqual(result.returncode, 0)
        self.assertEqual(json.loads(result.stdout), {
            "HOME": "/home/x", "DOCKER_HOST": "unix:///run/x.sock",
            "DOCKER_CONTEXT": "ctx", "DOCKER_CONFIG": "/cfg",
        })

    def test_reverse_argv_role_scan_is_independent_of_cwd(self):
        weird = self.dir / "with space" / "helper 's.py"
        weird.parent.mkdir()
        weird.write_text("import json, sys\nprint(json.dumps(sys.argv[1:]))\n")
        result = run_wrapper(["--helper", str(weird), "scan", "a b", "c'd", "$HOME"])
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(json.loads(result.stdout), ["scan", "a b", "c'd", "$HOME"])

    def test_native_rust_scan_attributes_live_listener_pid(self):
        sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        try:
            sock.bind(("127.0.0.1", 0))
            sock.listen(1)
            port = sock.getsockname()[1]
            result = run_wrapper(["scan", "--no-docker"])
            self.assertEqual(result.returncode, 0, result.stderr)
            payload = json.loads(result.stdout)
            matches = [
                item for item in payload["listeners"]
                if item["proto"] == "tcp" and item["port"] == port
            ]
            self.assertEqual(len(matches), 1, f"expected listener on port {port}: {payload}")
            entry = matches[0]
            owner = entry["owner"]
            self.assertEqual(owner["kind"], "process")
            self.assertEqual(owner["pid"], os.getpid())
            self.assertIs(owner["owned"], True)
            self.assertIs(owner["verified"], True)
            self.assertIn("terminate", entry["actions"])
            self.assertIn("kill", entry["actions"])
        finally:
            sock.close()


if __name__ == "__main__":
    unittest.main()
