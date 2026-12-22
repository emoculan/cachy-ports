#!/usr/bin/env python3
"""Source-level parity checks for the Plasma Ports applet.

Adapted from upstream omarchy-ports tests/test_panel_markup.py: every Text
must stay PlainText (owner names, cwd, command lines and the filter query all
reach Text items), animations must go through Style.duration(), and the only
editable input is built inside the filter Loader that exists while open.
"""
import hashlib
import json
import re
import sys
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PACKAGE = ROOT / "src" / "ports" / "package"
UI = PACKAGE / "contents" / "ui"
UPSTREAM = ROOT / "vendor" / "upstream" / "omarchy-ports"
SOURCES = sorted(UI.rglob("*.qml"))


def blocks(source: str, type_name: str):
    """(line, body) of every `<type_name> {` object in a QML file, the body
    without nested objects, found by brace matching."""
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


class PlainTextTests(unittest.TestCase):
    def test_every_text_item_is_plain_text(self):
        found = 0
        for path in SOURCES:
            for line, body in blocks(path.read_text(), "Text"):
                found += 1
                self.assertRegex(body, r"\btextFormat:\s*Text\.PlainText\b",
                                 f"{path.relative_to(ROOT)}:{line} Text without textFormat: Text.PlainText")
        self.assertGreaterEqual(found, 10, "the Text items were not found")

    def test_the_checker_catches_a_text_left_at_auto_text(self):
        source = "Item {\n  Text {\n    text: o.name\n    Behavior on x { NumberAnimation {} }\n  }\n}\n"
        [(line, body)] = blocks(source, "Text")
        self.assertEqual(line, 2)
        self.assertNotRegex(body, r"textFormat")


class MotionTests(unittest.TestCase):
    def test_durations_go_through_style_duration(self):
        for path in SOURCES:
            for number, text in enumerate(path.read_text().splitlines(), 1):
                for value in re.findall(r"\bduration:\s*([^\s;}]+)", text):
                    self.assertTrue(value.startswith("Style.duration("),
                                    f"{path.relative_to(ROOT)}:{number} bare duration {value}")

    def test_pinned_durations_exist(self):
        popup = (UI / "CachyPopup.qml").read_text()
        self.assertIn("duration: Style.duration(240)", popup)
        icon = (UI / "CachyIconButton.qml").read_text()
        self.assertIn("Style.duration(160)", icon)


# Qt's editable text inputs. Every one follows the clipboard for as long as it
# exists, and on Wayland that means fetching every change any app makes.
EDITABLE = re.compile(r"(?<![\w.])(TextField|TextInput|TextEdit|TextArea)\s*\{")


def without_comments(source: str) -> str:
    """Line comments blanked to spaces, so offsets and braces line up."""
    return re.sub(r"(?m)(^|\s)//[^\n]*", lambda m: m[1] + " " * (len(m[0]) - len(m[1])), source)


def enclosing_objects(source: str, index: int):
    stack = []
    for match in re.finditer(r"[{}]", source[:index]):
        if match[0] == "{":
            name = re.search(r"([A-Za-z_][\w.]*)\s*$", source[:match.start()])
            stack.append((name[1] if name else None, match.start()))
        elif stack:
            stack.pop()
    return [entry for entry in reversed(stack) if entry[0]]


def own_body(source: str, brace: int) -> str:
    depth, own = 0, []
    for char in source[brace:]:
        if char == "{":
            depth += 1
        elif char == "}":
            depth -= 1
            if depth == 0:
                break
        if depth == 1 and char not in "{}":
            own.append(char)
    return "".join(own)


def editable_inputs_outside_an_open_loader(source: str):
    """Line numbers of editable text inputs not inside a Loader whose
    `active` depends on the panel being opened."""
    source = without_comments(source)
    for match in EDITABLE.finditer(source):
        loaders = [brace for name, brace in enclosing_objects(source, match.start()) if name == "Loader"]
        if not any(re.search(r"\bactive:[^\n]*\bopened\b", own_body(source, brace)) for brace in loaders):
            yield source.count("\n", 0, match.start()) + 1


class ClipboardTests(unittest.TestCase):
    def test_editable_inputs_exist_only_while_the_panel_is_open(self):
        found = 0
        for path in SOURCES:
            source = path.read_text()
            found += len(EDITABLE.findall(without_comments(source)))
            self.assertEqual(list(editable_inputs_outside_an_open_loader(source)), [],
                             str(path.relative_to(ROOT)))
        self.assertGreaterEqual(found, 1, "the filter field was not found")

    def test_the_checker_catches_an_input_that_outlives_the_panel(self):
        cases = {
            "Item {\n  Column {\n    TextField { text: q }\n  }\n}\n": [3],
            "Loader {\n  active: true\n  sourceComponent: Component { TextInput {} }\n}\n": [3],
            "Loader {\n  active: root.opened\n}\nTextEdit {}\n": [4],
            "Loader {\n  Item { visible: opened }\n  TextArea {}\n}\n": [3],
        }
        for source, lines in cases.items():
            self.assertEqual(list(editable_inputs_outside_an_open_loader(source)), lines, source)

    def test_the_checker_passes_an_input_built_per_open(self):
        source = ("Loader {\n  id: l\n  // active: true\n  active: root.opened\n"
                  "  function f(e) { if (e) { return } }\n"
                  "  sourceComponent: Component {\n    TextField { onTextChanged: { q = text } }\n  }\n}\n")
        self.assertEqual(list(editable_inputs_outside_an_open_loader(source)), [])


class VendorCopyTests(unittest.TestCase):
    def test_runtime_libs_are_byte_identical_to_upstream(self):
        pairs = [
            (UI / "lib" / "ScanQueue.qml", UPSTREAM / "lib" / "ScanQueue.qml"),
            (UI / "lib" / "dockerHost.js", UPSTREAM / "lib" / "dockerHost.js"),
            (PACKAGE / "LICENSE", UPSTREAM / "LICENSE"),
        ]
        for packaged, upstream in pairs:
            self.assertEqual(packaged.read_bytes(), upstream.read_bytes(), str(packaged))

    def test_docker_note_matches_upstream_helper_message(self):
        import importlib.machinery
        import importlib.util
        loader = importlib.machinery.SourceFileLoader(
            "cachy_ports_upstream_copy", str(UPSTREAM / "bin" / "ports.py"))
        spec = importlib.util.spec_from_loader(loader.name, loader)
        module = importlib.util.module_from_spec(spec)
        loader.exec_module(module)
        source = (UI / "lib" / "dockerHost.js").read_text()
        self.assertIsNotNone(module.REMOTE_DOCKER)
        self.assertIn(f'var skippedNote = "{module.REMOTE_DOCKER}"', source)


class PackageMetadataTests(unittest.TestCase):
    def test_metadata(self):
        meta = json.loads((PACKAGE / "metadata.json").read_text())
        self.assertEqual(meta["KPackageStructure"], "Plasma/Applet")
        self.assertEqual(meta["KPlugin"]["Id"], "org.cachy.ports")
        self.assertEqual(meta["KPlugin"]["License"], "MIT")
        self.assertEqual(meta["KPlugin"]["Name"], "Ports")
        self.assertEqual(meta["KPlugin"]["Version"], "0.5.0")
        self.assertEqual(meta["X-Plasma-API-Minimum-Version"], "6.0")

    def test_config_defaults_match_upstream_manifest(self):
        manifest = json.loads((UPSTREAM / "manifest.json").read_text())
        expected = dict(manifest["barWidget"]["defaults"])
        expected["themeMode"] = "omarchy"
        tree = ET.parse(PACKAGE / "contents" / "config" / "main.xml")
        ns = {"kcfg": "http://www.kde.org/standards/kcfg/1.0"}
        entries = {}
        for entry in tree.findall(".//kcfg:entry", ns):
            default = entry.find("kcfg:default", ns)
            text = (default.text if default is not None else "") or ""
            etype = entry.attrib["type"]
            if etype == "Int":
                value = int(text) if text else 0
            elif etype == "Bool":
                value = text.strip().lower() == "true"
            else:
                value = text
            entries[entry.attrib["name"]] = value
        self.assertEqual(entries, expected)
        self.assertEqual(list(entries), list(expected))

    def test_panel_constants_lock_upstream_values(self):
        panel = (UI / "CachyPanel.qml").read_text()
        popup = (UI / "CachyPopup.qml").read_text()
        icon = (UI / "CachyIconButton.qml").read_text()
        for literal in (
            "0xF0437", "0xF03CC", "0xF018F", "0xF04DB", "0xF068C",
            "2 * 1024 * 1024", "40000", "50000",
            "The scan took too long, so it was stopped.",
            "The scan printed too much output, so it was stopped.",
            "That took too long, so it was stopped.",
            "The action printed too much output, so it was stopped.",
            "Scan failed. Run cachy-ports ports scan to see why.",
            "Refusing an unexpected container id.",
            "Refusing an unexpected process identity.",
            "That did not work.",
            'action === "stop" ? "Stop" : (action === "kill" ? "Kill" : "Terminate")',
            "YOUR PROCESSES", "CONTAINERS", "SYSTEM",
            '"/usr/bin/xdg-open"', '"/usr/bin/wl-copy"',
        ):
            self.assertIn(literal, panel, literal)
        for literal in (
            'title: "Ports"',
            "Filter by port, name, project or image",
            "↵ open   c copy   x stop   K kill   i info   / filter   r refresh",
            "Nothing matches “", "Everything listening is hidden by your settings.",
            "Nothing is listening.", "Scanning…",
            "Style.space(520)", "Style.space(680)", "Style.space(430)",
            "Layout.minimumWidth", "scrollbarInset",
            "Style.spacing.popupPadding",
            'Border.surfaceSpec("popups", "border"', "Color.popups.background",
            "ListView {", "reuseItems: true",
        ):
            self.assertIn(literal, popup, literal)
        self.assertIn("String.fromCodePoint(0xF0437)", icon)
        self.assertNotIn("Qt.RightButton", icon)
        main_qml = (UI / "main.qml").read_text()
        self.assertIn("PlasmoidItem", main_qml)
        self.assertIn("Plasmoid.contextualActions", main_qml)
        # Phase 4: plasma5support is completely retired from the Plasma applet.
        for path in SOURCES:
            self.assertNotIn("plasma5support", without_comments(path.read_text()), str(path))


class ShimTests(unittest.TestCase):
    def test_rust_backend_never_invokes_a_shell(self):
        helper_rs = (ROOT / "backend" / "src" / "helper.rs").read_text()
        self.assertIn('"/usr/bin/python3"', helper_rs)
        self.assertIn('"-I"', helper_rs)
        self.assertIn('"-B"', helper_rs)
        for path in sorted((ROOT / "backend" / "src").rglob("*.rs")):
            text = path.read_text()
            self.assertNotIn('Command::new("sh")', text, str(path))
            self.assertNotIn('Command::new("/bin/sh")', text, str(path))
            self.assertNotIn('Command::new("bash")', text, str(path))

    def test_package_qml_never_builds_shell_commands_with_raw_argv(self):
        helper = without_comments((UI / "HelperProcess.qml").read_text())
        self.assertIn("CachyNativeProcess", helper)
        self.assertNotIn("eval(", helper)
        self.assertNotIn("plasma5support", helper)


if __name__ == "__main__":
    unittest.main()
