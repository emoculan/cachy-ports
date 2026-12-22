#!/usr/bin/python3
"""Offscreen smoke harness for the Port Doctor host (run by test_host.py)."""
import json
import os
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "src"))

from PySide6.QtCore import QTimer  # noqa: E402
from PySide6.QtWidgets import QApplication  # noqa: E402

from cachy_port_doctor.app import HostBridge, build_engine, scanner_path  # noqa: E402
from cachy_port_doctor.config import HostConfig, config_dir  # noqa: E402


def main():
    app = QApplication(["host-smoke"])
    bridge = HostBridge(scanner_path(), False)
    config = HostConfig(config_dir())
    engine = build_engine(bridge, config)
    roots = engine.rootObjects()
    out = {"loaded": bool(roots)}
    warnings = []
    engine.warnings.connect(lambda ws: warnings.extend(w.toString() for w in ws))
    if roots:
        window = roots[0]
        result = {}

        def qval(value):
            return value.toVariant() if hasattr(value, "toVariant") else value

        def sample():
            result["hostsAll"] = len(qval(window.property("hostsAll")) or [])
            result["onlineCount"] = window.property("onlineCount")
            result["openPorts"] = window.property("openPorts")
            result["lanFailed"] = window.property("lanFailed")
            result["machineHostname"] = window.property("machineHostname")
            result["listeners"] = len(qval(window.property("listeners")) or [])
            result["connections"] = len(qval(window.property("connections")) or [])
            result["scanning"] = window.property("scanning")
            result["scanIntervalSec"] = config.scanIntervalSec
            result["windowTitle"] = window.property("title")
            result["profile"] = window.property("profile")
            result["history"] = len(qval(window.property("history")) or [])
            app.quit()

        QTimer.singleShot(int(os.environ.get("HOST_TEST_WAIT_MS", "1400")), sample)
        QTimer.singleShot(int(os.environ.get("HOST_TEST_WAIT_MS", "1400")) + 1200, lambda: (out.update({"timeout": True}), app.quit()))
    else:
        QTimer.singleShot(0, app.quit)
    app.exec()
    if roots:
        out.update(result)
    out["warnings"] = warnings
    print("HOST_RESULT " + json.dumps(out), flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
