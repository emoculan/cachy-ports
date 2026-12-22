#!/usr/bin/env python3
"""Tests for passive service and application attribution in `cachy-ports doctor machine`."""
import json
import os
import socket
import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def _find_bin() -> str:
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


class ServiceAttributionTests(unittest.TestCase):
    def test_machine_snapshot_exposes_app_command_and_service_fields(self):
        bin_path = _find_bin()
        sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        try:
            sock.bind(("127.0.0.1", 0))
            sock.listen(1)
            port = sock.getsockname()[1]
            out = subprocess.check_output([bin_path, "doctor", "machine"], text=True, timeout=15)
            payload = json.loads(out)
            self.assertIsNone(payload["error"])
            matches = [l for l in payload["listeners"] if l["port"] == port and l["proto"] == "tcp"]
            self.assertEqual(len(matches), 1, f"expected listener on port {port}")
            entry = matches[0]
            self.assertEqual(entry["pid"], os.getpid())
            self.assertTrue(entry["process"])
            self.assertTrue(entry["app"])
            self.assertTrue(entry["command"])
            for field in ("app", "command", "container", "image", "service", "class"):
                self.assertIn(field, entry)
            for conn in payload["connections"]:
                self.assertIn("app", conn)
        finally:
            sock.close()


if __name__ == "__main__":
    unittest.main()
