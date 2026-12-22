#!/usr/bin/env python3
"""Offscreen golden renderer for the CachyOS Ports popup (CachyPanel+CachyPopup).

Renders eleven deterministic Ports popup states to docs/evidence/screens/ with
PySide6's offscreen platform and QQmlApplicationEngine. No Plasma host,
helper process, network access or extra pip packages are needed.

Usage (from the repo root):
    QT_QPA_PLATFORM=offscreen PYTHONDONTWRITEBYTECODE=1 \
        python3 -B tests/ports/render/render_ports.py

The script also prepends src/qml to QML_IMPORT_PATH itself and defaults
QT_QPA_PLATFORM to offscreen. It exits non-zero on failed state checks,
unexpected dimensions, QML warnings or Qt warnings.
"""
import json
import os
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
HERE = Path(__file__).resolve().parent
QML_FILE = HERE / "render_ports.qml"
OUT_DIR = ROOT / "docs" / "evidence" / "screens"

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
_qml_imports = [str(ROOT / "src" / "qml"), str(ROOT / "target" / "qml")]
_parts = [p for p in os.environ.get("QML_IMPORT_PATH", "").split(os.pathsep) if p]
for _p in reversed(_qml_imports):
    if _p not in _parts:
        _parts.insert(0, _p)
os.environ["QML_IMPORT_PATH"] = os.pathsep.join(_parts)

from PySide6.QtCore import QEventLoop, QTimer, QUrl, QtMsgType, qInstallMessageHandler
from PySide6.QtGui import QGuiApplication, QImage
from PySide6.QtQml import QQmlApplicationEngine
from PySide6.QtQuick import QQuickWindow  # noqa: F401 - registers grabWindow wrapper

CONTAINER_ID = "a" * 64

# Canonical five-listener fixture, kept in sync with tests/ports/qml/tst_popup.qml.
FIXTURE_PAYLOAD = {
    "scannedAt": 1700000000,
    "warnings": [],
    "listeners": [
        {
            "key": "tcp:22:pid:None", "proto": "tcp", "port": 22,
            "addresses": ["127.0.0.1"], "interfaces": [], "scope": "local",
            "url": "http://localhost:22", "actions": ["open", "copy"],
            "owner": {"kind": "unknown", "guess": "SSH", "guessFrom": "port"},
        },
        {
            "key": "tcp:3000:pid:101", "proto": "tcp", "port": 3000,
            "addresses": ["127.0.0.1"], "interfaces": [], "scope": "local",
            "url": "http://localhost:3000",
            "actions": ["open", "copy", "terminate", "kill"],
            "owner": {
                "kind": "process", "name": "node", "pid": 101, "owned": True,
                "verified": True, "start": 1699900000, "startedAt": 1699900000,
                "command": "node server.js", "cwd": "/home/test/proj",
            },
        },
        {
            "key": "tcp:5432:container:" + CONTAINER_ID, "proto": "tcp", "port": 5432,
            "addresses": ["0.0.0.0"], "interfaces": [], "scope": "network",
            "url": "http://localhost:5432", "actions": ["open", "copy", "stop"],
            "owner": {
                "kind": "container", "name": "db", "id": CONTAINER_ID,
                "image": "postgres:16", "project": "app", "service": "db",
                "containerPort": 5432, "startedAt": 1699800000,
            },
        },
        {
            "key": "tcp:8080:pid:102", "proto": "tcp", "port": 8080,
            "addresses": ["0.0.0.0", "::"], "interfaces": [], "scope": "network",
            "url": "http://localhost:8080",
            "actions": ["open", "copy", "terminate", "kill"],
            "owner": {
                "kind": "process", "name": "python3", "pid": 102, "owned": True,
                "verified": True, "start": 1699900001, "startedAt": 1699900001,
                "command": "python3 -m http.server 8080", "cwd": "/",
            },
        },
        {
            "key": "tcp:41641:pid:None", "proto": "tcp", "port": 41641,
            "addresses": ["100.64.0.5"], "interfaces": ["tailscale0"], "scope": "overlay",
            "url": "http://localhost:41641", "actions": ["open", "copy"],
            "owner": {"kind": "unknown", "guess": "Tailscale", "guessFrom": "interface"},
        },
    ],
}

ERROR_TEXT = "Scan exploded <b>here</b>"
SHORTCUTS = "↵ open   c copy   x stop   K kill   i info   / filter   r refresh"


def fixture_payload(extra_rows=0):
    payload = json.loads(json.dumps(FIXTURE_PAYLOAD))
    for i in range(extra_rows):
        payload["listeners"].append({
            "key": "tcp:%d:pid:None" % (20000 + i),
            "proto": "tcp", "port": 20000 + i,
            "addresses": ["127.0.0.1"], "interfaces": [], "scope": "local",
            "url": "http://localhost:%d" % (20000 + i),
            "actions": ["open", "copy"],
            "owner": {"kind": "unknown", "guess": "Extra%d" % i, "guessFrom": "port"},
        })
    return payload


def check(condition, message):
    if not condition:
        raise AssertionError(message)


def expect_texts(report, include=(), exclude=()):
    have = set(report["texts"])
    for text in include:
        check(text in have, "missing visible text %r" % (text,))
    for text in exclude:
        check(text not in have, "unexpected visible text %r" % (text,))


def check_common(report, expected_width=520, forced_height=None):
    check(abs(report["popupImplicitWidth"] - 520) < 0.01,
          "popup implicitWidth %r != 520" % report["popupImplicitWidth"])
    check(0 < report["popupImplicitHeight"] <= 680,
          "popup implicitHeight %r outside (0, 680]" % report["popupImplicitHeight"])
    check(abs(report["windowWidth"] - expected_width) <= 1,
          "window width %r != expected %r" % (report["windowWidth"], expected_width))
    if forced_height is None:
        check(abs(report["windowHeight"] - report["popupImplicitHeight"]) <= 1,
              "window height %r != popup implicitHeight %r"
              % (report["windowHeight"], report["popupImplicitHeight"]))
    else:
        check(abs(report["windowHeight"] - forced_height) <= 1,
              "window height %r != forced height %r"
              % (report["windowHeight"], forced_height))


# ----------------------------------------------------------------- setups

def setup_fixed(win):
    win.resetState()
    win.loadPayload(json.dumps(fixture_payload()))


def setup_cursor(win):
    win.resetState()
    win.loadPayload(json.dumps(fixture_payload()))
    win.moveCursor(1)


def setup_confirm(win):
    win.resetState()
    win.loadPayload(json.dumps(fixture_payload()))
    check(bool(win.openConfirm(5432, "stop")), "openConfirm(5432, stop) did not open the dialog")


def setup_empty(win):
    win.resetState()
    win.loadPayload(json.dumps({"scannedAt": 1, "warnings": [], "listeners": []}))


def setup_scanning(win):
    win.resetState()


def setup_error(win):
    win.resetState()
    win.loadPayload(json.dumps({"error": ERROR_TEXT}))


def setup_hidden(win):
    win.resetState()
    win.loadPayload(json.dumps(fixture_payload()))
    win.hideAll()


def setup_filter(win):
    win.resetState()
    win.loadPayload(json.dumps(fixture_payload()))
    win.setQuery("node")


def setup_overflow(win):
    win.resetState()
    win.loadPayload(json.dumps(fixture_payload(30)))


def realistic_overflow_payload():
    listeners = [
        {
            "key": "tcp:5432:pid:4101", "proto": "tcp", "port": 5432,
            "addresses": ["127.0.0.1"], "interfaces": [], "scope": "local",
            "service": "PostgreSQL",
            "url": "http://localhost:5432",
            "actions": ["open", "copy", "terminate", "kill"],
            "owner": {
                "kind": "process", "name": "postgres", "pid": 4101, "owned": True,
                "verified": True, "start": 1699900000, "startedAt": 1699900000,
                "unit": "postgresql.service", "unitScope": "user",
                "command": "/usr/bin/postgres -D /var/lib/postgresql/data",
                "cwd": "/var/lib/postgresql/data",
            },
        },
        {
            "key": "tcp:5173:pid:4102", "proto": "tcp", "port": 5173,
            "addresses": ["127.0.0.1"], "interfaces": [], "scope": "local",
            "url": "http://localhost:5173",
            "actions": ["open", "copy", "terminate", "kill"],
            "owner": {
                "kind": "process", "name": "node", "app": "vite", "pid": 4102, "owned": True,
                "verified": True, "start": 1699900001, "startedAt": 1699900001,
                "unit": "dev-frontend@main.service", "unitScope": "user",
                "command": "/usr/bin/node /home/test/web/node_modules/.bin/vite --port 5173",
                "cwd": "/home/test/web",
            },
        },
        {
            "key": "tcp:8080:pid:4103", "proto": "tcp", "port": 8080,
            "addresses": ["0.0.0.0"], "interfaces": [], "scope": "network",
            "service": "HTTP Alt",
            "url": "http://localhost:8080",
            "actions": ["open", "copy", "terminate", "kill"],
            "owner": {
                "kind": "process", "name": "caddy", "pid": 4103, "owned": True,
                "verified": True, "start": 1699900002, "startedAt": 1699900002,
                "unit": "caddy-local.service", "unitScope": "user",
                "command": "/usr/bin/caddy run --config /etc/caddy/Caddyfile",
                "cwd": "/home/test",
            },
        },
        {
            "key": "tcp:8888:pid:4104", "proto": "tcp", "port": 8888,
            "addresses": ["127.0.0.1"], "interfaces": [], "scope": "local",
            "service": "HTTP Alt",
            "url": "http://localhost:8888",
            "actions": ["open", "copy", "terminate", "kill"],
            "owner": {
                "kind": "process", "name": "python", "app": "worker_api.py", "pid": 4104,
                "owned": True, "verified": True, "start": 1699900003, "startedAt": 1699900003,
                "command": "python worker_api.py --port 8888", "cwd": "/home/test/api",
            },
        },
        {
            "key": "tcp:9090:pid:4105", "proto": "tcp", "port": 9090,
            "addresses": ["127.0.0.1"], "interfaces": [], "scope": "local",
            "url": "http://localhost:9090",
            "actions": ["open", "copy", "terminate", "kill"],
            "owner": {
                "kind": "process", "name": "metrics-collector-daemon", "pid": 4105, "owned": True,
                "verified": True, "start": 1699900004, "startedAt": 1699900004,
                "unit": "metrics-collector.service", "unitScope": "user",
                "command": "/usr/local/bin/metrics-collector-daemon --listen 127.0.0.1:9090",
                "cwd": "/home/test",
            },
        },
        {
            "key": "tcp:10889:pid:4106", "proto": "tcp", "port": 10889,
            "addresses": ["127.0.0.1"], "interfaces": [], "scope": "local",
            "url": "http://localhost:10889",
            "actions": ["open", "copy", "terminate", "kill"],
            "owner": {
                "kind": "process", "name": "python3", "app": "local-dev-proxy.py", "pid": 4106,
                "owned": True, "verified": True, "start": 1699900005, "startedAt": 1699900005,
                "unit": "local-dev-proxy.service", "unitScope": "user",
                "command": "python3 local-dev-proxy.py", "cwd": "/home/test",
            },
        },
    ]
    for i in range(11):
        port = 32900 + i * 17
        listeners.append({
            "key": "tcp:%d:pid:%d" % (port, 4200 + i), "proto": "tcp", "port": port,
            "addresses": ["127.0.0.1"], "interfaces": [], "scope": "local",
            "url": "http://localhost:%d" % port,
            "actions": ["open", "copy", "terminate", "kill"],
            "owner": {
                "kind": "process", "name": "dev-worker", "app": "dev-worker", "pid": 4200 + i,
                "owned": True, "verified": True, "start": 1699900010 + i,
                "startedAt": 1699900010 + i, "command": "dev-worker serve", "cwd": "/home/test",
            },
        })
    return {"scannedAt": 1700000000, "warnings": [], "listeners": listeners}


def setup_overflow_cursor(win):
    win.resetState()
    win.loadPayload(json.dumps(realistic_overflow_payload()))
    win.moveCursor(1)


def setup_compact_widget(win):
    win.resetState()
    win.loadPayload(json.dumps(fixture_payload(30)))
    win.setViewport(360, 320)
    win.moveCursor(1)


# ---------------------------------------------------------------- checks

def check_fixed(r):
    check(r["orderedCount"] == 5 and r["rowsRendered"] == 5,
          "expected 5 ordered/rendered rows, got %r/%r" % (r["orderedCount"], r["rowsRendered"]))
    check(r["cursorActive"] is False and r["cursorRowHasCursor"] is False,
          "fixed state must not show a cursor")
    check(r["confirmOpened"] is False and r["confirmVisible"] is False,
          "confirm dialog must be closed")
    check(r["flickVisible"] is True, "flick should be visible")
    expect_texts(
        r,
        include=["Ports", "5", "2 ON THE NETWORK · 1 VPN ONLY",
                 "YOUR PROCESSES", "CONTAINERS", "SYSTEM",
                 ":3000", "node", "~/proj  ·  PID 101",
                 ":8080", "python3", ":5432", "db", "app/db", "LAN",
                 ":22", "SSH?", ":41641", "Tailscale?", "VPN", SHORTCUTS],
        exclude=["Scanning…", "Nothing is listening.",
                 "Everything listening is hidden by your settings."],
    )


def check_cursor(r):
    check(r["orderedCount"] == 5 and r["rowsRendered"] == 5,
          "expected 5 ordered/rendered rows, got %r/%r" % (r["orderedCount"], r["rowsRendered"]))
    check(r["cursorActive"] is True, "cursor should be active")
    check(r["cursorIndex"] == 0 and r["cursorPort"] == 3000,
          "expected cursor on first row :3000, got index %r port %r"
          % (r["cursorIndex"], r["cursorPort"]))
    check(r["cursorRowHasCursor"] is True, "first rendered row should hold the cursor")
    check(r["cursorRowButtonCount"] == 5,
          "expected 5 listener action buttons, got %r" % r["cursorRowButtonCount"])
    g = r["glyphs"]
    check(r["cursorRowButtonIcons"] == [g["open"], g["copy"], g["terminate"], g["kill"], g["info"]],
          "unexpected action glyphs: %r" % (r["cursorRowButtonIcons"],))
    check(r["cursorRowButtonTooltips"] == [
        "Open http://localhost:3000", "Copy http://localhost:3000",
        "Terminate (SIGTERM)", "Force kill (SIGKILL)", "Toggle details (i)",
    ], "unexpected action tooltips: %r" % (r["cursorRowButtonTooltips"],))
    expect_texts(r, include=[":3000", "node", ":8080", ":5432", ":22", ":41641", SHORTCUTS])


def check_confirm(r):
    check(r["confirmOpened"] is True and r["confirmVisible"] is True,
          "confirm dialog should be open and visible")
    check(r["confirmSelectedIndex"] == 0,
          "confirm selectedIndex %r != 0 (Cancel)" % r["confirmSelectedIndex"])
    check(r["confirmMessage"] == "Stop container db? It stops serving :5432.",
          "unexpected confirm message %r" % r["confirmMessage"])
    check(r["confirmConfirmText"] == "Stop" and r["confirmCancelText"] == "Cancel",
          "unexpected confirm labels %r/%r" % (r["confirmCancelText"], r["confirmConfirmText"]))
    check(r["orderedCount"] == 5, "expected 5 fixtures behind the dialog")
    expect_texts(r, include=["Stop container db? It stops serving :5432.", "Cancel", "Stop"])


def check_empty(r):
    check(r["scanned"] is True, "empty fixture should be scanned")
    check(r["orderedCount"] == 0 and r["rowsRendered"] == 0,
          "expected 0 rows, got %r/%r" % (r["orderedCount"], r["rowsRendered"]))
    check(r["flickVisible"] is False, "flick must be hidden when empty")
    expect_texts(r, include=["Nothing is listening.", "NOTHING LISTENING", "0"],
                 exclude=["Scanning…", "Everything listening is hidden by your settings.", SHORTCUTS])


def check_scanning(r):
    check(r["scanned"] is False, "initial state must not be scanned")
    check(r["orderedCount"] == 0 and r["rowsRendered"] == 0,
          "expected 0 rows before scan")
    check(r["flickVisible"] is False, "flick must be hidden before scan")
    expect_texts(r, include=["Scanning…", "SCANNING"],
                 exclude=["Nothing is listening.", SHORTCUTS])


def check_error(r):
    check(r["scanned"] is True, "error payload still counts as scanned")
    check(r["scanError"] == ERROR_TEXT, "scanError %r != %r" % (r["scanError"], ERROR_TEXT))
    check(r["orderedCount"] == 0 and r["rowsRendered"] == 0, "error card should show no rows")
    check(r["errorText"] == ERROR_TEXT and r["errorVisible"] is True,
          "error text item missing or hidden: %r visible=%r" % (r["errorText"], r["errorVisible"]))
    check(r["errorPlainText"] is True,
          "error text must use Text.PlainText (textFormat=%r)" % (r["errorTextFormat"],))
    expect_texts(r, include=[ERROR_TEXT],
                 exclude=["Scan exploded here", "Nothing is listening.", "Scanning…", SHORTCUTS])


def check_hidden(r):
    check(r["scanned"] is True and r["listenerCount"] == 5 and r["shownCount"] == 0,
          "expected 5 listeners all hidden, got listeners=%r shown=%r"
          % (r["listenerCount"], r["shownCount"]))
    check(r["orderedCount"] == 0 and r["rowsRendered"] == 0, "hidden state should show no rows")
    check(r["flickVisible"] is False, "flick must be hidden when everything is hidden")
    expect_texts(r,
                 include=["Everything listening is hidden by your settings.",
                          "ALL HIDDEN BY SETTINGS", "0"],
                 exclude=["Nothing is listening.", "Scanning…", SHORTCUTS])


def check_filter(r):
    check(r["query"] == "node" and r["searchFieldText"] == "node",
          "filter field should contain 'node', got query=%r field=%r"
          % (r["query"], r["searchFieldText"]))
    check(r["orderedCount"] == 1 and r["rowsRendered"] == 1,
          "filter should leave 1 row, got %r/%r" % (r["orderedCount"], r["rowsRendered"]))
    # Hero count stays shown.length (5); the YOUR PROCESSES section count is 1.
    expect_texts(r, include=["5", "YOUR PROCESSES", "node", ":3000", SHORTCUTS],
                 exclude=["CONTAINERS", "SYSTEM", ":5432", ":8080", ":22", ":41641"])
    check(r["texts"].count("1") >= 1, "section header count '1' missing")


def check_overflow(r):
    check(r["orderedCount"] == 35 and 4 <= r["rowsRendered"] < 35,
          "expected 35 ordered / virtualized rendered rows, got %r/%r" % (r["orderedCount"], r["rowsRendered"]))
    check(abs(r["flickHeight"] - 430) < 0.01,
          "flick height %r != 430 cap" % r["flickHeight"])
    check(r["flickVisible"] is True and r["flickInteractive"] is True,
          "flick should be visible and interactive in overflow state")
    # 35 rows push past the 430 px flick cap; the card stays under its 680 px cap
    # (with the canonical chrome its natural height at the 430 px flick is 584 px).
    check(r["cardHeight"] <= 680 and r["popupImplicitHeight"] <= 680,
          "card/popup height %r/%r exceeds 680 cap"
          % (r["cardHeight"], r["popupImplicitHeight"]))
    check(abs(r["cardHeight"] - r["popupImplicitHeight"]) < 0.01,
          "popup implicitHeight %r != cardHeight %r"
          % (r["popupImplicitHeight"], r["cardHeight"]))
    expect_texts(r, include=["35", "2 ON THE NETWORK · 1 VPN ONLY", SHORTCUTS])


def check_overflow_cursor(r):
    check(r["orderedCount"] == 17, "expected 17 ordered rows, got %r" % r["orderedCount"])
    check(r["flickHasScrollbar"] is True and r["flickScrollbarInset"] >= 10,
          "expected visible scrollbar with reserved inset, got %r/%r"
          % (r["flickHasScrollbar"], r["flickScrollbarInset"]))
    check(r["cursorActive"] is True and r["cursorPort"] == 5432,
          "expected cursor on :5432, got active=%r port=%r" % (r["cursorActive"], r["cursorPort"]))
    check(r["cursorRowButtonCount"] == 5,
          "expected 5 action buttons on :5432, got %r" % r["cursorRowButtonCount"])
    expect_texts(r, include=["17", "1 ON THE NETWORK", "YOUR PROCESSES", ":5432", "postgres", SHORTCUTS])


def check_compact_widget(r):
    check(r["orderedCount"] == 35, "expected 35 rows, got %r" % r["orderedCount"])
    check(r["windowWidth"] == 360 and r["windowHeight"] == 320,
          "expected 360x320 compact widget, got %rx%r" % (r["windowWidth"], r["windowHeight"]))
    check(44 <= r["flickHeight"] < 220,
          "expected list shrunk to fit compact widget, got %r" % r["flickHeight"])
    check(r["flickHasScrollbar"] is True and r["flickScrollbarInset"] >= 10,
          "expected scrollbar inset in compact widget")
    expect_texts(r, include=["35", "Ports", SHORTCUTS])


STATES = [
    {"name": "fixed", "file": "ports-popup-fixed.png", "setup": setup_fixed,
     "check": check_fixed, "desc": "canonical 5-listener fixture, no cursor"},
    {"name": "cursor", "file": "ports-popup-cursor.png", "setup": setup_cursor,
     "check": check_cursor, "desc": "same fixture, keyboard cursor on first row (:3000 node) with listener actions visible"},
    {"name": "confirm", "file": "ports-popup-confirm.png", "setup": setup_confirm,
     "check": check_confirm, "desc": "confirm dialog open for stopping container db, selectedIndex 0 (Cancel)"},
    {"name": "empty", "file": "ports-popup-empty.png", "setup": setup_empty,
     "check": check_empty, "desc": "scanned, zero listeners"},
    {"name": "scanning", "file": "ports-popup-scanning.png", "setup": setup_scanning,
     "check": check_scanning, "desc": "not yet scanned"},
    {"name": "error", "file": "ports-popup-error.png", "setup": setup_error,
     "check": check_error, "desc": "scanError 'Scan exploded <b>here</b>' rendered literally as PlainText"},
    {"name": "hidden", "file": "ports-popup-hidden.png", "setup": setup_hidden,
     "check": check_hidden, "desc": "all 5 listeners hidden by hiddenNames setting"},
    {"name": "filter", "file": "ports-popup-filter.png", "setup": setup_filter,
     "check": check_filter, "desc": "query 'node' with header counts/rows filtered"},
    {"name": "overflow", "file": "ports-popup-overflow.png", "setup": setup_overflow,
     "check": check_overflow, "desc": "35 listeners, flick capped at 430 and card capped at 680"},
    {"name": "overflow-cursor", "file": "ports-popup-overflow-cursor.png", "setup": setup_overflow_cursor,
     "check": check_overflow_cursor, "desc": "17 realistic systemd/service processes with active 5-button row and reserved scrollbar"},
    {"name": "compact-widget", "file": "ports-popup-compact-widget.png", "setup": setup_compact_widget,
     "check": check_compact_widget, "width": 360, "height": 320,
     "desc": "resized 360x320 desktop widget with shrunk list, wrapped footer, and zero overflow"},
]


# ---------------------------------------------------------------- runtime

qt_warnings = []


def qt_message_handler(mode, context, message):
    if mode in (QtMsgType.QtWarningMsg, QtMsgType.QtCriticalMsg, QtMsgType.QtFatalMsg):
        qt_warnings.append(message)
        print("QT WARNING: %s" % message, file=sys.stderr, flush=True)


def pump(ms):
    loop = QEventLoop()
    timer = QTimer()
    timer.setSingleShot(True)
    timer.timeout.connect(loop.quit)
    timer.start(ms)
    loop.exec()


def settle(win):
    """Wait for layout to stop changing, then outlast the 240 ms icon color animation."""
    last = None
    stable = 0
    deadline = time.monotonic() + 5.0
    while time.monotonic() < deadline:
        pump(50)
        rep = json.loads(win.reportJson())
        key = (round(rep["popupImplicitHeight"], 2), rep["flickHeight"],
               rep["rowsRendered"], rep["orderedCount"])
        if key == last:
            stable += 1
        else:
            stable = 0
            last = key
        if stable >= 2:
            break
    pump(350)
    pump(50)


def main():
    qInstallMessageHandler(qt_message_handler)
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    app = QGuiApplication(sys.argv)
    engine = QQmlApplicationEngine()
    qml_warnings = []
    engine.warnings.connect(
        lambda ws: [qml_warnings.append(w.toString()) for w in ws])
    engine.load(QUrl.fromLocalFile(str(QML_FILE)))
    roots = engine.rootObjects()
    if not roots:
        print("ERROR: failed to load %s" % QML_FILE, file=sys.stderr)
        return 1
    win = roots[0]

    failures = []
    results = []
    for state in STATES:
        name = state["name"]
        expected_width = state.get("width", 520)
        forced_height = state.get("height")
        try:
            state["setup"](win)
            settle(win)
            report = json.loads(win.reportJson())
            check_common(report, expected_width=expected_width, forced_height=forced_height)
            state["check"](report)

            img = win.grabWindow()
            check(not img.isNull(), "grabWindow() returned a null image")
            check(img.width() == expected_width, "grabbed width %r != %r" % (img.width(), expected_width))
            expected_height = forced_height if forced_height is not None else round(report["popupImplicitHeight"])
            check(0 < img.height() <= 680,
                  "grabbed height %r outside (0, 680]" % img.height())
            check(img.height() == expected_height,
                  "grabbed height %r != expected height %r"
                  % (img.height(), expected_height))

            out = OUT_DIR / state["file"]
            check(bool(img.save(str(out), "PNG")), "could not save %s" % out)
            saved = QImage(str(out))
            check(not saved.isNull(), "saved PNG is unreadable: %s" % out)
            check(saved.width() == expected_width and 0 < saved.height() <= 680,
                  "saved PNG has unexpected size %dx%d" % (saved.width(), saved.height()))

            results.append((name, state["file"], saved.width(), saved.height()))
            print("OK   %-8s %-32s %dx%d" % (
                name, str(out.relative_to(ROOT)), saved.width(), saved.height()), flush=True)
        except Exception as exc:  # noqa: BLE001 - report every state, then fail
            failures.append("%s: %s" % (name, exc))
            print("FAIL %-8s %s" % (name, exc), file=sys.stderr, flush=True)

    if qml_warnings:
        print("QML WARNINGS:", file=sys.stderr)
        for warning in qml_warnings:
            print("  %s" % warning, file=sys.stderr)
    if qt_warnings:
        print("QT WARNINGS (%d):" % len(qt_warnings), file=sys.stderr)
        for warning in qt_warnings:
            print("  %s" % warning, file=sys.stderr)
    if failures:
        print("FAILED: %d state(s)" % len(failures), file=sys.stderr)
        return 1
    if qml_warnings or qt_warnings:
        print("FAILED: warnings were emitted during rendering", file=sys.stderr)
        return 1

    print("RENDERED %d/%d screenshots -> %s (no QML/Qt warnings)" % (
        len(results), len(STATES), OUT_DIR.relative_to(ROOT)), flush=True)
    del engine
    del app
    return 0


if __name__ == "__main__":
    sys.exit(main())
