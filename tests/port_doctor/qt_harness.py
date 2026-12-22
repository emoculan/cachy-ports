"""Shared offscreen Qt application and event-loop helpers for host tests."""
import os

# Host tests must never require a display server.
os.environ["QT_QPA_PLATFORM"] = "offscreen"

from PySide6.QtCore import QEventLoop, QTimer  # noqa: E402
from PySide6.QtWidgets import QApplication  # noqa: E402

_APP = None


def ensure_app():
    """Return the single process-wide QApplication, creating it offscreen."""
    global _APP
    app = QApplication.instance()
    if app is None:
        app = QApplication(["cachy-port-doctor-tests"])
        app.setQuitOnLastWindowClosed(False)
    _APP = app
    return app


def process_events() -> None:
    app = QApplication.instance()
    if app is not None:
        app.processEvents()


def wait_until(predicate, timeout_ms: int = 3000, interval_ms: int = 5) -> bool:
    """Run the Qt event loop until predicate() is truthy or timeout expires."""
    if predicate():
        return True
    ensure_app()
    loop = QEventLoop()
    poll = QTimer()
    poll.setInterval(interval_ms)
    poll.timeout.connect(lambda: loop.quit() if predicate() else None)
    timeout = QTimer()
    timeout.setSingleShot(True)
    timeout.timeout.connect(loop.quit)
    poll.start()
    timeout.start(timeout_ms)
    try:
        loop.exec()
    finally:
        poll.stop()
        timeout.stop()
    return bool(predicate())
