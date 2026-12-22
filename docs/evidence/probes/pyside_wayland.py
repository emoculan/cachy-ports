import sys, time
from PySide6.QtCore import QUrl, QTimer
from PySide6.QtGui import QGuiApplication
from PySide6.QtQuick import QQuickView

app = QGuiApplication(sys.argv)
print("PLATFORM", app.platformName(), flush=True)
view = QQuickView()
view.setSource(QUrl.fromLocalFile("/tmp/opencode/research/analysis/probes/view.qml"))
print("ERRORS", [e.toString() for e in view.errors()], flush=True)
view.setWidth(320); view.setHeight(180)
view.show()
def grab():
    img = view.grabWindow()
    ok = img.save("/tmp/opencode/research/analysis/probes/pyside-wayland.png")
    print("GRAB", ok, img.width(), img.height(), "exposed", view.isExposed(), flush=True)
    app.quit()
QTimer.singleShot(900, grab)
QTimer.singleShot(5000, app.quit)
sys.exit(app.exec())
