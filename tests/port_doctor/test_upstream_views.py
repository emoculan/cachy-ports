#!/usr/bin/env python3
"""Verify Port Doctor QML views exist, keep Text.PlainText everywhere, and use ListView virtualization."""
import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
UPSTREAM = ROOT / "vendor" / "upstream" / "omarchy-port-doctor"
HOST_QML = ROOT / "src" / "cachy_port_doctor" / "qml"

REQUIRED_VIEWS = [
    "AppView.qml",
    "CachyPortDoctor.qml",
    "DeviceIcon.qml",
    "DeviceTable.qml",
    "DevicesView.qml",
    "HistoryView.qml",
    "MachineView.qml",
    "Palette.js",
    "PortBadge.qml",
    "PortsView.qml",
    "ServicesView.qml",
    "SettingsView.qml",
    "Sidebar.qml",
    "StatusDot.qml",
    "TopBar.qml",
    "TopologyView.qml",
    "WatchView.qml",
]

VIRTUALIZED_VIEWS = [
    "DeviceTable.qml",
    "PortsView.qml",
    "MachineView.qml",
    "WatchView.qml",
    "HistoryView.qml",
]


def _blocks(source: str, type_name: str):
    for match in re.finditer(rf"(?<![\w.]){type_name}\s*\{{", source):
        depth, start, own = 0, match.end() - 1, []
        for index in range(start, len(source)):
            char = source[index]
            if char == "{":
                depth += 1
            elif char == "}":
                depth -= 1
                if depth == 0:
                    break
            if depth == 1 and char not in "{}":
                own.append(char)
        yield source.count("\n", 0, match.start()) + 1, "".join(own)


class UpstreamViewsTests(unittest.TestCase):
    def test_all_port_doctor_views_and_vendor_reference_exist(self):
        self.assertTrue(UPSTREAM.is_dir())
        for name in REQUIRED_VIEWS:
            self.assertTrue((HOST_QML / name).is_file(), name)

    def test_large_list_views_are_virtualized(self):
        for name in VIRTUALIZED_VIEWS:
            text = (HOST_QML / name).read_text(encoding="utf-8")
            self.assertIn("ListView {", text, f"{name} should use ListView")
            self.assertIn("reuseItems: true", text, f"{name} should enable reuseItems")

    def test_every_port_doctor_text_item_is_plain_text(self):
        found = 0
        for path in sorted(HOST_QML.glob("*.qml")):
            for line, body in _blocks(path.read_text(encoding="utf-8"), "Text"):
                found += 1
                self.assertRegex(
                    body,
                    r"\btextFormat:\s*Text\.PlainText\b",
                    f"{path.relative_to(ROOT)}:{line} Text without textFormat: Text.PlainText",
                )
        self.assertGreaterEqual(found, 40)

    def test_port_doctor_animations_route_through_style_duration(self):
        for path in sorted(HOST_QML.glob("*.qml")):
            for number, text in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
                for value in re.findall(r"\bduration:\s*([^\s;}]+)", text):
                    self.assertTrue(
                        value.startswith("Style.duration("),
                        f"{path.relative_to(ROOT)}:{number} bare duration {value}",
                    )

    def test_port_doctor_uses_slim_scrollbar_gutter(self):
        for name in VIRTUALIZED_VIEWS + ["TopologyView.qml", "ServicesView.qml", "SettingsView.qml"]:
            text = (HOST_QML / name).read_text(encoding="utf-8")
            self.assertIn("SlimScrollBar {", text, f"{name} should use SlimScrollBar")
            self.assertNotIn("ScrollBar.vertical: ScrollBar {", text, f"{name} should not use default overlay ScrollBar")


if __name__ == "__main__":
    unittest.main()
