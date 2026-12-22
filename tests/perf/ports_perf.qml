import QtQuick
import QtQuick.Window
import "../../src/ports/package/contents/ui" as Ports

// Offscreen benchmark harness: loads a listener payload (e.g. 512 rows) into
// the real CachyPanel + CachyPopup chain so render time covers the same tree
// the Plasma applet builds.
Window {
    id: win
    objectName: "portsPerfWindow"
    visible: true
    width: 520
    height: Math.max(80, popup.implicitHeight)
    color: "transparent"

    property double applyMs: 0
    property double hostMs: 0

    QtObject {
        id: host
        property bool expanded: true
    }

    Ports.CachyPanel {
        id: panel
        autoEnvProbe: false
        autoScan: false
        envReady: false
        home: "/home/test"
        expandedHost: host
    }

    Ports.CachyPopup {
        id: popup
        x: 0
        y: 0
        width: win.width
        height: win.height
        panel: panel
    }

    function loadPayload(jsonText) {
        var started = Date.now()
        panel.applyScan(jsonText)
        win.applyMs = Date.now() - started
    }

    function selectRow() {
        var started = Date.now()
        panel.moveCursor(1)
        win.hostMs = Date.now() - started
    }
}
