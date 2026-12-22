import sys
from PySide6.QtCore import QUrl, QTimer
from PySide6.QtGui import QGuiApplication
from PySide6.QtQml import QQmlApplicationEngine
from PySide6.QtQuick import QQuickWindow

app = QGuiApplication(sys.argv)
print("PLATFORM", app.platformName(), flush=True)
eng = QQmlApplicationEngine()
eng.warnings.connect(lambda ws: [print("WARN", w.toString(), flush=True) for w in ws])
eng.load(QUrl.fromLocalFile("/tmp/opencode/research/analysis/probes/plasma_dialog_simple.qml"))
roots = eng.rootObjects()
print("ROOTS", [(type(o).__name__, isinstance(o, QQuickWindow)) for o in roots], flush=True)
def check():
    if not roots:
        print("NO_ROOT", flush=True); app.quit(); return
    w = roots[0]
    try:
        print("VISIBLE", w.isVisible(), "SIZE", w.width(), w.height(), flush=True)
    except Exception as e:
        print("PROPS_ERR", repr(e), flush=True)
    if isinstance(w, QQuickWindow):
        img = w.grabWindow()
        ok = img.save("/tmp/opencode/research/analysis/probes/plasma-dialog-%s.png" % app.platformName())
        print("GRAB", ok, img.width(), img.height(), flush=True)
    app.quit()
QTimer.singleShot(1000, check)
QTimer.singleShot(6000, app.quit)
sys.exit(app.exec())
