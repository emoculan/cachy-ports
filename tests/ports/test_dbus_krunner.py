#!/usr/bin/env python3
"""Isolated session-bus integration test for `cachy-ports daemon` (org.cachy.Ports1 + KRunner)."""
import json
import os
import shutil
import socket
import subprocess
import tempfile
import time
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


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
    raise FileNotFoundError("cachy-ports binary not found")


@unittest.skipUnless(
    shutil.which("dbus-run-session") and shutil.which("busctl"),
    "dbus-run-session and busctl are required",
)
class DbusDaemonAndKRunnerTests(unittest.TestCase):
    def test_daemon_serves_ports1_and_krunner1_on_isolated_session_bus(self):
        bin_path = find_bin()
        sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        sock.bind(("127.0.0.1", 0))
        sock.listen(1)
        port = sock.getsockname()[1]
        self.addCleanup(sock.close)

        with tempfile.TemporaryDirectory(prefix="cachy-dbus-") as tmp:
            driver = Path(tmp) / "driver.py"
            driver.write_text(
                "import json, os, subprocess, sys, time\n"
                "bin_path, port_str = sys.argv[1], sys.argv[2]\n"
                "daemon = subprocess.Popen([bin_path, 'daemon'], stdout=subprocess.PIPE, stderr=subprocess.PIPE)\n"
                "try:\n"
                "    ready = False\n"
                "    for _ in range(60):\n"
                "        r = subprocess.run(['busctl', '--user', 'get-property', 'org.cachy.Ports1',\n"
                "                            '/org/cachy/Ports1', 'org.cachy.Ports1', 'Version'],\n"
                "                           capture_output=True, text=True)\n"
                "        if r.returncode == 0 and '0.5.0' in r.stdout:\n"
                "            ready = True\n"
                "            break\n"
                "        time.sleep(0.05)\n"
                "    assert ready, 'daemon did not register org.cachy.Ports1'\n"
                "    scan = subprocess.check_output([\n"
                "        'busctl', '--user', '--json=short', 'call', 'org.cachy.Ports1',\n"
                "        '/org/cachy/Ports1', 'org.cachy.Ports1', 'ScanPorts', 'bbs', 'false', 'false', ''\n"
                "    ], text=True)\n"
                "    scan_payload = json.loads(json.loads(scan)['data'][0])\n"
                "    assert any(l['port'] == int(port_str) for l in scan_payload['listeners']), 'live port missing from ScanPorts'\n"
                "    acts = subprocess.check_output([\n"
                "        'busctl', '--user', '--json=short', 'call', 'org.cachy.Ports1',\n"
                "        '/KRunner', 'org.kde.krunner1', 'Actions'\n"
                "    ], text=True)\n"
                "    act_ids = [a[0] for a in json.loads(acts)['data'][0]]\n"
                "    assert {'open', 'copy', 'terminate', 'doctor'}.issubset(set(act_ids)), act_ids\n"
                "    matches = subprocess.check_output([\n"
                "        'busctl', '--user', '--json=short', 'call', 'org.cachy.Ports1',\n"
                "        '/KRunner', 'org.kde.krunner1', 'Match', 's', ':' + port_str\n"
                "    ], text=True)\n"
                "    rows = json.loads(matches)['data'][0]\n"
                "    assert any(':' + port_str in r[1] for r in rows), rows\n"
                "    print('DBUS_KRUNNER_OK')\n"
                "finally:\n"
                "    daemon.terminate()\n"
                "    try:\n"
                "        daemon.wait(timeout=3)\n"
                "    except subprocess.TimeoutExpired:\n"
                "        daemon.kill()\n"
                "        daemon.wait(timeout=2)\n",
                encoding="utf-8",
            )
            env = dict(os.environ)
            env["CACHY_PORTS_CONFIG_DIR"] = str(Path(tmp) / "cfg")
            env["XDG_CONFIG_HOME"] = str(Path(tmp) / "xdg")
            res = subprocess.run(
                ["dbus-run-session", "--", "/usr/bin/python3", "-B", str(driver), bin_path, str(port)],
                capture_output=True, text=True, env=env, timeout=20,
            )
            self.assertEqual(res.returncode, 0, f"stdout={res.stdout}\nstderr={res.stderr}")
            self.assertIn("DBUS_KRUNNER_OK", res.stdout)


if __name__ == "__main__":
    unittest.main()
