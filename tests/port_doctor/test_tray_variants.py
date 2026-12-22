#!/usr/bin/env python3
"""Tray icon active colour variant and HostBridge.trayAvailable setter."""
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "src"))
sys.path.insert(0, str(Path(__file__).resolve().parent))

import qt_harness  # noqa: E402

from cachy_port_doctor.app import HostBridge, tray_icon  # noqa: E402


class TrayVariantTests(unittest.TestCase):
    def setUp(self):
        qt_harness.ensure_app()

    def test_active_and_normal_icons_have_expected_sizes_and_differ(self):
        normal = tray_icon(False)
        active = tray_icon(True)
        expected = {(22, 22), (32, 32), (48, 48)}
        for icon in (normal, active):
            self.assertEqual(
                {(s.width(), s.height()) for s in icon.availableSizes()}, expected)
        # Active solves in the urgent colour, so the rendered pixmaps differ.
        normal_hash = [normal.pixmap(32, 32).toImage().pixelColor(16, 16).rgba()]
        active_hash = [active.pixmap(32, 32).toImage().pixelColor(16, 16).rgba()]
        self.assertNotEqual(normal_hash, active_hash)

    def test_tray_available_is_writable_with_signal(self):
        bridge = HostBridge("/scanner.py", True)
        seen = []
        bridge.trayAvailableChanged.connect(lambda: seen.append(bridge.trayAvailable))
        bridge.trayAvailable = False
        bridge.trayAvailable = False
        bridge.trayAvailable = True
        self.assertEqual(seen, [False, True])


if __name__ == "__main__":
    unittest.main()
