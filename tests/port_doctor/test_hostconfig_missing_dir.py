#!/usr/bin/env python3
"""HostConfig must pick up a config dir/file created after it starts."""
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "src"))
sys.path.insert(0, str(Path(__file__).resolve().parent))

import qt_harness  # noqa: E402

from cachy_port_doctor.config import HostConfig, write_scan_interval  # noqa: E402


class MissingDirectoryWatchTests(unittest.TestCase):
    def setUp(self):
        self.app = qt_harness.ensure_app()

    def test_creating_the_config_dir_later_triggers_reload(self):
        with tempfile.TemporaryDirectory(prefix="cachy-missing-") as tmp:
            target_dir = Path(tmp) / "does-not-exist-yet"
            cfg = HostConfig(target_dir)
            self.addCleanup(cfg.deleteLater)
            self.assertEqual(cfg.scanIntervalSec, 300)
            write_scan_interval(90, target_dir / "config.json")
            self.assertTrue(qt_harness.wait_until(lambda: cfg.scanIntervalSec == 90))

    def test_later_file_write_in_new_dir_is_also_watched(self):
        with tempfile.TemporaryDirectory(prefix="cachy-missing-") as tmp:
            target_dir = Path(tmp) / "fresh" / "cachy-ports"
            cfg = HostConfig(target_dir)
            self.addCleanup(cfg.deleteLater)
            target_dir.mkdir(parents=True)
            write_scan_interval(120, target_dir / "config.json")
            self.assertTrue(qt_harness.wait_until(lambda: cfg.scanIntervalSec == 120))
            write_scan_interval(240, target_dir / "config.json")
            self.assertTrue(qt_harness.wait_until(lambda: cfg.scanIntervalSec == 240))


if __name__ == "__main__":
    unittest.main()
