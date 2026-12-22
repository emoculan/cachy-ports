import sys
from PySide6.QtCore import QUrl, QTimer
from PySide6.QtGui import QGuiApplication
from PySide6.QtQml import QQmlApplicationEngine
from PySide6.QtQuick import QQuickWindow

app = QGuiApplication(sys.argv)
eng = QQmlApplicationEngine()
eng.warnings.connect(lambda ws: [print("WARN", w.toString(), flush=True) for w in ws])
eng.load(QUrl.fromLocalFile("/tmp/opencode/research/analysis/probes/kirigami_window2.qml"))
roots = eng.rootObjects()
print("PLATFORM", app.platformName(), "ROOTS", [(type(o).__name__, isinstance(o, QQuickWindow)) for o in roots], flush=True)
def check():
    if roots and isinstance(roots[0], QQuickWindow):
        img = roots[0].grabWindow(); ok = img.save("/tmp/opencode/research/analysis/probes/kirigami-%s.png" % app.platformName())
        print("GRAB", ok, img.width(), img.height(), flush=True)
    app.quit()
QTimer.singleShot(900, check)
QTimer.singleShot(5000, app.quit)
sys.exit(app.exec())
