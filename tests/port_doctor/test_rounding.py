#!/usr/bin/env python3
"""Half-up rounding parity with upstream JavaScript Math.round()."""
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "src"))

from cachy_port_doctor.config import normalize_scan_interval  # noqa: E402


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


class HalfUpRoundingTests(unittest.TestCase):
    def test_host_config_rounds_half_up(self):
        self.assertEqual(normalize_scan_interval(30.5), 31)
        self.assertEqual(normalize_scan_interval(3599.5), 3600)
        self.assertEqual(normalize_scan_interval(30.49), 30)

    def test_cli_validation_rounds_half_up(self):
        bin_path = find_bin()
        with tempfile.TemporaryDirectory(prefix="cachy-round-") as tmp:
            env = {
                "PATH": "/usr/bin:/bin",
                "CACHY_PORTS_CONFIG_DIR": tmp,
                "XDG_CONFIG_HOME": tmp,
            }
            for raw, expected in (("30.5", "31"), ("3599.5", "3600"), ("30.49", "30")):
                with self.subTest(raw=raw):
                    res = subprocess.run(
                        [bin_path, "set", "scanIntervalSec", raw],
                        capture_output=True, text=True, env=env, timeout=10,
                    )
                    self.assertEqual(res.returncode, 0, res.stderr)
                    self.assertEqual(res.stdout.strip(), expected)


if __name__ == "__main__":
    unittest.main()
