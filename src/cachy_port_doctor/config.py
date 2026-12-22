"""Persistent configuration for the CachyOS Port Doctor frontend.

Reads and watches `~/.config/cachy-ports/config.json` (overridden by
`CACHY_PORTS_CONFIG_DIR` / `XDG_CONFIG_HOME`) with live disk reload and
QML-callable slots for SettingsView:
  * scanIntervalSec (30..3600, default 300)
  * themeMode ("omarchy" | "plasma", default "omarchy")
  * notificationsEnabled (bool, default False)
  * firewallCheck (bool, default False)
  * preferredInterface (str, default "")
"""

from __future__ import annotations

import json
import math
import os
import tempfile
from pathlib import Path

from PySide6.QtCore import Property, QFileSystemWatcher, QObject, QTimer, Signal, Slot

DEFAULT_SCAN_INTERVAL_SEC = 300
MIN_SCAN_INTERVAL_SEC = 30
MAX_SCAN_INTERVAL_SEC = 3600
VALID_THEME_MODES = ("omarchy", "plasma")


def config_dir() -> Path:
    override = os.environ.get("CACHY_PORTS_CONFIG_DIR")
    if override:
        return Path(override).expanduser()
    xdg = os.environ.get("XDG_CONFIG_HOME")
    base = Path(xdg).expanduser() if xdg else Path.home() / ".config"
    return base / "cachy-ports"


def config_path() -> Path:
    return config_dir() / "config.json"


def normalize_scan_interval(value) -> int:
    """Finite 30..3600 seconds, half-up rounded; else 300."""
    try:
        if isinstance(value, bool):
            raise ValueError("bool is not a number")
        number = float(value)
    except (TypeError, ValueError):
        return DEFAULT_SCAN_INTERVAL_SEC
    if not math.isfinite(number) or number < MIN_SCAN_INTERVAL_SEC or number > MAX_SCAN_INTERVAL_SEC:
        return DEFAULT_SCAN_INTERVAL_SEC
    return int(math.floor(number + 0.5))


def normalize_theme_mode(value) -> str:
    text = str(value or "").strip().lower()
    return text if text in VALID_THEME_MODES else "omarchy"


def normalize_bool(value, default: bool = False) -> bool:
    if isinstance(value, bool):
        return value
    if isinstance(value, (int, float)):
        return bool(value)
    if isinstance(value, str):
        text = value.strip().lower()
        if text in ("false", "off", "no", "0"):
            return False
        if text in ("true", "on", "yes", "1"):
            return True
    return default


def read_raw(path: Path | None = None) -> dict:
    target = path or config_path()
    try:
        data = json.loads(target.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return {}
    return data if isinstance(data, dict) else {}


def _atomic_write_json(target: Path, data: dict) -> None:
    target.parent.mkdir(parents=True, exist_ok=True)
    fd, tmp_name = tempfile.mkstemp(prefix="config.", suffix=".tmp", dir=str(target.parent))
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as handle:
            json.dump(data, handle, indent=2)
            handle.write("\n")
        os.replace(tmp_name, target)
    finally:
        try:
            os.unlink(tmp_name)
        except FileNotFoundError:
            pass


def read_scan_interval(path: Path | None = None) -> int:
    data = read_raw(path)
    return normalize_scan_interval(data.get("scanIntervalSec", DEFAULT_SCAN_INTERVAL_SEC))


def write_scan_interval(value: int, path: Path | None = None) -> int:
    """Validate and persist scanIntervalSec, keeping unrelated keys intact."""
    number = normalize_scan_interval(value)
    target = path or config_path()
    data = read_raw(target)
    if "version" not in data:
        data["version"] = 1
    data["scanIntervalSec"] = number
    _atomic_write_json(target, data)
    return number


def _write_key(key: str, value, path: Path | None = None) -> None:
    target = path or config_path()
    data = read_raw(target)
    if "version" not in data:
        data["version"] = 1
    data[key] = value
    _atomic_write_json(target, data)


class HostConfig(QObject):
    """QML-facing config object with live reload from disk and writable slots."""

    scanIntervalSecChanged = Signal()
    themeModeChanged = Signal()
    notificationsEnabledChanged = Signal()
    firewallCheckChanged = Signal()
    preferredInterfaceChanged = Signal()

    def __init__(self, directory: str | Path | None = None,
                 parent: QObject | None = None) -> None:
        super().__init__(parent)
        self._dir = Path(directory).expanduser() if directory else config_dir()
        self._path = self._dir / "config.json"
        raw = read_raw(self._path)
        self._scan_interval = normalize_scan_interval(raw.get("scanIntervalSec", DEFAULT_SCAN_INTERVAL_SEC))
        self._theme_mode = normalize_theme_mode(raw.get("themeMode", "omarchy"))
        self._notifications_enabled = normalize_bool(raw.get("notificationsEnabled", False), False)
        self._firewall_check = normalize_bool(raw.get("firewallCheck", False), False)
        self._preferred_interface = str(raw.get("preferredInterface", "") or "").strip()

        self._watcher = QFileSystemWatcher(self)
        self._reload_timer = QTimer(self)
        self._reload_timer.setSingleShot(True)
        self._reload_timer.setInterval(120)
        self._reload_timer.timeout.connect(self.reload)
        self._watcher.directoryChanged.connect(self._on_path_changed)
        self._watcher.fileChanged.connect(self._on_path_changed)
        self._ancestor_watch: str | None = None
        self._install_watch()

    def _nearest_existing_ancestor(self) -> Path | None:
        candidate = self._dir
        while not candidate.exists() and candidate != candidate.parent:
            candidate = candidate.parent
        return candidate if candidate.exists() else None

    def _install_watch(self) -> None:
        paths = []
        if self._dir.is_dir():
            paths.append(str(self._dir))
        if self._path.is_file():
            paths.append(str(self._path))
        if paths and self._ancestor_watch is not None:
            self._watcher.removePath(self._ancestor_watch)
            self._ancestor_watch = None
        if not paths:
            ancestor = self._nearest_existing_ancestor()
            if ancestor is not None:
                paths.append(str(ancestor))
                self._ancestor_watch = str(ancestor)
        if paths:
            existing = set(self._watcher.files()) | set(self._watcher.directories())
            missing = [p for p in paths if p not in existing]
            if missing:
                self._watcher.addPaths(missing)

    def _on_path_changed(self, _path: str) -> None:
        self._reload_timer.start()
        QTimer.singleShot(0, self._install_watch)

    def reload(self) -> None:
        self._install_watch()
        raw = read_raw(self._path)
        interval = normalize_scan_interval(raw.get("scanIntervalSec", DEFAULT_SCAN_INTERVAL_SEC))
        if interval != self._scan_interval:
            self._scan_interval = interval
            self.scanIntervalSecChanged.emit()
        theme = normalize_theme_mode(raw.get("themeMode", "omarchy"))
        if theme != self._theme_mode:
            self._theme_mode = theme
            self.themeModeChanged.emit()
        notif = normalize_bool(raw.get("notificationsEnabled", False), False)
        if notif != self._notifications_enabled:
            self._notifications_enabled = notif
            self.notificationsEnabledChanged.emit()
        fw = normalize_bool(raw.get("firewallCheck", False), False)
        if fw != self._firewall_check:
            self._firewall_check = fw
            self.firewallCheckChanged.emit()
        iface = str(raw.get("preferredInterface", "") or "").strip()
        if iface != self._preferred_interface:
            self._preferred_interface = iface
            self.preferredInterfaceChanged.emit()

    @Property(str, constant=True)
    def path(self) -> str:  # noqa: N802
        return str(self._path)

    @Property(int, notify=scanIntervalSecChanged)
    def scanIntervalSec(self) -> int:  # noqa: N802
        return self._scan_interval

    @Property(str, notify=themeModeChanged)
    def themeMode(self) -> str:  # noqa: N802
        return self._theme_mode

    @Property(bool, notify=notificationsEnabledChanged)
    def notificationsEnabled(self) -> bool:  # noqa: N802
        return self._notifications_enabled

    @Property(bool, notify=firewallCheckChanged)
    def firewallCheck(self) -> bool:  # noqa: N802
        return self._firewall_check

    @Property(str, notify=preferredInterfaceChanged)
    def preferredInterface(self) -> str:  # noqa: N802
        return self._preferred_interface

    def set_scan_interval(self, value: int) -> int:
        number = write_scan_interval(value, self._path)
        self._install_watch()
        if number != self._scan_interval:
            self._scan_interval = number
            self.scanIntervalSecChanged.emit()
        return number

    @Slot(int, result=int)
    def setScanInterval(self, value: int) -> int:  # noqa: N802
        return self.set_scan_interval(value)

    @Slot(str, result=str)
    def setThemeMode(self, value: str) -> str:  # noqa: N802
        mode = normalize_theme_mode(value)
        _write_key("themeMode", mode, self._path)
        self._install_watch()
        if mode != self._theme_mode:
            self._theme_mode = mode
            self.themeModeChanged.emit()
        return mode

    @Slot(bool, result=bool)
    def setNotificationsEnabled(self, value: bool) -> bool:  # noqa: N802
        enabled = bool(value)
        _write_key("notificationsEnabled", enabled, self._path)
        self._install_watch()
        if enabled != self._notifications_enabled:
            self._notifications_enabled = enabled
            self.notificationsEnabledChanged.emit()
        return enabled

    @Slot(bool, result=bool)
    def setFirewallCheck(self, value: bool) -> bool:  # noqa: N802
        enabled = bool(value)
        _write_key("firewallCheck", enabled, self._path)
        self._install_watch()
        if enabled != self._firewall_check:
            self._firewall_check = enabled
            self.firewallCheckChanged.emit()
        return enabled

    @Slot(str, result=str)
    def setPreferredInterface(self, value: str) -> str:  # noqa: N802
        iface = str(value or "").strip()[:32]
        _write_key("preferredInterface", iface, self._path)
        self._install_watch()
        if iface != self._preferred_interface:
            self._preferred_interface = iface
            self.preferredInterfaceChanged.emit()
        return iface
