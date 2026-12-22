"""QML bridge types replacing Quickshell's Process and StdioCollector.

Port Doctor's panel logic (Panel.qml upstream) drives two long-lived
`Process` objects and reads each child's stdout through a `StdioCollector`.
The upstream QML is kept as-is apart from that host seam; these two classes
provide the same surface on top of Qt's QProcess:

    CachyProcess {
        id: lanProcess
        running: false
        command: ["/usr/bin/python3", "-I", "-B", "...", "lan"]
        stdout: StdioCollector {
            waitForEnd: true
            onStreamFinished: root.applyLan(text)
        }
    }

`signal(int)` mirrors Quickshell's Process.signal so the 16s/5s watchdogs
can SIGKILL a wedged scan exactly like upstream.
"""

from __future__ import annotations

import codecs

from PySide6.QtCore import (
    Property,
    QObject,
    QProcess,
    QProcessEnvironment,
    Signal,
    Slot,
)


MAX_OUTPUT_CHARS = 4 * 1024 * 1024


class StdioCollector(QObject):
    """Collects one process stream with O(1) chunking and a hard byte/char cap."""

    textChanged = Signal()
    dataChanged = Signal()
    streamFinished = Signal()
    waitForEndChanged = Signal()

    def __init__(self, parent: QObject | None = None) -> None:
        super().__init__(parent)
        self._chunks: list[str] = []
        self._length = 0
        self._cached: str | None = ""
        self._truncated = False
        self._wait_for_end = True

    @Property(str, notify=textChanged)
    def text(self) -> str:
        if self._cached is None:
            self._cached = "".join(self._chunks)
        return self._cached

    @property
    def truncated(self) -> bool:
        return self._truncated

    @Property(bool, notify=waitForEndChanged)
    def waitForEnd(self) -> bool:  # noqa: N802 - QML property name
        return self._wait_for_end

    @waitForEnd.setter
    def waitForEnd(self, value: bool) -> None:  # noqa: N802
        value = bool(value)
        if value != self._wait_for_end:
            self._wait_for_end = value
            self.waitForEndChanged.emit()

    @Slot(str)
    def append(self, chunk: str) -> None:
        if not chunk or self._truncated:
            return
        remaining = MAX_OUTPUT_CHARS - self._length
        if len(chunk) > remaining:
            self._truncated = True
            if remaining > 0:
                self._chunks.append(chunk[:remaining])
                self._length += remaining
                self._cached = None
                self.dataChanged.emit()
                self.textChanged.emit()
            return
        self._chunks.append(chunk)
        self._length += len(chunk)
        self._cached = None
        self.dataChanged.emit()
        self.textChanged.emit()

    @Slot()
    def clear(self) -> None:
        had_data = self._length > 0 or self._truncated
        self._chunks.clear()
        self._length = 0
        self._cached = ""
        self._truncated = False
        if had_data:
            self.dataChanged.emit()
            self.textChanged.emit()

    def finish(self) -> None:
        # Emitted from the owning CachyProcess after the final read, before
        # `running` turns false, the order Quickshell's Process uses.
        self.streamFinished.emit()


class CachyProcess(QObject):
    """QProcess wrapper matching the Quickshell Process surface we use."""

    runningChanged = Signal()
    exited = Signal(int, int)
    commandChanged = Signal()
    stdoutChanged = Signal()
    stderrChanged = Signal()
    clearEnvironmentChanged = Signal()
    environmentChanged = Signal()

    def __init__(self, parent: QObject | None = None) -> None:
        super().__init__(parent)
        self._proc: QProcess | None = None
        self._running = False
        self._command: list[str] = []
        self._stdout: QObject | None = None
        self._stderr: QObject | None = None
        self._clear_environment = False
        self._environment: dict[str, str] = {}
        self._stdout_decoder = codecs.getincrementaldecoder("utf-8")("replace")
        self._stderr_decoder = codecs.getincrementaldecoder("utf-8")("replace")

    # ------------------------------------------------------------- command

    @Property("QVariantList", notify=commandChanged)
    def command(self) -> list[str]:
        return list(self._command)

    @command.setter
    def command(self, value) -> None:
        if value is None:
            items: list[str] = []
        elif isinstance(value, str):
            items = [value]
        else:
            items = [str(item) for item in value]
        if items != self._command:
            self._command = items
            self.commandChanged.emit()

    # ------------------------------------------------------------ collectors

    @Property(QObject, notify=stdoutChanged)
    def stdout(self) -> QObject | None:
        return self._stdout

    @stdout.setter
    def stdout(self, collector: QObject | None) -> None:
        if collector is not self._stdout:
            self._stdout = collector
            self.stdoutChanged.emit()

    @Property(QObject, notify=stderrChanged)
    def stderr(self) -> QObject | None:
        return self._stderr

    @stderr.setter
    def stderr(self, collector: QObject | None) -> None:
        if collector is not self._stderr:
            self._stderr = collector
            self.stderrChanged.emit()

    # ------------------------------------------------------------ environment

    @Property(bool, notify=clearEnvironmentChanged)
    def clearEnvironment(self) -> bool:  # noqa: N802
        return self._clear_environment

    @clearEnvironment.setter
    def clearEnvironment(self, value: bool) -> None:  # noqa: N802
        value = bool(value)
        if value != self._clear_environment:
            self._clear_environment = value
            self.clearEnvironmentChanged.emit()

    @Property("QVariantMap", notify=environmentChanged)
    def environment(self) -> dict[str, str]:
        return dict(self._environment)

    @environment.setter
    def environment(self, value) -> None:
        env = {str(k): str(v) for k, v in dict(value or {}).items()}
        if env != self._environment:
            self._environment = env
            self.environmentChanged.emit()

    # ---------------------------------------------------------------- running

    @Property(bool, notify=runningChanged)
    def running(self) -> bool:
        return self._running

    @running.setter
    def running(self, value: bool) -> None:
        if bool(value) == self._running:
            return
        if value:
            self._start()
        else:
            self._proc.kill() if self._proc is not None else None

    def _start(self) -> None:
        if not self._command:
            return
        if self._proc is not None:
            self._proc.kill()
            self._proc.waitForFinished(1000)
            self._proc = None

        for collector in (self._stdout, self._stderr):
            if collector is not None and hasattr(collector, "clear"):
                collector.clear()
        self._stdout_decoder.reset()
        self._stderr_decoder.reset()

        proc = QProcess(self)
        proc.setProcessChannelMode(QProcess.ProcessChannelMode.SeparateChannels)
        if self._clear_environment:
            env = QProcessEnvironment()
        else:
            env = QProcessEnvironment.systemEnvironment()
        for key, value in self._environment.items():
            env.insert(key, value)
        proc.setProcessEnvironment(env)

        proc.readyReadStandardOutput.connect(self._read_stdout)
        proc.readyReadStandardError.connect(self._read_stderr)
        proc.finished.connect(self._on_finished)
        proc.errorOccurred.connect(self._on_error)

        self._proc = proc
        self._running = True
        self.runningChanged.emit()
        proc.start(self._command[0], self._command[1:])

    def _read_stdout(self) -> None:
        if self._proc is None or self._stdout is None:
            return
        if getattr(self._stdout, "truncated", False):
            self._proc.kill()
            return
        data = bytes(self._proc.readAllStandardOutput())
        if data:
            text = self._stdout_decoder.decode(data, final=False)
            if text:
                self._stdout.append(text)
            if getattr(self._stdout, "truncated", False):
                self._proc.kill()

    def _read_stderr(self) -> None:
        if self._proc is None or self._stderr is None:
            return
        if getattr(self._stderr, "truncated", False):
            self._proc.kill()
            return
        data = bytes(self._proc.readAllStandardError())
        if data:
            text = self._stderr_decoder.decode(data, final=False)
            if text:
                self._stderr.append(text)
            if getattr(self._stderr, "truncated", False):
                self._proc.kill()

    @Slot(int)
    def signal(self, number: int) -> None:
        if self._proc is None:
            return
        if number == 9:
            self._proc.kill()
        else:
            self._proc.terminate()

    def _on_error(self, error) -> None:
        # FailedToStart never reaches finished(); report it like an exit so a
        # caller waiting on the process is not stuck forever.
        if self._proc is not None and error == QProcess.ProcessError.FailedToStart:
            self._finish_process(-1, 1)

    def _on_finished(self, exit_code: int, exit_status) -> None:
        self._finish_process(
            int(exit_code), 0 if exit_status == QProcess.ExitStatus.NormalExit else 1
        )

    def _finish_process(self, exit_code: int, exit_status: int) -> None:
        proc = self._proc
        if proc is None:
            return
        # Drain anything the child wrote just before exiting and flush decoders.
        if self._stdout is not None and not getattr(self._stdout, "truncated", False):
            data = bytes(proc.readAllStandardOutput())
            text = self._stdout_decoder.decode(data, final=True)
            if text:
                self._stdout.append(text)
        if self._stderr is not None and not getattr(self._stderr, "truncated", False):
            data = bytes(proc.readAllStandardError())
            text = self._stderr_decoder.decode(data, final=True)
            if text:
                self._stderr.append(text)
        if self._stdout is not None:
            self._stdout.finish()
        if self._stderr is not None:
            self._stderr.finish()
        self._proc = None
        # Upstream: stdout finishes, then `exited`, then `running` turns false.
        self.exited.emit(exit_code, exit_status)
        if self._running:
            self._running = False
            self.runningChanged.emit()
        proc.deleteLater()


def register_qml_types() -> None:
    """Register bridge types for `import Cachy.PortDoctor 1.0`."""
    from PySide6.QtQml import qmlRegisterType

    qmlRegisterType(CachyProcess, "Cachy.PortDoctor", 1, 0, "CachyProcess")
    qmlRegisterType(StdioCollector, "Cachy.PortDoctor", 1, 0, "StdioCollector")
