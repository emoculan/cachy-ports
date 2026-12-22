#!/usr/bin/env python3
"""Host tests for Port Doctor config normalization, persistence and live reload."""
import json
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "src"))
sys.path.insert(0, str(Path(__file__).resolve().parent))

import qt_harness  # noqa: E402
from cachy_port_doctor import config as config_mod  # noqa: E402
from cachy_port_doctor.config import (  # noqa: E402
    DEFAULT_SCAN_INTERVAL_SEC,
    MAX_SCAN_INTERVAL_SEC,
    MIN_SCAN_INTERVAL_SEC,
    HostConfig,
    config_dir,
    config_path,
    normalize_scan_interval,
    read_raw,
    read_scan_interval,
    write_scan_interval,
)

_UNSET = object()


class NormalizeScanIntervalTests(unittest.TestCase):
    def test_constants_and_inclusive_bounds(self):
        self.assertEqual(DEFAULT_SCAN_INTERVAL_SEC, 300)
        self.assertEqual(MIN_SCAN_INTERVAL_SEC, 30)
        self.assertEqual(MAX_SCAN_INTERVAL_SEC, 3600)
        self.assertEqual(normalize_scan_interval(300), 300)
        self.assertEqual(normalize_scan_interval(30), 30)
        self.assertEqual(normalize_scan_interval(3600), 3600)
        self.assertEqual(normalize_scan_interval("30"), 30)
        self.assertEqual(normalize_scan_interval("3600"), 3600)

    def test_bool_is_rejected(self):
        for value in (True, False):
            with self.subTest(value=value):
                self.assertEqual(normalize_scan_interval(value), DEFAULT_SCAN_INTERVAL_SEC)

    def test_non_finite_values_are_rejected(self):
        for value in (
            float("nan"),
            float("inf"),
            float("-inf"),
            "nan",
            "NaN",
            "inf",
            "-Infinity",
        ):
            with self.subTest(value=value):
                self.assertEqual(normalize_scan_interval(value), DEFAULT_SCAN_INTERVAL_SEC)

    def test_out_of_range_values_fall_back_to_default(self):
        for value in (
            29,
            29.999,
            0,
            -1,
            -300,
            3601,
            3601.5,
            10**9,
            "29.9",
            "-100",
            "3600.1",
            str(10**9),
        ):
            with self.subTest(value=value):
                self.assertEqual(normalize_scan_interval(value), DEFAULT_SCAN_INTERVAL_SEC)

    def test_floats_are_rounded_to_int(self):
        cases = {
            30.1: 30,
            30.6: 31,
            44.4: 44,
            44.6: 45,
            119.7: 120,
            3599.4: 3599,
            3599.6: 3600,
        }
        for value, expected in cases.items():
            with self.subTest(value=value):
                result = normalize_scan_interval(value)
                self.assertEqual(result, expected)
                self.assertIsInstance(result, int)

    def test_numeric_strings_are_accepted(self):
        cases = {
            "45": 45,
            " 120 ": 120,
            "120.4": 120,
            "120.6": 121,
            "3599.9": 3600,
        }
        for value, expected in cases.items():
            with self.subTest(value=value):
                self.assertEqual(normalize_scan_interval(value), expected)

    def test_invalid_types_fall_back_to_default(self):
        for value in (
            None,
            "",
            "abc",
            "12,5",
            [],
            [120],
            {},
            {"scanIntervalSec": 120},
            object(),
        ):
            with self.subTest(value=repr(value)):
                self.assertEqual(normalize_scan_interval(value), DEFAULT_SCAN_INTERVAL_SEC)


class RawReadWriteTests(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory(prefix="cachy-doctor-config-")
        self.addCleanup(self._tmp.cleanup)
        self.tmp = Path(self._tmp.name)
        self.dir = self.tmp / "cfg"
        self.path = self.dir / "config.json"

    def test_read_raw_missing_file_returns_empty_dict(self):
        self.assertEqual(read_raw(self.path), {})
        self.assertEqual(read_scan_interval(self.path), DEFAULT_SCAN_INTERVAL_SEC)

    def test_read_raw_corrupt_or_non_dict_returns_empty_dict(self):
        for index, content in enumerate(
            ("", "{", "not json", '{"scanIntervalSec": 120', "[]", "[1, 2]",
             '"text"', "42", "null", "true")
        ):
            with self.subTest(content=content):
                path = self.tmp / f"bad-{index}.json"
                path.write_text(content, encoding="utf-8")
                self.assertEqual(read_raw(path), {})
                self.assertEqual(read_scan_interval(path), DEFAULT_SCAN_INTERVAL_SEC)

    def test_read_raw_directory_oserror_returns_empty_dict(self):
        as_dir = self.tmp / "config-dir"
        as_dir.mkdir()
        self.assertEqual(read_raw(as_dir), {})

    def test_read_scan_interval_normalizes_values(self):
        cases = [
            ({"scanIntervalSec": 120}, 120),
            ({"scanIntervalSec": "90"}, 90),
            ({"scanIntervalSec": 3600}, 3600),
            ({"scanIntervalSec": 30}, 30),
            ({"scanIntervalSec": 5}, 300),
            ({"scanIntervalSec": 3601}, 300),
            ({"scanIntervalSec": True}, 300),
            ({"scanIntervalSec": None}, 300),
            ({}, 300),
            ({"other": 1}, 300),
        ]
        self.dir.mkdir()
        for payload, expected in cases:
            with self.subTest(payload=payload):
                self.path.write_text(json.dumps(payload), encoding="utf-8")
                self.assertEqual(read_scan_interval(self.path), expected)

    def test_write_creates_missing_parents_and_defaults_version(self):
        nested = self.tmp / "deep" / "nested" / "config.json"
        result = write_scan_interval(120, nested)
        self.assertEqual(result, 120)
        self.assertEqual(json.loads(nested.read_text(encoding="utf-8")),
                         {"version": 1, "scanIntervalSec": 120})
        self.assertEqual(read_raw(nested), {"version": 1, "scanIntervalSec": 120})
        self.assertEqual(read_scan_interval(nested), 120)
        self.assertEqual([p.name for p in nested.parent.iterdir()], ["config.json"])

    def test_write_preserves_version_and_unrelated_keys(self):
        self.dir.mkdir()
        original = {
            "version": 7,
            "scanIntervalSec": 300,
            "shell": {"theme": "dark", "accent": "orange"},
            "tags": ["a", "b"],
            "enabled": True,
            "ratio": 1.5,
        }
        self.path.write_text(json.dumps(original), encoding="utf-8")
        self.assertEqual(write_scan_interval(90, self.path), 90)
        expected = dict(original)
        expected["scanIntervalSec"] = 90
        stored = json.loads(self.path.read_text(encoding="utf-8"))
        self.assertEqual(stored, expected)
        self.assertEqual(stored["version"], 7)
        self.assertEqual(read_raw(self.path), expected)
        self.assertEqual([p.name for p in self.dir.iterdir()], ["config.json"])

    def test_write_normalizes_values_before_persisting(self):
        self.dir.mkdir()
        self.assertEqual(write_scan_interval(10, self.path), 300)
        self.assertEqual(read_raw(self.path)["scanIntervalSec"], 300)
        self.assertEqual(write_scan_interval("120", self.path), 120)
        self.assertEqual(read_raw(self.path)["scanIntervalSec"], 120)
        self.assertEqual(write_scan_interval(float("nan"), self.path), 300)
        self.assertEqual(read_raw(self.path)["scanIntervalSec"], 300)

    def test_write_is_atomic_and_cleans_temp_on_replace_failure(self):
        self.dir.mkdir()
        self.path.write_text(json.dumps({"version": 1, "scanIntervalSec": 300}),
                             encoding="utf-8")
        with mock.patch.object(config_mod.os, "replace", side_effect=OSError("boom")):
            with self.assertRaises(OSError):
                write_scan_interval(120, self.path)
        self.assertEqual(read_raw(self.path)["scanIntervalSec"], 300)
        self.assertEqual([p.name for p in self.dir.iterdir()], ["config.json"])


class ConfigDirTests(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory(prefix="cachy-doctor-dirs-")
        self.addCleanup(self._tmp.cleanup)
        self.tmp = Path(self._tmp.name)
        self.home = self.tmp / "home"
        self.home.mkdir()

    def _patched_env(self, **updates):
        env = dict(os.environ)
        env["HOME"] = str(self.home)
        env.pop("CACHY_PORTS_CONFIG_DIR", None)
        env.pop("XDG_CONFIG_HOME", None)
        env.update(updates)
        patcher = mock.patch.dict(os.environ, env, clear=True)
        self.addCleanup(patcher.stop)
        patcher.start()

    def test_override_takes_precedence_over_xdg(self):
        override = self.tmp / "override"
        xdg = self.tmp / "xdg"
        self._patched_env(
            CACHY_PORTS_CONFIG_DIR=str(override),
            XDG_CONFIG_HOME=str(xdg),
        )
        self.assertEqual(config_dir(), override)
        self.assertEqual(config_path(), override / "config.json")

    def test_override_expands_user(self):
        self._patched_env(CACHY_PORTS_CONFIG_DIR="~/custom-cachy")
        self.assertEqual(config_dir(), self.home / "custom-cachy")
        self.assertEqual(config_path(), self.home / "custom-cachy" / "config.json")

    def test_xdg_config_home_used_without_override(self):
        xdg = self.tmp / "xdg"
        self._patched_env(XDG_CONFIG_HOME=str(xdg))
        self.assertEqual(config_dir(), xdg / "cachy-ports")
        self.assertEqual(config_path(), xdg / "cachy-ports" / "config.json")

    def test_home_dot_config_fallback(self):
        self._patched_env()
        self.assertEqual(config_dir(), self.home / ".config" / "cachy-ports")
        self.assertEqual(config_path(), self.home / ".config" / "cachy-ports" / "config.json")

    def test_empty_env_values_fall_through(self):
        xdg = self.tmp / "xdg"
        self._patched_env(CACHY_PORTS_CONFIG_DIR="", XDG_CONFIG_HOME=str(xdg))
        self.assertEqual(config_dir(), xdg / "cachy-ports")
        self._patched_env(CACHY_PORTS_CONFIG_DIR="", XDG_CONFIG_HOME="")
        self.assertEqual(config_dir(), self.home / ".config" / "cachy-ports")


class HostConfigTests(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory(prefix="cachy-doctor-hostcfg-")
        self.addCleanup(self._tmp.cleanup)
        self.tmp = Path(self._tmp.name)
        self.cfg_dir = self.tmp / "cfg"
        self.cfg_dir.mkdir()
        self.cfg_path = self.cfg_dir / "config.json"
        qt_harness.ensure_app()

    def make_config(self, directory=_UNSET):
        target = self.cfg_dir if directory is _UNSET else directory
        cfg = HostConfig(target)
        self.addCleanup(self._dispose, cfg)
        return cfg

    @staticmethod
    def _dispose(cfg):
        try:
            cfg._reload_timer.stop()
        except RuntimeError:
            pass
        try:
            watcher = cfg._watcher
            paths = watcher.files() + watcher.directories()
            if paths:
                watcher.removePaths(paths)
        except RuntimeError:
            pass
        # Drain any queued zero-delay re-arm callbacks before deleting.
        try:
            qt_harness.process_events()
            cfg.deleteLater()
            qt_harness.process_events()
        except RuntimeError:
            pass

    def test_initial_default_and_path_property(self):
        cfg = self.make_config()
        self.assertEqual(cfg.scanIntervalSec, 300)
        self.assertEqual(cfg.path, str(self.cfg_path))
        self.assertEqual(cfg.property("scanIntervalSec"), 300)
        self.assertEqual(cfg.property("path"), str(self.cfg_path))

    def test_initial_value_reads_existing_file(self):
        write_scan_interval(120, self.cfg_path)
        cfg = self.make_config()
        self.assertEqual(cfg.scanIntervalSec, 120)

    def test_initial_invalid_or_corrupt_file_falls_back(self):
        self.cfg_path.write_text(json.dumps({"version": 1, "scanIntervalSec": 5}),
                                 encoding="utf-8")
        cfg = self.make_config()
        self.assertEqual(cfg.scanIntervalSec, 300)
        cfg._reload_timer.stop()
        self.cfg_path.write_text("{not-json", encoding="utf-8")
        cfg2 = self.make_config()
        self.assertEqual(cfg2.scanIntervalSec, 300)

    def test_host_config_uses_env_override_when_directory_omitted(self):
        write_scan_interval(90, self.cfg_path)
        with mock.patch.dict(os.environ, {"CACHY_PORTS_CONFIG_DIR": str(self.cfg_dir)}):
            cfg = self.make_config(directory=None)
        self.assertEqual(cfg.path, str(self.cfg_path))
        self.assertEqual(cfg.scanIntervalSec, 90)

    def test_set_scan_interval_writes_and_emits_on_change(self):
        cfg = self.make_config()
        changes = []
        cfg.scanIntervalSecChanged.connect(lambda: changes.append(cfg.scanIntervalSec))
        self.assertEqual(cfg.set_scan_interval(120), 120)
        self.assertEqual(cfg.scanIntervalSec, 120)
        self.assertEqual(changes, [120])
        stored = json.loads(self.cfg_path.read_text(encoding="utf-8"))
        self.assertEqual(stored, {"version": 1, "scanIntervalSec": 120})

        self.assertEqual(cfg.set_scan_interval(120), 120)
        self.assertEqual(changes, [120])

        self.assertEqual(cfg.set_scan_interval(45), 45)
        self.assertEqual(cfg.scanIntervalSec, 45)
        self.assertEqual(changes, [120, 45])
        self.assertEqual(read_raw(self.cfg_path)["scanIntervalSec"], 45)

    def test_set_scan_interval_normalizes_invalid_input(self):
        write_scan_interval(120, self.cfg_path)
        cfg = self.make_config()
        changes = []
        cfg.scanIntervalSecChanged.connect(lambda: changes.append(cfg.scanIntervalSec))
        self.assertEqual(cfg.set_scan_interval(5), 300)
        self.assertEqual(cfg.scanIntervalSec, 300)
        self.assertEqual(changes, [300])
        self.assertEqual(read_raw(self.cfg_path)["scanIntervalSec"], 300)

    def test_live_reload_external_atomic_and_direct_writes(self):
        cfg = self.make_config()
        changes = []
        cfg.scanIntervalSecChanged.connect(lambda: changes.append(cfg.scanIntervalSec))
        qt_harness.process_events()

        config_file = Path(cfg.path)
        write_scan_interval(120, config_file)
        self.assertTrue(
            qt_harness.wait_until(lambda: cfg.scanIntervalSec == 120, timeout_ms=3000),
            f"atomic write not reloaded; value={cfg.scanIntervalSec}",
        )
        self.assertEqual(changes, [120])

        config_file.write_text(json.dumps({"version": 1, "scanIntervalSec": 240}),
                               encoding="utf-8")
        self.assertTrue(
            qt_harness.wait_until(lambda: cfg.scanIntervalSec == 240, timeout_ms=3000),
            f"direct write not reloaded; value={cfg.scanIntervalSec}",
        )
        self.assertEqual(changes, [120, 240])

    def test_live_reload_corrupt_file_falls_back_to_default(self):
        write_scan_interval(120, self.cfg_path)
        cfg = self.make_config()
        changes = []
        cfg.scanIntervalSecChanged.connect(lambda: changes.append(cfg.scanIntervalSec))
        qt_harness.process_events()

        Path(cfg.path).write_text("{corrupt", encoding="utf-8")
        self.assertTrue(
            qt_harness.wait_until(lambda: cfg.scanIntervalSec == 300, timeout_ms=3000),
            f"corrupt file fallback not reloaded; value={cfg.scanIntervalSec}",
        )
        self.assertEqual(changes, [300])

    def test_reload_without_change_does_not_emit(self):
        cfg = self.make_config()
        changes = []
        cfg.scanIntervalSecChanged.connect(lambda: changes.append(cfg.scanIntervalSec))
        cfg.reload()
        cfg.reload()
        self.assertEqual(changes, [])
        self.assertEqual(cfg.scanIntervalSec, 300)


if __name__ == "__main__":
    unittest.main()
