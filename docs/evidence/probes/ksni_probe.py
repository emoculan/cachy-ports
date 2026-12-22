import sys, subprocess
from PySide6.QtCore import QTimer
from PySide6.QtWidgets import QApplication
import KStatusNotifierItem as k

def registered():
    r = subprocess.run(["busctl", "--user", "--json=short", "get-property", "org.kde.StatusNotifierWatcher", "/StatusNotifierWatcher", "org.kde.StatusNotifierWatcher", "RegisteredStatusNotifierItems"], capture_output=True, text=True)
    return r.stdout.strip() or r.stderr.strip()

app = QApplication(sys.argv)
app.setQuitOnLastWindowClosed(False)
print("BASE", registered(), flush=True)
item = k.KStatusNotifierItem("cachy-probe", iconName="network-wired", title="cachy-probe")
print("methods_ok", item.id(), item.status(), item.iconName(), flush=True)
def check():
    print("DURING", registered(), flush=True)
    item.setStatus(k.KStatusNotifierItem.ItemStatus.Active)
    QTimer.singleShot(500, check2)
def check2():
    print("AFTER_ACTIVE", registered(), flush=True)
    app.quit()
QTimer.singleShot(800, check)
QTimer.singleShot(5000, app.quit)
sys.exit(app.exec())
