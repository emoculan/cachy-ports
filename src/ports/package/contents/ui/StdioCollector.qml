import QtQuick

// Minimal stand-in for Quickshell's StdioCollector for the Plasma bridge.
// DataSource's executable engine reports a command's output once it exits, so
// text arrives at stream end (the same delivery point as waitForEnd: true).
QtObject {
    id: root

    property string text: ""
    property bool waitForEnd: true

    signal dataChanged()
    signal streamFinished()

    function _reset() {
        if (root.text !== "") root.text = ""
    }

    function _deliver(value) {
        root.text = String(value || "")
        root.dataChanged()
        root.streamFinished()
    }
}
