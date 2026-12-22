import sys, subprocess
from PySide6.QtCore import QTimer
from PySide6.QtGui import QIcon, QPixmap, QColor
from PySide6.QtWidgets import QApplication, QSystemTrayIcon

def registered():
    r = subprocess.run(["busctl", "--user", "--json=short", "get-property", "org.kde.StatusNotifierWatcher", "/StatusNotifierWatcher", "org.kde.StatusNotifierWatcher", "RegisteredStatusNotifierItems"], capture_output=True, text=True)
    return r.stdout.strip() or r.stderr.strip()

app = QApplication(sys.argv)
app.setQuitOnLastWindowClosed(False)
print("BASE", registered(), flush=True)
pm = QPixmap(22, 22); pm.fill(QColor("#2ecc71"))
icon = QSystemTrayIcon(QIcon(pm))
icon.setToolTip("cachy-probe")
icon.show()
def after_show():
    print("AFTER_SHOW", registered(), flush=True)
    icon.hide()
    QTimer.singleShot(400, after_hide)
def after_hide():
    print("AFTER_HIDE", registered(), flush=True)
    app.quit()
QTimer.singleShot(1200, after_show)
QTimer.singleShot(5000, app.quit)
sys.exit(app.exec())
