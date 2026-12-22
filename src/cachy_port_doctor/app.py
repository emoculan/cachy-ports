"""Port Doctor — native CachyOS/KDE host (PySide6 + QtQuick + SNI tray).

Features:
  * Single-instance guard via QLocalServer/QLocalSocket (raises existing window
    and navigates to requested `--page` / `--search` when re-launched).
  * KStatusNotifierItem tray icon with QSystemTrayIcon fallback.
  * Live-reloaded HostConfig bound to ~/.config/cachy-ports/config.json.
  * Safe zero-shell host slots: openUrl, copyText, exportText, sendNotification,
    readRulesJson, saveRulesJson.
"""

from __future__ import annotations

import datetime
import fcntl
import ipaddress
import json
import os
import re
import stat
import sys
import tempfile
import time
from pathlib import Path
from urllib.parse import urlparse

from PySide6.QtCore import Property, QObject, QProcess, Qt, Signal, Slot
from PySide6.QtGui import QColor, QGuiApplication, QIcon, QPainter, QPen, QPixmap
from PySide6.QtNetwork import QLocalServer, QLocalSocket
from PySide6.QtWidgets import QApplication, QMenu, QSystemTrayIcon

from .config import HostConfig, config_dir

APP_NAME = "cachy-port-doctor"
APP_TITLE = "Port Doctor"
APP_VERSION = "0.5.0"

_SAFE_FILENAME_RE = re.compile(r"[^A-Za-z0-9._-]")
_VALID_PAGES = frozenset({
    "topology",
    "devices",
    "ports",
    "services",
    "machine",
    "watch",
    "history",
    "settings",
})
_MAX_IPC_BYTES = 4096
_MAX_SEARCH_CHARS = 128
_MAX_RULES_BYTES = 256 * 1024


def _read_private_file(path: Path, max_bytes: int = _MAX_RULES_BYTES) -> str | None:
    """Race-free reader for user-owned JSON config files (O_NOFOLLOW + fstat)."""
    flags = (
        os.O_RDONLY
        | getattr(os, "O_NOFOLLOW", 0)
        | getattr(os, "O_NONBLOCK", 0)
        | getattr(os, "O_CLOEXEC", 0)
    )
    try:
        fd = os.open(str(path), flags)
    except FileNotFoundError:
        return None
    except OSError:
        return None
    try:
        st = os.fstat(fd)
        if not stat.S_ISREG(st.st_mode):
            return None
        if hasattr(os, "geteuid") and st.st_uid != os.geteuid():
            return None
        if st.st_size > max_bytes:
            return None
        chunks: list[bytes] = []
        total = 0
        while True:
            chunk = os.read(fd, 4096)
            if not chunk:
                break
            total += len(chunk)
            if total > max_bytes:
                return None
            chunks.append(chunk)
        return b"".join(chunks).decode("utf-8", "replace")
    except OSError:
        return None
    finally:
        os.close(fd)


def _fallback_export_dir() -> Path:
    xdg = os.environ.get("XDG_DATA_HOME", "").strip()
    base = Path(xdg).expanduser() if xdg else (Path.home() / ".local" / "share")
    out = base / "cachy-ports" / "exports"
    out.mkdir(parents=True, exist_ok=True, mode=0o700)
    try:
        os.chmod(out, 0o700)
    except OSError:
        pass
    return out


def _package_dir() -> Path:
    return Path(__file__).resolve().parent


def _qml_dir() -> Path:
    """Directory holding CachyPortDoctor.qml and views."""
    override = os.environ.get("CACHY_PORTS_DOCTOR_QML_DIR")
    if override:
        return Path(override).expanduser()
    return _package_dir() / "qml"


def _compat_qml_dir() -> Path:
    """Directory holding the qs.Commons / qs.Ui compat modules."""
    override = os.environ.get("CACHY_PORTS_QML_DIR")
    if override:
        return Path(override).expanduser()
    repo = _package_dir().parent / "qml"
    if (repo / "qs" / "Commons").is_dir():
        return repo
    for candidate in (Path("/usr/lib/qt6/qml"), Path("/usr/share/cachy-ports/qml")):
        if (candidate / "qs" / "Commons").is_dir():
            return candidate
    return repo


def scanner_path() -> str:
    """Locate the backend: env override, repo Rust binary, installed binary."""
    override = os.environ.get("CACHY_PORTS_SCANNER")
    if override:
        return override
    repo_root = _package_dir().parent.parent
    for candidate in (
        repo_root / "target" / "release" / "cachy-ports",
        repo_root / "target" / "debug" / "cachy-ports",
        Path("/usr/bin/cachy-ports"),
    ):
        if candidate.is_file():
            return str(candidate)
    return str(repo_root / "target" / "release" / "cachy-ports")


_SAFE_LOCAL_IPV4_NETS = (
    ipaddress.ip_network("127.0.0.0/8"),
    ipaddress.ip_network("10.0.0.0/8"),
    ipaddress.ip_network("172.16.0.0/12"),
    ipaddress.ip_network("192.168.0.0/16"),
    ipaddress.ip_network("169.254.0.0/16"),
    ipaddress.ip_network("100.64.0.0/10"),
)
_SAFE_LOCAL_IPV6_NETS = (
    ipaddress.ip_network("::1/128"),
    ipaddress.ip_network("fc00::/7"),
    ipaddress.ip_network("fe80::/10"),
)


def _is_safe_local_ipv4(ip: ipaddress.IPv4Address) -> bool:
    return any(ip in net for net in _SAFE_LOCAL_IPV4_NETS)


def is_safe_local_url(url: str) -> bool:
    """Allow only http/https origin URLs pointing to localhost or a local/private IP with an explicit port."""
    raw = str(url or "")
    if raw != raw.strip() or not raw:
        return False
    if any(ch.isspace() for ch in raw):
        return False
    try:
        parsed = urlparse(raw)
    except ValueError:
        return False
    if parsed.scheme not in ("http", "https"):
        return False
    if parsed.username or parsed.password:
        return False
    if parsed.path or parsed.params or parsed.query or parsed.fragment:
        return False
    authority = parsed.netloc
    if not authority or "@" in authority:
        return False
    bracketed_v6 = authority.startswith("[")
    if bracketed_v6:
        if "]:" not in authority:
            return False
        host_part, port_part = authority[1:].split("]:", 1)
    else:
        if ":" not in authority:
            return False
        host_part, port_part = authority.rsplit(":", 1)
    if not port_part.isascii() or not port_part.isdigit():
        return False
    port = int(port_part)
    if not (1 <= port <= 65535):
        return False
    if not bracketed_v6 and host_part == "localhost":
        return True
    try:
        if bracketed_v6:
            ip6 = ipaddress.IPv6Address(host_part)
            if ip6.ipv4_mapped is not None:
                return _is_safe_local_ipv4(ip6.ipv4_mapped)
            return any(ip6 in net for net in _SAFE_LOCAL_IPV6_NETS)
        ip4 = ipaddress.IPv4Address(host_part)
        return _is_safe_local_ipv4(ip4)
    except ValueError:
        return False


def tray_icon(active: bool = False) -> QIcon:
    """Radar mark matching the bar glyph's shape: sweep, arcs and a blip."""
    ink = QColor("#a55555") if active else QColor("#cacccc")
    icon = QIcon()
    for size in (22, 32, 48):
        pm = QPixmap(size, size)
        pm.fill(Qt.GlobalColor.transparent)
        p = QPainter(pm)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        c = size / 2.0
        pen = QPen(ink)
        pen.setWidthF(max(1.3, size / 15.0))
        p.setPen(pen)
        r = size * 0.38
        p.drawArc(int(c - r), int(c - r), int(2 * r), int(2 * r), 90 * 16, 90 * 16)
        r2 = size * 0.24
        p.drawArc(int(c - r2), int(c - r2), int(2 * r2), int(2 * r2), 90 * 16, 90 * 16)
        p.drawLine(int(c), int(c), int(c - size * 0.34), int(c + size * 0.34))
        p.setBrush(QColor("#cacccc") if not active else ink)
        p.setPen(Qt.PenStyle.NoPen)
        dot = max(2.0, size * 0.13)
        p.drawEllipse(int(c + size * 0.12 - dot / 2), int(c - size * 0.26 - dot / 2), int(dot), int(dot))
        p.end()
        icon.addPixmap(pm)
    return icon


class HostBridge(QObject):
    """`appHost` context object: tray state, single-instance activation, safe host slots."""

    toggleWindowRequested = Signal()
    rescanRequested = Signal()
    activateRequested = Signal(str, str)
    trayAvailableChanged = Signal()
    trayActiveChanged = Signal()
    trayTooltipChanged = Signal()

    def __init__(self, scanner: str, tray_available: bool,
                 parent: QObject | None = None) -> None:
        super().__init__(parent)
        self._scanner = scanner
        self._tray_available = tray_available
        self._tray_active = False
        self._tray_tooltip = APP_TITLE

    @Property(str, constant=True)
    def scannerPath(self) -> str:  # noqa: N802
        return self._scanner

    @Property(str, constant=True)
    def appVersion(self) -> str:  # noqa: N802
        return APP_VERSION

    @Property(bool, notify=trayAvailableChanged)
    def trayAvailable(self) -> bool:  # noqa: N802
        return self._tray_available

    @trayAvailable.setter
    def trayAvailable(self, value: bool) -> None:  # noqa: N802
        value = bool(value)
        if value != self._tray_available:
            self._tray_available = value
            self.trayAvailableChanged.emit()

    @Property(bool, notify=trayActiveChanged)
    def trayActive(self) -> bool:  # noqa: N802
        return self._tray_active

    @trayActive.setter
    def trayActive(self, value: bool) -> None:  # noqa: N802
        value = bool(value)
        if value != self._tray_active:
            self._tray_active = value
            self.trayActiveChanged.emit()

    @Property(str, notify=trayTooltipChanged)
    def trayTooltip(self) -> str:  # noqa: N802
        return self._tray_tooltip

    @trayTooltip.setter
    def trayTooltip(self, value: str) -> None:  # noqa: N802
        text = str(value or APP_TITLE)
        if text != self._tray_tooltip:
            self._tray_tooltip = text
            self.trayTooltipChanged.emit()

    @Slot(str, result=bool)
    def openUrl(self, url: str) -> bool:  # noqa: N802
        if not is_safe_local_url(url):
            return False
        return bool(QProcess.startDetached("/usr/bin/xdg-open", [str(url)]))

    @Slot(str, result=bool)
    def copyText(self, text: str) -> bool:  # noqa: N802
        val = str(text or "")
        if not val:
            return False
        cb = QGuiApplication.clipboard()
        if cb is not None:
            cb.setText(val)
            return True
        return bool(QProcess.startDetached("/usr/bin/wl-copy", ["--", val]))

    @Slot(str, str, result=str)
    def exportText(self, filename: str, content: str) -> str:  # noqa: N802
        safe_name = _SAFE_FILENAME_RE.sub("_", Path(str(filename or "export.txt")).name)
        if not safe_name or safe_name.startswith("."):
            safe_name = "cachy-ports-export.txt"
        downloads = Path.home() / "Downloads"
        try:
            target_dir = downloads if downloads.is_dir() else _fallback_export_dir()
        except OSError:
            return ""
        stem = Path(safe_name).stem or "cachy-ports-export"
        suffix = Path(safe_name).suffix
        stamp = datetime.datetime.now(datetime.timezone.utc).strftime("%Y%m%d-%H%M%S")
        candidates = [target_dir / safe_name, target_dir / f"{stem}-{stamp}{suffix}"] + [
            target_dir / f"{stem}-{stamp}-{idx}{suffix}" for idx in range(1, 33)
        ]
        flags = os.O_WRONLY | os.O_CREAT | os.O_EXCL | getattr(os, "O_NOFOLLOW", 0)
        for target in candidates:
            try:
                fd = os.open(str(target), flags, 0o600)
            except FileExistsError:
                continue
            except OSError:
                return ""
            try:
                with os.fdopen(fd, "w", encoding="utf-8") as handle:
                    handle.write(str(content or ""))
                return str(target)
            except OSError:
                return ""
        return ""

    @Slot(str, str, int)
    def sendNotification(self, summary: str, body: str, urgency: int = 1) -> None:  # noqa: N802
        try:
            from PySide6.QtDBus import QDBusConnection, QDBusMessage
        except ImportError:
            return
        bus = QDBusConnection.sessionBus()
        if not bus.isConnected():
            return
        msg = QDBusMessage.createMethodCall(
            "org.freedesktop.Notifications",
            "/org/freedesktop/Notifications",
            "org.freedesktop.Notifications",
            "Notify",
        )
        msg.setArguments([
            APP_TITLE,
            0,
            "network-wired",
            str(summary or APP_TITLE)[:120],
            str(body or "")[:300],
            [],
            {"urgency": max(0, min(2, int(urgency)))},
            5000,
        ])
        bus.asyncCall(msg, 3000)

    @Slot(result=str)
    def rulesPath(self) -> str:  # noqa: N802
        return str(config_dir() / "rules.json")

    @Slot(result=str)
    def readRulesJson(self) -> str:  # noqa: N802
        text = _read_private_file(config_dir() / "rules.json", _MAX_RULES_BYTES)
        return text if text is not None else "{}"

    @Slot(str, result=str)
    def saveRulesJson(self, text: str) -> str:  # noqa: N802
        raw = str(text or "{}")
        if len(raw.encode("utf-8")) > _MAX_RULES_BYTES:
            return f"rules.json exceeds {_MAX_RULES_BYTES} byte limit"
        try:
            parsed = json.loads(raw)
            if not isinstance(parsed, dict):
                return "rules.json root must be a JSON object"
        except ValueError as err:
            return f"Invalid JSON: {err}"
        serialized = json.dumps(parsed, indent=2) + "\n"
        if len(serialized.encode("utf-8")) > _MAX_RULES_BYTES:
            return f"rules.json exceeds {_MAX_RULES_BYTES} byte limit"
        path = config_dir() / "rules.json"
        if path.is_symlink():
            return "Refusing to overwrite symlinked rules.json"
        try:
            path.parent.mkdir(parents=True, exist_ok=True)
            fd, tmp_name = tempfile.mkstemp(prefix="rules.", suffix=".tmp", dir=str(path.parent))
            try:
                with os.fdopen(fd, "w", encoding="utf-8") as handle:
                    handle.write(serialized)
                os.replace(tmp_name, path)
            finally:
                try:
                    os.unlink(tmp_name)
                except FileNotFoundError:
                    pass
            return ""
        except OSError as err:
            return str(err)


class SingleInstanceServer(QObject):
    """QLocalServer guard ensuring only one live GUI Port Doctor runs per user."""

    def __init__(self, name: str, bridge: HostBridge, parent: QObject | None = None) -> None:
        super().__init__(parent)
        self._name = name
        self._bridge = bridge
        self._server: QLocalServer | None = None
        self._lock_fd: int | None = None
        self._buffers: dict[int, bytearray] = {}
        self._handled: set[int] = set()
        self.destroyed.connect(self._release_lock)

    @staticmethod
    def socket_name() -> str:
        uid = os.getuid() if hasattr(os, "getuid") else 0
        return f"cachy-port-doctor-{uid}"

    def _lock_path(self) -> Path:
        runtime = os.environ.get("XDG_RUNTIME_DIR", "").strip()
        base = Path(runtime) if runtime and Path(runtime).is_dir() else config_dir()
        base.mkdir(parents=True, exist_ok=True, mode=0o700)
        safe = _SAFE_FILENAME_RE.sub("_", self._name) or "cachy-port-doctor"
        return base / f"{safe}.lock"

    def _acquire_lock(self) -> bool:
        if self._lock_fd is not None:
            return True
        path = self._lock_path()
        flags = (
            os.O_CREAT
            | os.O_RDWR
            | getattr(os, "O_NOFOLLOW", 0)
            | getattr(os, "O_CLOEXEC", 0)
        )
        try:
            fd = os.open(str(path), flags, 0o600)
        except OSError:
            return False
        try:
            fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except OSError:
            os.close(fd)
            return False
        self._lock_fd = fd
        return True

    def _release_lock(self) -> None:
        fd = self._lock_fd
        self._lock_fd = None
        if fd is not None:
            try:
                os.close(fd)
            except OSError:
                pass

    def close(self) -> None:
        if self._server is not None:
            self._server.close()
            self._server = None
        self._release_lock()

    @staticmethod
    def try_activate_existing(name: str, page: str, search: str) -> bool:
        sock = QLocalSocket()
        sock.connectToServer(name)
        if not sock.waitForConnected(250):
            return False
        payload = (
            json.dumps({"action": "activate", "page": page, "search": search}) + "\n"
        ).encode("utf-8")
        sock.write(payload)
        sock.flush()
        sock.waitForBytesWritten(300)
        sock.disconnectFromServer()
        return True

    def listen(self) -> bool:
        # Hold an exclusive per-user flock before touching the socket path so two
        # racing launches can never unlink a live instance's listening socket.
        if not self._acquire_lock():
            return False
        QLocalServer.removeServer(self._name)
        server = QLocalServer(self)
        server.setSocketOptions(QLocalServer.SocketOption.UserAccessOption)
        if not server.listen(self._name):
            self._release_lock()
            return False
        server.newConnection.connect(self._on_connection)
        self._server = server
        return True

    def _on_connection(self) -> None:
        if self._server is None:
            return
        while self._server.hasPendingConnections():
            conn = self._server.nextPendingConnection()
            if conn is None:
                continue
            key = id(conn)
            self._buffers[key] = bytearray()
            conn.readyRead.connect(lambda c=conn: self._on_ready_read(c))
            conn.disconnected.connect(lambda c=conn: self._on_disconnected(c))
            if conn.bytesAvailable() > 0:
                self._on_ready_read(conn)

    def _drain_into_buffer(self, conn: QLocalSocket) -> bool:
        key = id(conn)
        if key in self._handled:
            return False
        buf = self._buffers.get(key)
        if buf is None:
            return False
        remaining = (_MAX_IPC_BYTES + 1) - len(buf)
        if remaining > 0 and conn.bytesAvailable() > 0:
            chunk = bytes(conn.read(remaining))
            buf.extend(chunk)
        if len(buf) > _MAX_IPC_BYTES:
            self._handled.add(key)
            self._buffers.pop(key, None)
            conn.abort()
            return False
        return True

    def _on_ready_read(self, conn: QLocalSocket) -> None:
        if not self._drain_into_buffer(conn):
            return
        buf = self._buffers.get(id(conn))
        if buf is not None and b"\n" in buf:
            self._finalize_message(conn)

    def _on_disconnected(self, conn: QLocalSocket) -> None:
        key = id(conn)
        if key not in self._handled and self._drain_into_buffer(conn):
            self._finalize_message(conn)
        self._handled.discard(key)
        self._buffers.pop(key, None)
        conn.deleteLater()

    def _finalize_message(self, conn: QLocalSocket) -> None:
        key = id(conn)
        if key in self._handled:
            return
        self._handled.add(key)
        buf = self._buffers.pop(key, bytearray())
        raw = bytes(buf).decode("utf-8", "replace").strip()
        if not raw:
            conn.disconnectFromServer()
            return
        try:
            data = json.loads(raw)
        except ValueError:
            conn.disconnectFromServer()
            return
        if not isinstance(data, dict):
            conn.disconnectFromServer()
            return
        raw_page = str(data.get("page", "") or "").strip()
        page = raw_page if raw_page in _VALID_PAGES else ""
        search = str(data.get("search", "") or "").strip()[:_MAX_SEARCH_CHARS]
        self._bridge.activateRequested.emit(page, search)
        conn.disconnectFromServer()


class TrayController(QObject):
    """Wires HostBridge tray properties to a KSNI or QSystemTrayIcon tray."""

    def __init__(self, bridge: HostBridge, parent: QObject | None = None) -> None:
        super().__init__(parent)
        self._bridge = bridge
        self._item = None
        self._systray: QSystemTrayIcon | None = None
        self._menu: QMenu | None = None
        self._using_ksni = False

    def start(self) -> bool:
        if not self._bridge.trayAvailable:
            return False
        self._menu = QMenu()
        act_toggle = self._menu.addAction("Open / Hide Port Doctor")
        act_toggle.triggered.connect(self._bridge.toggleWindowRequested.emit)
        act_rescan = self._menu.addAction("Rescan network")
        act_rescan.triggered.connect(self._bridge.rescanRequested.emit)
        self._menu.addSeparator()
        act_quit = self._menu.addAction("Quit")
        act_quit.triggered.connect(QApplication.quit)

        if os.environ.get("CACHY_PORTS_NO_KSNI") != "1":
            try:
                self._start_ksni()
            except Exception:  # pragma: no cover
                self._item = None
        if self._item is None:
            self._start_systray()
        if self._item is None and self._systray is None:
            return False
        self._bridge.trayActiveChanged.connect(self._sync)
        self._bridge.trayTooltipChanged.connect(self._sync)
        self._sync()
        return True

    def _start_ksni(self) -> None:
        from KStatusNotifierItem import KStatusNotifierItem

        if not _sni_watcher_available():
            raise RuntimeError("no StatusNotifierWatcher")

        item = KStatusNotifierItem(
            "cachy-port-doctor", parent=self, iconName="network-wired",
            title=APP_TITLE,
        )
        item.setIconByPixmap(tray_icon())
        item.setToolTipIconByName("network-wired")
        item.setStatus(KStatusNotifierItem.ItemStatus.Active)
        item.setCategory(KStatusNotifierItem.ItemCategory.SystemServices)
        item.setContextMenu(self._menu)
        item.activateRequested.connect(self._on_ksni_activate)
        item.secondaryActivateRequested.connect(
            lambda _pos: self._bridge.rescanRequested.emit())
        item.quitRequested.connect(QApplication.quit)
        self._item = item
        self._using_ksni = True

    def _on_ksni_activate(self, _active: bool, _pos) -> None:
        self._bridge.toggleWindowRequested.emit()

    def _start_systray(self) -> None:
        if not QSystemTrayIcon.isSystemTrayAvailable():
            return
        tray = QSystemTrayIcon(tray_icon(self._bridge.trayActive), self)
        tray.setToolTip(APP_TITLE)
        tray.setContextMenu(self._menu)
        tray.activated.connect(self._on_systray_activated)
        tray.show()
        self._systray = tray

    def _on_systray_activated(self, reason) -> None:
        if reason == QSystemTrayIcon.ActivationReason.MiddleClick:
            self._bridge.rescanRequested.emit()
        elif reason in (QSystemTrayIcon.ActivationReason.Trigger,
                        QSystemTrayIcon.ActivationReason.DoubleClick):
            self._bridge.toggleWindowRequested.emit()

    def _sync(self, *_args) -> None:
        tooltip = self._bridge.trayTooltip
        active = self._bridge.trayActive
        if self._item is not None:
            from KStatusNotifierItem import KStatusNotifierItem
            title = APP_TITLE
            subtitle = tooltip
            prefix = APP_TITLE + " · "
            if subtitle.startswith(prefix):
                subtitle = subtitle[len(prefix):]
            elif subtitle == APP_TITLE:
                subtitle = "Idle"
            self._item.setTitle(title)
            self._item.setToolTipTitle(title)
            self._item.setToolTipSubTitle(subtitle)
            self._item.setIconByPixmap(tray_icon(active))
            self._item.setStatus(KStatusNotifierItem.ItemStatus.Active)
        if self._systray is not None:
            self._systray.setIcon(tray_icon(active))
            self._systray.setToolTip(tooltip)


def _sni_watcher_available() -> bool:
    try:
        from PySide6.QtDBus import QDBusConnection
    except ImportError:
        return True
    bus = QDBusConnection.sessionBus()
    if not bus.isConnected():
        return False
    iface = bus.interface()
    if iface is None:
        return False
    reply = iface.isServiceRegistered("org.kde.StatusNotifierWatcher")
    return bool(reply.isValid() and reply.value())


def _create_tray_available(app: QApplication) -> bool:
    if os.environ.get("CACHY_PORTS_NO_TRAY") == "1":
        return False
    if app.platformName() in ("offscreen", "minimal"):
        return False
    return True


def build_engine(bridge: HostBridge, config: HostConfig):
    """Create the QML engine with import paths and context objects."""
    from PySide6.QtQml import QQmlApplicationEngine

    from .bridge import register_qml_types

    register_qml_types()
    engine = QQmlApplicationEngine()
    engine.addImportPath(str(_qml_dir()))
    engine.addImportPath(str(_compat_qml_dir()))
    repo_bridge = _package_dir().parent.parent / "target" / "qml"
    if repo_bridge.is_dir():
        engine.addImportPath(str(repo_bridge))
    engine.rootContext().setContextProperty("appHost", bridge)
    engine.rootContext().setContextProperty("hostConfig", config)
    engine.load(_qml_dir() / "CachyPortDoctor.qml")
    return engine


def _parse_cli_args(args: list[str]) -> tuple[bool, str, str, list[str]]:
    hidden = False
    page = ""
    search = ""
    qt_args = []
    i = 0
    while i < len(args):
        a = args[i]
        if a == "--hidden":
            hidden = True
        elif a == "--page" and i + 1 < len(args):
            page = args[i + 1]
            i += 1
        elif a.startswith("--page="):
            page = a[len("--page="):]
        elif a == "--search" and i + 1 < len(args):
            search = args[i + 1]
            i += 1
        elif a.startswith("--search="):
            search = a[len("--search="):]
        else:
            qt_args.append(a)
        i += 1
    return hidden, page, search, qt_args


def main(argv: list[str] | None = None) -> int:
    args = list(sys.argv if argv is None else argv)
    if "--version" in args:
        print(f"cachy-port-doctor {APP_VERSION} (CachyOS KDE Suite)")
        return 0

    hidden, initial_page, initial_search, qt_args = _parse_cli_args(args)

    QApplication.setApplicationName(APP_NAME)
    QApplication.setApplicationDisplayName(APP_TITLE)
    QApplication.setOrganizationName("cachy-ports")
    QApplication.setDesktopFileName("cachy-port-doctor")

    app = QApplication(qt_args)
    use_single_instance = (
        app.platformName() not in ("offscreen", "minimal")
        and os.environ.get("CACHY_PORTS_ALLOW_MULTI") != "1"
    )
    sock_name = SingleInstanceServer.socket_name()
    if use_single_instance and SingleInstanceServer.try_activate_existing(
        sock_name, initial_page, initial_search
    ):
        return 0

    tray_ok = _create_tray_available(app)
    app.setQuitOnLastWindowClosed(not tray_ok)

    bridge = HostBridge(scanner_path(), tray_ok)
    config = HostConfig(config_dir())

    instance_server = None
    if use_single_instance:
        instance_server = SingleInstanceServer(sock_name, bridge, app)
        if not instance_server.listen():
            # Another instance won the startup lock race; hand off activation to it.
            for _ in range(10):
                if SingleInstanceServer.try_activate_existing(
                    sock_name, initial_page, initial_search
                ):
                    return 0
                time.sleep(0.05)
            return 0

    engine = build_engine(bridge, config)
    if not engine.rootObjects():
        print("cachy-port-doctor: failed to load QML", file=sys.stderr)
        return 2

    window = engine.rootObjects()[0]
    if initial_page or initial_search:
        bridge.activateRequested.emit(initial_page, initial_search)

    tray = TrayController(bridge, app)
    tray_started = tray.start()
    if tray_started != bridge.trayAvailable:
        bridge.trayAvailable = tray_started
        app.setQuitOnLastWindowClosed(not tray_started)
    if hidden:
        window.setProperty("visible", False)
    app._cachy_engine = engine  # type: ignore[attr-defined]
    app._cachy_tray = tray  # type: ignore[attr-defined]
    app._cachy_bridge = bridge  # type: ignore[attr-defined]
    app._cachy_config = config  # type: ignore[attr-defined]
    app._cachy_instance = instance_server  # type: ignore[attr-defined]
    return app.exec()


if __name__ == "__main__":
    raise SystemExit(main())
