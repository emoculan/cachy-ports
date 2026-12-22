#!/usr/bin/env python3
"""Host tests for Port Doctor app bridge, tray availability, version and QML smoke."""
import contextlib
import io
import json
import os
import signal
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "src"))
sys.path.insert(0, str(Path(__file__).resolve().parent))

import qt_harness  # noqa: E402

from cachy_port_doctor.app import (  # noqa: E402
    APP_TITLE,
    HostBridge,
    SingleInstanceServer,
    TrayController,
    _compat_qml_dir,
    _create_tray_available,
    is_safe_local_url,
    main,
    scanner_path,
    tray_icon,
)

PYTHON = "/usr/bin/python3"
HOST_SMOKE = ROOT / "tests" / "port_doctor" / "host_smoke.py"
FAKE_SCANNER = ROOT / "tests" / "port_doctor" / "fake_scanner.py"

EXPECTED_HOST_RESULT = {
    "loaded": True,
    "hostsAll": 2,
    "onlineCount": 2,
    "openPorts": 3,
    "lanFailed": False,
    "machineHostname": "cachy-lab",
    "listeners": 1,
    "connections": 1,
    "scanning": False,
    "scanIntervalSec": 300,
    "windowTitle": "Port Doctor",
    "profile": "standard",
    "history": 1,
    "warnings": [],
}


class _FakeApp:
    def __init__(self, platform):
        self._platform = platform

    def platformName(self):
        return self._platform


class TrayIconTests(unittest.TestCase):
    def setUp(self):
        qt_harness.ensure_app()

    def test_tray_icon_is_non_null_with_expected_pixmaps(self):
        icon = tray_icon()
        self.assertFalse(icon.isNull())
        sizes = {(size.width(), size.height()) for size in icon.availableSizes()}
        self.assertEqual(sizes, {(22, 22), (32, 32), (48, 48)})
        for size in (22, 32, 48):
            with self.subTest(size=size):
                pixmap = icon.pixmap(size, size)
                self.assertFalse(pixmap.isNull())
                self.assertGreater(pixmap.width(), 0)
                self.assertGreater(pixmap.height(), 0)
                self.assertFalse(pixmap.toImage().isNull())


class CreateTrayAvailableTests(unittest.TestCase):
    def _patched_env(self, updates=None, remove=()):
        env = dict(os.environ)
        for key in remove:
            env.pop(key, None)
        if updates:
            env.update(updates)
        patcher = mock.patch.dict(os.environ, env, clear=True)
        self.addCleanup(patcher.stop)
        patcher.start()

    def test_offscreen_real_app_disables_tray(self):
        app = qt_harness.ensure_app()
        self._patched_env(remove=("CACHY_PORTS_NO_TRAY",))
        self.assertEqual(app.platformName(), "offscreen")
        self.assertFalse(_create_tray_available(app))

    def test_no_tray_env_disables_gui_platforms(self):
        self._patched_env({"CACHY_PORTS_NO_TRAY": "1"})
        self.assertFalse(_create_tray_available(_FakeApp("xcb")))
        self.assertFalse(_create_tray_available(_FakeApp("wayland")))

    def test_gui_platforms_enable_tray_and_headless_disable(self):
        self._patched_env(remove=("CACHY_PORTS_NO_TRAY",))
        self.assertTrue(_create_tray_available(_FakeApp("xcb")))
        self.assertTrue(_create_tray_available(_FakeApp("wayland")))
        self.assertFalse(_create_tray_available(_FakeApp("minimal")))
        self.assertFalse(_create_tray_available(_FakeApp("offscreen")))

    def test_non_one_no_tray_env_value_keeps_tray_enabled(self):
        self._patched_env({"CACHY_PORTS_NO_TRAY": "0"})
        self.assertTrue(_create_tray_available(_FakeApp("xcb")))


class HostBridgeTests(unittest.TestCase):
    def setUp(self):
        qt_harness.ensure_app()

    def test_defaults_and_qml_properties(self):
        bridge = HostBridge("/opt/cachy/scanner.py", True)
        self.assertEqual(APP_TITLE, "Port Doctor")
        self.assertEqual(bridge.scannerPath, "/opt/cachy/scanner.py")
        self.assertTrue(bridge.trayAvailable)
        self.assertFalse(bridge.trayActive)
        self.assertEqual(bridge.trayTooltip, "Port Doctor")
        self.assertEqual(bridge.property("scannerPath"), "/opt/cachy/scanner.py")
        self.assertEqual(bridge.property("trayAvailable"), True)
        self.assertEqual(bridge.property("trayActive"), False)
        self.assertEqual(bridge.property("trayTooltip"), "Port Doctor")

        other = HostBridge("", False)
        self.assertEqual(other.scannerPath, "")
        self.assertFalse(other.trayAvailable)
        self.assertFalse(other.trayActive)

    def test_tray_active_setter_emits_only_on_change(self):
        bridge = HostBridge("/scanner.py", True)
        events = []
        bridge.trayActiveChanged.connect(lambda: events.append(bridge.trayActive))
        bridge.trayActive = True
        bridge.trayActive = True
        bridge.trayActive = 1
        self.assertTrue(bridge.trayActive)
        self.assertEqual(events, [True])
        bridge.trayActive = False
        bridge.trayActive = 0
        self.assertFalse(bridge.trayActive)
        self.assertEqual(events, [True, False])

        qml_bridge = HostBridge("/scanner.py", True)
        qml_events = []
        qml_bridge.trayActiveChanged.connect(lambda: qml_events.append(qml_bridge.trayActive))
        qml_bridge.setProperty("trayActive", True)
        self.assertTrue(qml_bridge.trayActive)
        self.assertEqual(qml_events, [True])

    def test_tray_tooltip_setter_emits_and_falls_back_to_title(self):
        bridge = HostBridge("/scanner.py", True)
        events = []
        bridge.trayTooltipChanged.connect(lambda: events.append(bridge.trayTooltip))
        tooltip = "Port Doctor · 2 hosts · 3 open ports"
        bridge.trayTooltip = tooltip
        bridge.trayTooltip = tooltip
        self.assertEqual(bridge.trayTooltip, tooltip)
        self.assertEqual(events, [tooltip])

        bridge.trayTooltip = ""
        self.assertEqual(bridge.trayTooltip, "Port Doctor")
        bridge.trayTooltip = ""
        bridge.trayTooltip = None
        self.assertEqual(bridge.trayTooltip, "Port Doctor")
        self.assertEqual(events, [tooltip, "Port Doctor"])

        bridge.trayTooltip = "Custom status"
        self.assertEqual(bridge.trayTooltip, "Custom status")
        self.assertEqual(events, [tooltip, "Port Doctor", "Custom status"])

    def test_request_signals_emit(self):
        bridge = HostBridge("/scanner.py", True)
        toggles = []
        rescans = []
        bridge.toggleWindowRequested.connect(lambda: toggles.append(1))
        bridge.rescanRequested.connect(lambda: rescans.append(1))
        bridge.toggleWindowRequested.emit()
        bridge.toggleWindowRequested.emit()
        bridge.rescanRequested.emit()
        self.assertEqual(toggles, [1, 1])
        self.assertEqual(rescans, [1])


class TrayControllerTests(unittest.TestCase):
    def setUp(self):
        qt_harness.ensure_app()

    def test_start_returns_false_when_tray_unavailable(self):
        bridge = HostBridge("/scanner.py", False)
        controller = TrayController(bridge)
        self.addCleanup(self._dispose, controller)
        self.assertFalse(controller.start())
        self.assertIsNone(controller._item)
        self.assertIsNone(controller._systray)
        self.assertIsNone(controller._menu)

    @staticmethod
    def _dispose(controller):
        try:
            controller.deleteLater()
        except RuntimeError:
            pass
        qt_harness.process_events()


class MainTests(unittest.TestCase):
    def test_version_prints_and_returns_zero(self):
        for argv in (["--version"], ["--hidden", "--version"]):
            with self.subTest(argv=argv):
                stdout = io.StringIO()
                stderr = io.StringIO()
                with contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
                    rc = main(argv)
                self.assertEqual(rc, 0)
                self.assertEqual(
                    stdout.getvalue(),
                    "cachy-port-doctor 0.5.0 (CachyOS KDE Suite)\n",
                )
                self.assertEqual(stderr.getvalue(), "")

    def test_safe_local_url_boundary(self):
        self.assertTrue(is_safe_local_url("http://localhost:3000"))
        self.assertTrue(is_safe_local_url("https://192.168.1.1:8443"))
        self.assertTrue(is_safe_local_url("http://100.64.0.10:8080"))
        self.assertTrue(is_safe_local_url("http://[::1]:5173"))
        self.assertTrue(is_safe_local_url("http://[::ffff:127.0.0.1]:8080"))
        self.assertTrue(is_safe_local_url("http://[fd00::1]:8080"))
        self.assertFalse(is_safe_local_url("https://example.com:443"))
        self.assertFalse(is_safe_local_url("javascript:alert(1)"))
        self.assertFalse(is_safe_local_url("http://1.1.1.1:80"))
        self.assertFalse(is_safe_local_url("http://0.0.0.0:8080"))
        self.assertFalse(is_safe_local_url("http://[::]:8080"))
        self.assertFalse(is_safe_local_url("http://[2002:0101:0101::1]:8080"))
        self.assertFalse(is_safe_local_url("http://[127.0.0.1]:8080"))
        self.assertFalse(is_safe_local_url("http://127.0.0.1:8080/delete?all=1"))
        self.assertFalse(is_safe_local_url("http://127.0.0.1:8080?"))
        self.assertFalse(is_safe_local_url("http://127.0.0.1:8080#"))
        self.assertFalse(is_safe_local_url("http://[::1]:80?"))
        self.assertFalse(is_safe_local_url("http://[::1]:80#"))
        self.assertFalse(is_safe_local_url("http://[::1%anything;evil]:80"))
        self.assertFalse(is_safe_local_url("http://[fe80::1%\x00]:80"))
        self.assertFalse(is_safe_local_url("HTTP://localhost:3000"))
        self.assertFalse(is_safe_local_url("http://012.0.0.1:80"))
        self.assertFalse(is_safe_local_url("http://127.0.0.1:0080"))
        self.assertFalse(is_safe_local_url("http://localhost"))
        self.assertFalse(is_safe_local_url("http://localhost:+80"))
        self.assertFalse(is_safe_local_url("http://user:pass@localhost:3000"))

    def test_single_instance_server_activates_and_forwards_page_and_search(self):
        qt_harness.ensure_app()
        bridge = HostBridge("/scanner", False)
        received = []
        bridge.activateRequested.connect(lambda p, s: received.append((p, s)))
        sock_name = f"cachy-test-single-{os.getpid()}"
        srv = SingleInstanceServer(sock_name, bridge)
        self.assertTrue(srv.listen())
        self.addCleanup(srv.deleteLater)
        self.assertTrue(SingleInstanceServer.try_activate_existing(sock_name, "ports", "5432"))
        self.assertTrue(qt_harness.wait_until(lambda: len(received) == 1, timeout_ms=2000))
        self.assertEqual(received[0], ("ports", "5432"))

    def test_single_instance_server_rejects_oversized_and_sanitizes_inputs(self):
        from PySide6.QtNetwork import QLocalSocket
        qt_harness.ensure_app()
        bridge = HostBridge("/scanner", False)
        received = []
        bridge.activateRequested.connect(lambda p, s: received.append((p, s)))
        sock_name = f"cachy-test-sec-{os.getpid()}"
        srv = SingleInstanceServer(sock_name, bridge)
        self.assertTrue(srv.listen())
        self.addCleanup(srv.deleteLater)

        # Oversized payload (> 4 KiB) must be dropped without activating.
        big = QLocalSocket()
        big.connectToServer(sock_name)
        self.assertTrue(big.waitForConnected(500))
        big.write(b'{"page":"ports","search":"' + (b"A" * 5000) + b'"}\n')
        big.flush()
        big.waitForBytesWritten(300)
        big.disconnectFromServer()
        qt_harness.wait_until(lambda: False, timeout_ms=120)
        self.assertEqual(received, [])

        # Non-dict JSON payloads (e.g. arrays/numbers) must be ignored without activating.
        non_dict = QLocalSocket()
        non_dict.connectToServer(sock_name)
        self.assertTrue(non_dict.waitForConnected(500))
        non_dict.write(b"[1, 2, 3]\n")
        non_dict.flush()
        non_dict.waitForBytesWritten(300)
        non_dict.disconnectFromServer()
        qt_harness.wait_until(lambda: False, timeout_ms=120)
        self.assertEqual(received, [])

        # Unknown page is stripped to "" and search is capped at 128 chars.
        self.assertTrue(
            SingleInstanceServer.try_activate_existing(sock_name, "../../etc/passwd", "x" * 300)
        )
        self.assertTrue(qt_harness.wait_until(lambda: len(received) == 1, timeout_ms=2000))
        self.assertEqual(received[0], ("", "x" * 128))
        srv.close()

    def test_single_instance_server_never_unlinks_live_socket_on_race(self):
        qt_harness.ensure_app()
        bridge1 = HostBridge("/scanner", False)
        bridge2 = HostBridge("/scanner", False)
        received1 = []
        bridge1.activateRequested.connect(lambda p, s: received1.append((p, s)))
        sock_name = f"cachy-test-race-{os.getpid()}"
        srv1 = SingleInstanceServer(sock_name, bridge1)
        srv2 = SingleInstanceServer(sock_name, bridge2)
        self.addCleanup(srv1.close)
        self.addCleanup(srv2.close)

        self.assertTrue(srv1.listen())
        # Competing instance must fail listen() without unlinking srv1's live socket.
        self.assertFalse(srv2.listen())
        self.assertTrue(SingleInstanceServer.try_activate_existing(sock_name, "ports", "3000"))
        self.assertTrue(qt_harness.wait_until(lambda: len(received1) == 1, timeout_ms=2000))
        self.assertEqual(received1[0], ("ports", "3000"))

    def test_export_text_uses_private_fallback_and_never_clobbers_or_follows_symlinks(self):
        qt_harness.ensure_app()
        bridge = HostBridge("/scanner", False)
        with tempfile.TemporaryDirectory(prefix="cachy-export-") as tmp:
            fake_home = Path(tmp) / "home"
            fake_home.mkdir()
            xdg_data = Path(tmp) / "xdg-data"
            with (
                mock.patch.dict(os.environ, {"HOME": str(fake_home), "XDG_DATA_HOME": str(xdg_data)}),
                mock.patch("pathlib.Path.home", return_value=fake_home),
            ):
                first = Path(bridge.exportText("report.json", '{"a":1}\n'))
                self.assertTrue(first.is_file())
                self.assertTrue(str(first).startswith(str(xdg_data / "cachy-ports" / "exports")))
                self.assertEqual(first.stat().st_mode & 0o777, 0o600)

                # Calling again with the same name must not clobber the first file.
                second = Path(bridge.exportText("report.json", '{"a":2}\n'))
                self.assertTrue(second.is_file())
                self.assertNotEqual(first, second)
                self.assertEqual(first.read_text(encoding="utf-8"), '{"a":1}\n')
                self.assertEqual(second.read_text(encoding="utf-8"), '{"a":2}\n')

                # Symlink pre-planted at target filename must not be followed.
                victim = Path(tmp) / "victim.txt"
                victim.write_text("KEEP", encoding="utf-8")
                (xdg_data / "cachy-ports" / "exports" / "trap.txt").symlink_to(victim)
                third = Path(bridge.exportText("trap.txt", "OVERWRITE"))
                self.assertTrue(third.is_file())
                self.assertEqual(victim.read_text(encoding="utf-8"), "KEEP")

    def test_rules_json_rejects_symlinks_and_oversized_payloads(self):
        qt_harness.ensure_app()
        bridge = HostBridge("/scanner", False)
        with tempfile.TemporaryDirectory(prefix="cachy-rules-sec-") as tmp:
            cfg = Path(tmp) / "cfg"
            cfg.mkdir()
            secret = Path(tmp) / "secret.json"
            secret.write_text('{"secret":true}\n', encoding="utf-8")
            rules_file = cfg / "rules.json"
            rules_file.symlink_to(secret)
            with mock.patch.dict(os.environ, {"CACHY_PORTS_CONFIG_DIR": str(cfg)}):
                # Symlink read must fail closed to "{}".
                self.assertEqual(bridge.readRulesJson(), "{}")
                # Symlink overwrite must be refused.
                err = bridge.saveRulesJson('{"version":1}')
                self.assertIn("symlink", err.lower())
                self.assertEqual(secret.read_text(encoding="utf-8"), '{"secret":true}\n')

                # Replace symlink with normal file: valid save & read work.
                rules_file.unlink()
                self.assertEqual(bridge.saveRulesJson('{"version":1}'), "")
                self.assertEqual(json.loads(bridge.readRulesJson()), {"version": 1})

                # Oversized save (> 256 KiB) must be refused.
                huge = json.dumps({"pad": "A" * (260 * 1024)})
                self.assertIn("limit", bridge.saveRulesJson(huge).lower())

                # Oversized file on disk must fail closed to "{}".
                rules_file.write_text(huge, encoding="utf-8")
                self.assertEqual(bridge.readRulesJson(), "{}")

    def test_scanner_path_honors_env_override(self):
        with mock.patch.dict(os.environ, {"CACHY_PORTS_SCANNER": "/tmp/custom-scanner.py"}):
            self.assertEqual(scanner_path(), "/tmp/custom-scanner.py")

    def test_repo_local_paths_win_over_installed_usr_paths(self):
        env = {k: v for k, v in os.environ.items()
               if k not in ("CACHY_PORTS_SCANNER", "CACHY_PORTS_QML_DIR")}
        with mock.patch.dict(os.environ, env, clear=True):
            self.assertEqual(Path(scanner_path()), ROOT / "target" / "release" / "cachy-ports")
            self.assertEqual(_compat_qml_dir(), ROOT / "src" / "qml")

    def test_installed_usr_fallback_when_repo_paths_absent(self):
        env = {k: v for k, v in os.environ.items()
               if k not in ("CACHY_PORTS_SCANNER", "CACHY_PORTS_QML_DIR")}
        with tempfile.TemporaryDirectory(prefix="cachy-installed-") as tmp:
            fake_pkg = Path(tmp) / "lib" / "cachy-ports" / "cachy_port_doctor"
            fake_pkg.mkdir(parents=True)
            with (
                mock.patch.dict(os.environ, env, clear=True),
                mock.patch("cachy_port_doctor.app._package_dir", return_value=fake_pkg),
            ):
                if Path("/usr/bin/cachy-ports").is_file():
                    self.assertEqual(scanner_path(), "/usr/bin/cachy-ports")
                if Path("/usr/lib/qt6/qml/qs/Commons").is_dir():
                    self.assertEqual(_compat_qml_dir(), Path("/usr/lib/qt6/qml"))


class SmokeSubprocessTests(unittest.TestCase):
    def _run_smoke(self, cfg_dir, tmp_root):
        env = {
            key: value
            for key, value in os.environ.items()
            if not key.startswith("FAKE_SCANNER_")
        }
        env.pop("CACHY_PORTS_QML_DIR", None)
        env.pop("CACHY_PORTS_DOCTOR_QML_DIR", None)
        env.update({
            "HOME": str(tmp_root),
            "PYTHONDONTWRITEBYTECODE": "1",
            "QT_QPA_PLATFORM": "offscreen",
            "CACHY_PORTS_CONFIG_DIR": str(cfg_dir),
            "CACHY_PORTS_SCANNER": str(FAKE_SCANNER),
            "HOST_TEST_WAIT_MS": "1400",
            "XDG_CONFIG_HOME": str(tmp_root / "xdg-config"),
            "XDG_DATA_HOME": str(tmp_root / "xdg-data"),
            "XDG_CACHE_HOME": str(tmp_root / "xdg-cache"),
        })
        proc = subprocess.Popen(
            [PYTHON, "-B", str(HOST_SMOKE)],
            cwd=str(ROOT),
            env=env,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            start_new_session=True,
        )
        try:
            try:
                stdout, stderr = proc.communicate(timeout=20)
            except subprocess.TimeoutExpired:
                try:
                    os.killpg(proc.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                stdout, stderr = proc.communicate(timeout=5)
                self.fail(
                    f"host_smoke timed out after 20s\nstdout={stdout!r}\nstderr={stderr!r}"
                )
        finally:
            if proc.poll() is None:
                try:
                    os.killpg(proc.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                proc.kill()
                proc.communicate(timeout=5)
        self.assertEqual(
            proc.returncode, 0,
            f"host_smoke failed rc={proc.returncode}\nstdout={stdout}\nstderr={stderr}",
        )
        payloads = []
        for line in stdout.splitlines():
            if line.startswith("HOST_RESULT "):
                payloads.append(json.loads(line[len("HOST_RESULT "):]))
        self.assertEqual(
            len(payloads), 1,
            f"expected one HOST_RESULT line\nstdout={stdout}\nstderr={stderr}",
        )
        self.assertNotIn(
            "timeout", payloads[0],
            f"host_smoke timed out\nstdout={stdout}\nstderr={stderr}",
        )
        return payloads[0], stdout, stderr

    def test_host_smoke_default_config(self):
        with tempfile.TemporaryDirectory(prefix="cachy-doctor-smoke-") as tmp:
            tmp_root = Path(tmp)
            cfg_dir = tmp_root / "config"
            cfg_dir.mkdir()
            result, stdout, stderr = self._run_smoke(cfg_dir, tmp_root)
        self.assertEqual(
            result, EXPECTED_HOST_RESULT,
            f"host_smoke mismatch\nstdout={stdout}\nstderr={stderr}",
        )
        self.assertEqual(result["warnings"], [])

    def test_host_smoke_propagates_config_scan_interval_120(self):
        with tempfile.TemporaryDirectory(prefix="cachy-doctor-smoke120-") as tmp:
            tmp_root = Path(tmp)
            cfg_dir = tmp_root / "config"
            cfg_dir.mkdir()
            (cfg_dir / "config.json").write_text(
                json.dumps({"version": 1, "scanIntervalSec": 120}),
                encoding="utf-8",
            )
            result, stdout, stderr = self._run_smoke(cfg_dir, tmp_root)
        expected = dict(EXPECTED_HOST_RESULT)
        expected["scanIntervalSec"] = 120
        self.assertEqual(
            result, expected,
            f"host_smoke mismatch with 120s config\nstdout={stdout}\nstderr={stderr}",
        )
        self.assertEqual(result["warnings"], [])


if __name__ == "__main__":
    unittest.main()
