import sys, subprocess, json
from PySide6.QtCore import QTimer
from PySide6.QtWidgets import QApplication
import KStatusNotifierItem as k

def registered():
    r = subprocess.run(["busctl", "--user", "--json=short", "get-property", "org.kde.StatusNotifierWatcher", "/StatusNotifierWatcher", "org.kde.StatusNotifierWatcher", "RegisteredStatusNotifierItems"], capture_output=True, text=True)
    try: return set(json.loads(r.stdout)["data"])
    except Exception: return set()

app = QApplication(sys.argv); app.setQuitOnLastWindowClosed(False)
before = registered()
item = k.KStatusNotifierItem("cachy-activate-probe", parent=app, iconName="network-wired", title="cachy-probe")
fired = []
item.activateRequested.connect(lambda *a: (fired.append(a), print("ACTIVATE_SIGNAL", a, flush=True)))
def activate():
    added = sorted(registered() - before)
    print("ADDED", added, flush=True)
    if added:
        bus, _, obj = added[0].partition("/")
        p = subprocess.Popen(["busctl", "--user", "call", bus, "/" + obj, "org.kde.StatusNotifierItem", "Activate", "ii", "0", "0"], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        QTimer.singleShot(500, lambda: finish(p))
def finish(p):
    try:
        out, err = p.communicate(timeout=1)
    except Exception as e:
        out, err = "", repr(e); p.kill()
    print("ACTIVATE_CALL_RC", p.returncode, "OUT", out.strip(), "ERR", err.strip(), flush=True)
    print("FINAL_FIRED", fired, flush=True)
    app.quit()
QTimer.singleShot(900, activate)
QTimer.singleShot(5000, app.quit)
sys.exit(app.exec())
