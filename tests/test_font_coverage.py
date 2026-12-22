#!/usr/bin/env python3
"""Glyph coverage check for the 30 Nerd Font symbols used by both frontends.

The CachyOS package depends on ttf-jetbrains-mono-nerd; this test reads the
font that fontconfig resolves (or CACHY_PORTS_JETBRAINS_TTF) with fontTools and
confirms every PUA codepoint the QML asks for is in its cmap. If the font is
not installed on this machine the test is skipped with a clear reason.
"""
import os
import re
import subprocess
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]

REQUIRED = [
    0xF0317, 0xF0437, 0xF03CC, 0xF018F, 0xF04DB, 0xF068C, 0xF0349, 0xF0450,
    0xF034D, 0xF0279, 0xF04BA, 0xF0379, 0xF030D, 0xF048B, 0xF043F, 0xF042A,
    0xF07AE, 0xF0502, 0xF011C, 0xF04F6, 0xF0297, 0xF07D0, 0xF0FB0, 0xF0528,
    0xF004B, 0xF0322, 0xF0499, 0xF02DA, 0xF0493, 0xF040A,
]


def find_font():
    override = os.environ.get("CACHY_PORTS_JETBRAINS_TTF")
    if override and Path(override).is_file():
        return Path(override)
    match = subprocess.run(
        ["fc-match", "-f", "%{file}", "JetBrainsMono Nerd Font"],
        capture_output=True, text=True)
    path = Path(match.stdout.strip()) if match.returncode == 0 else None
    if path and path.is_file() and "jetbrains" in path.name.lower():
        return path
    return None


def used_codepoints():
    found = set()
    for base in (ROOT / "src" / "cachy_port_doctor", ROOT / "src" / "ports"):
        for path in base.rglob("*"):
            if path.suffix not in (".qml", ".py", ".js"):
                continue
            text = path.read_text(encoding="utf-8", errors="ignore")
            for match in re.finditer(r"fromCodePoint\(\s*0x([0-9A-Fa-f]+)\s*\)", text):
                found.add(int(match.group(1), 16))
            for match in re.finditer(r"\\u\{([0-9A-Fa-f]+)\}", text):
                found.add(int(match.group(1), 16))
    return found


@unittest.skipUnless(find_font(), "JetBrainsMono Nerd Font is not installed")
class GlyphCoverageTests(unittest.TestCase):
    def test_all_required_codepoints_are_in_the_font(self):
        try:
            from fontTools.ttLib import TTFont
        except ImportError:
            self.skipTest("fontTools is not installed")
        cmap = TTFont(find_font()).getBestCmap()
        missing = [hex(code) for code in REQUIRED if code not in cmap]
        self.assertEqual(missing, [], "glyphs missing from JetBrainsMono Nerd Font")

    def test_every_codepoint_used_by_the_qml_is_in_the_font(self):
        try:
            from fontTools.ttLib import TTFont
        except ImportError:
            self.skipTest("fontTools is not installed")
        cmap = TTFont(find_font()).getBestCmap()
        used = used_codepoints()
        self.assertGreater(len(used), 10)
        missing = [hex(code) for code in sorted(used) if code not in cmap]
        self.assertEqual(missing, [], "QML glyphs missing from the font")


if __name__ == "__main__":
    unittest.main()
