import sys, subprocess
from PySide6.QtCore import QTimer
from PySide6.QtGui import QIcon, QPixmap, QColor, QGuiApplication
from PySide6.QtWidgets import QSystemTrayIcon, QApplication

app = QApplication(sys.argv)
print("PLATFORM", app.platformName(), flush=True)
print("isSystemTrayAvailable", QSystemTrayIcon.isSystemTrayAvailable(), "supportsMessages", QSystemTrayIcon.supportsMessages(), flush=True)
app.setQuitOnLastWindowClosed(False)
pm = QPixmap(22, 22); pm.fill(QColor("#2ecc71"))
icon = QSystemTrayIcon(QIcon(pm))
icon.setToolTip("cachy-probe")
icon.show()
def check():
    out = subprocess.run(["busctl", "--user", "list"], capture_output=True, text=True).stdout
    names = [l for l in out.splitlines() if "StatusNotifierItem" in l and "Watcher" not in l and "Host" not in l]
    print("SNI_NAMES_DURING", len(names), flush=True)
    for n in names: print("  ", n, flush=True)
    print("icon.isVisible", icon.isVisible(), "geometry", icon.geometry(), flush=True)
    icon.hide()
    app.quit()
QTimer.singleShot(1200, check)
QTimer.singleShot(5000, app.quit)
sys.exit(app.exec())
