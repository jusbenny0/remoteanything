"""Window that writes down the input it receives, for tests/live/run.sh."""

import json
import sys

from PyQt6.QtCore import Qt, QTimer
from PyQt6.QtWidgets import QApplication, QPlainTextEdit

log = open(sys.argv[1], "w", buffering=1)


def write(kind, **data):
    log.write(json.dumps({"kind": kind, **data}, ensure_ascii=False) + "\n")


class Window(QPlainTextEdit):
    def __init__(self):
        super().__init__()
        self.setWindowTitle("RemoteAnything test window")
        self.setWindowFlag(Qt.WindowType.WindowStaysOnTopHint)
        self.resize(700, 500)
        self.viewport().setMouseTracking(True)
        self.setContextMenuPolicy(Qt.ContextMenuPolicy.NoContextMenu)
        self.textChanged.connect(lambda: write("text", value=self.toPlainText()))

    def mouseMoveEvent(self, e):
        write("move", x=e.position().x(), y=e.position().y())

    def mousePressEvent(self, e):
        write("press", button=e.button().name)

    def wheelEvent(self, e):
        write("wheel", dy=e.angleDelta().y())

    def focusOutEvent(self, e):
        write("focus_lost")
        super().focusOutEvent(e)


app = QApplication(["remoteanything-test"])
window = Window()
window.show()
QTimer.singleShot(60_000, app.quit)  # never stays behind
app.exec()
