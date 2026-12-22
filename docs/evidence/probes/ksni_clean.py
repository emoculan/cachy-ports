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
item = k.KStatusNotifierItem("cachy-probe", parent=app, iconName="network-wired", title="cachy-probe")
fired = []
item.activateRequested.connect(lambda *a: (fired.append(a), print("ACTIVATE_SIGNAL", a, flush=True)))
def check():
    after = registered()
    added = sorted(after - before)
    print("KSNI added=", added, "fired=", fired, flush=True)
    if added:
        bus, _, obj = added[0].partition("/")
        obj = "/" + obj
        r = subprocess.run(["busctl", "--user", "call", bus, obj, "org.kde.StatusNotifierItem", "Activate", "ii", "0", "0"], capture_output=True, text=True)
        print("CALL_ACTIVATE rc=", r.returncode, r.stderr.strip(), flush=True)
    QTimer.singleShot(400, finish)
def finish():
    print("FINAL_FIRED=", fired, flush=True)
    app.quit()
QTimer.singleShot(1000, check)
QTimer.singleShot(5000, app.quit)
sys.exit(app.exec())
