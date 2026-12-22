#!/usr/bin/env python3
"""Static privacy/security checks for the CachyOS hybrid Rust + QML port.

Covers the wider QML PlainText scan across all QML files, no-shell execution
in the Rust backend and Python host launcher, and strict URL validation.
"""
import json
import os
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tests" / "ports"))

from test_panel_markup import blocks, editable_inputs_outside_an_open_loader  # noqa: E402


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


class PlainTextAllQmlTests(unittest.TestCase):
    def test_every_text_item_in_all_qml_is_plain_text(self):
        sources = sorted((ROOT / "src").rglob("*.qml"))
        self.assertGreater(len(sources), 20)
        found = 0
        failures = []
        for path in sources:
            for line, body in blocks(path.read_text(encoding="utf-8"), "Text"):
                found += 1
                if not re.search(r"\btextFormat:\s*Text\.PlainText\b", body):
                    failures.append(f"{path.relative_to(ROOT)}:{line}")
        self.assertEqual(failures, [], "Text items without Text.PlainText")
        self.assertGreaterEqual(found, 100)

    def test_config_ui_has_no_editable_input_outside_a_closed_loader(self):
        for path in sorted((ROOT / "src" / "ports" / "package").rglob("*.qml")):
            source = path.read_text(encoding="utf-8")
            self.assertEqual(list(editable_inputs_outside_an_open_loader(source)), [],
                             str(path.relative_to(ROOT)))


class NoShellTests(unittest.TestCase):
    def test_launcher_and_rust_sources_never_request_a_shell(self):
        launcher = ROOT / "scripts" / "cachy-port-doctor"
        self.assertNotRegex(launcher.read_text(encoding="utf-8"), r"\bshell\s*=\s*True\b")
        for path in sorted((ROOT / "backend" / "src").rglob("*.rs")):
            text = path.read_text(encoding="utf-8")
            self.assertNotIn('Command::new("sh")', text, str(path))
            self.assertNotIn('Command::new("/bin/sh")', text, str(path))
            self.assertNotIn('Command::new("bash")', text, str(path))

    def test_wrapper_runs_child_isolated_without_bytecode(self):
        bin_path = find_bin()
        with tempfile.TemporaryDirectory(prefix="cachy-sec-") as tmp:
            helper = Path(tmp) / "fake_ports.py"
            helper.write_text(
                "import json, sys\n"
                "print(json.dumps({'argv': sys.argv[1:],"
                " 'bytecode': sys.flags.dont_write_bytecode}))\n"
            )
            result = subprocess.run(
                [bin_path, "helper", "--helper", str(helper), "scan", "--ignore=53"],
                capture_output=True, text=True, timeout=15,
                env={"PATH": "/usr/bin:/bin", "LC_ALL": "C", "HOME": tmp},
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertIn('"bytecode": 1', result.stdout)
            self.assertIn('"argv": ["scan", "--ignore=53"]', result.stdout)
            self.assertFalse((Path(tmp) / "__pycache__").exists())

    def test_wrapper_does_not_use_a_shell_for_argument_passing(self):
        bin_path = find_bin()
        with tempfile.TemporaryDirectory(prefix="cachy-sec-") as tmp:
            probe = Path(tmp) / "probe.py"
            probe.write_text(
                "import json, sys\n"
                "print(json.dumps(sys.argv[1:]))\n"
            )
            result = subprocess.run(
                [bin_path, "helper", "--helper", str(probe), "scan", "$HOME;touch pwned", "`id`"],
                capture_output=True, text=True, timeout=15,
                env={"PATH": "/usr/bin:/bin", "LC_ALL": "C", "HOME": tmp},
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(
                json.loads(result.stdout),
                ["scan", "$HOME;touch pwned", "`id`"])
            self.assertFalse(Path("pwned").exists())


class NetworkBoundaryTests(unittest.TestCase):
    def test_url_validation_is_strict_in_panel(self):
        panel = (ROOT / "src" / "ports" / "package" / "contents" / "ui" /
                 "CachyPanel.qml").read_text(encoding="utf-8")
        self.assertIn(r"/^https?:\/\/(localhost|", panel)
        self.assertIn("port >= 1 && port <= 65535", panel)
        self.assertIn("oct >= 0 && oct <= 255", panel)
        self.assertIn('"/usr/bin/xdg-open"', panel)
        self.assertIn('"/usr/bin/wl-copy"', panel)


_ALLOWED_SYNTHETIC_HOMES = frozenset({
    "alice", "demo", "me", "probe", "secret", "test", "user", "x",
})
_HOME_PATH_RE = re.compile(r"/home/([A-Za-z0-9._-]+)")
_JUNIT_HOST_RE = re.compile(r'\bhostname="([^"]+)"')
_ALLOWED_JUNIT_HOSTS = frozenset({"localhost", "cachy-lab", "test-host"})


class PrivacyHygieneTests(unittest.TestCase):
    def test_no_personal_home_paths_or_real_hostnames_in_repo(self):
        offenders = []
        skip_dirs = {".git", "target", "vendor", "__pycache__"}
        skip_suffixes = {".png", ".jpg", ".jpeg", ".gif", ".webp", ".zst", ".so", ".lock", ".ttf"}
        for path in sorted(ROOT.rglob("*")):
            if not path.is_file():
                continue
            rel = path.relative_to(ROOT)
            if any(part in skip_dirs for part in rel.parts) or path.suffix.lower() in skip_suffixes:
                continue
            try:
                text = path.read_text(encoding="utf-8")
            except UnicodeDecodeError:
                continue
            for match in _HOME_PATH_RE.finditer(text):
                if match.group(1) not in _ALLOWED_SYNTHETIC_HOMES:
                    offenders.append(f"{rel}: personal path /home/{match.group(1)}")
            if path.suffix.lower() == ".xml":
                for match in _JUNIT_HOST_RE.finditer(text):
                    if match.group(1) not in _ALLOWED_JUNIT_HOSTS:
                        offenders.append(f"{rel}: non-synthetic XML hostname={match.group(1)!r}")
        self.assertEqual(offenders, [], "personal paths or real hostnames found in repository")


if __name__ == "__main__":
    unittest.main()
