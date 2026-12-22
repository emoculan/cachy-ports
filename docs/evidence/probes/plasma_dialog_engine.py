import sys
from PySide6.QtCore import QUrl, QTimer
from PySide6.QtGui import QGuiApplication
from PySide6.QtQml import QQmlApplicationEngine

app = QGuiApplication(sys.argv)
print("PLATFORM", app.platformName(), flush=True)
eng = QQmlApplicationEngine()
eng.warnings.connect(lambda ws: [print("WARN", w.toString(), flush=True) for w in ws])
eng.load(QUrl.fromLocalFile("/tmp/opencode/research/analysis/probes/plasma_dialog.qml"))
print("ROOTS", [type(o).__name__ for o in eng.rootObjects()], flush=True)
QTimer.singleShot(2500, app.quit)
rc = app.exec()
print("RC", rc, flush=True)
