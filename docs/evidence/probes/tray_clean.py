import sys, subprocess, time
from PySide6.QtCore import QTimer
from PySide6.QtGui import QIcon, QPixmap, QColor
from PySide6.QtWidgets import QApplication, QSystemTrayIcon

def registered():
    r = subprocess.run(["busctl", "--user", "--json=short", "get-property", "org.kde.StatusNotifierWatcher", "/StatusNotifierWatcher", "org.kde.StatusNotifierWatcher", "RegisteredStatusNotifierItems"], capture_output=True, text=True)
    import json
    try: return set(json.loads(r.stdout)["data"])
    except Exception: return set()

app = QApplication(sys.argv); app.setQuitOnLastWindowClosed(False)
before = registered()
pm = QPixmap(22, 22); pm.fill(QColor("#2ecc71"))
icon = QSystemTrayIcon(QIcon(pm)); icon.setToolTip("cachy-probe"); icon.show()
def check():
    after = registered()
    print("QSYSTEMTRAY available=", QSystemTrayIcon.isSystemTrayAvailable(), "added=", sorted(after-before), "removed=", sorted(before-after), flush=True)
    icon.hide(); app.quit()
QTimer.singleShot(1200, check)
QTimer.singleShot(4000, app.quit)
sys.exit(app.exec())
