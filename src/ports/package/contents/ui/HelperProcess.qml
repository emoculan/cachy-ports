import QtQuick
import org.cachy.ports.bridge 1.0

// Native Qt6 QProcess bridge for the Ports applet (zero plasma5support, zero /bin/sh).
//
// Keeps the exact Quickshell Process + StdioCollector contract:
//   * `command` argv list passed directly to QProcess::start() (no shell)
//   * `clearEnvironment` + `environment` applied via QProcessEnvironment
//   * `signal(9)` kills the child immediately and drops late output
//   * event order: running=true -> stdout.dataChanged -> stdout.streamFinished
//                  -> exited(code, status) -> running=false
QtObject {
    id: root

    property var command: []
    property bool running: false
    property bool clearEnvironment: true
    property var environment: ({})
    property var stdout: null
    property string stderr: ""
    property int exitCode: 0
    property int exitStatus: 0

    signal exited(int exitCode, int exitStatus)

    property bool _active: false

    onRunningChanged: {
        if (root.running) {
            if (!root._active) root._start()
        } else if (root._active) {
            root.signal(9)
        }
    }

    function _start() {
        root._active = true
        root.exitCode = 0
        root.exitStatus = 0
        root.stderr = ""
        if (root.stdout && typeof root.stdout._reset === "function")
            root.stdout._reset()

        var argv = []
        if (Array.isArray(root.command)) {
            for (var i = 0; i < root.command.length; i++)
                argv.push(String(root.command[i]))
        } else if (typeof root.command === "string" && root.command !== "") {
            argv.push(root.command)
        }

        if (argv.length === 0 || argv[0] === "") {
            Qt.callLater(function() {
                if (root._active) root._complete("", "empty command", 127, 0)
            })
            return
        }

        nativeProc.clearEnvironment = root.clearEnvironment
        nativeProc.environment = root.environment || ({})
        nativeProc.command = argv
        nativeProc.running = true
    }

    function _complete(text, errText, code, status) {
        if (!root._active) return
        root._active = false
        root.exitCode = code
        root.exitStatus = status
        root.stderr = errText
        if (root.stdout) {
            if (typeof root.stdout._deliver === "function") root.stdout._deliver(text)
            else if ("text" in root.stdout) root.stdout.text = text
        }
        root.exited(root.exitCode, root.exitStatus)
        if (root.running) root.running = false
    }

    function signal(signum) {
        if (!root._active) return
        if (nativeProc.running) nativeProc.signal(signum)
        root._complete("", "", 137, 0)
    }

    property QtObject _proc: CachyNativeProcess {
        id: nativeProc
        onExited: function(code, status) {
            if (!root._active) return
            root._complete(nativeProc.stdoutText, nativeProc.stderrText, code, status)
        }
    }
}
