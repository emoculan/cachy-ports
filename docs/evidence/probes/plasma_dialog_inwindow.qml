import QtQuick
import org.kde.plasma.core as PlasmaCore

Window {
    visible: true; width: 300; height: 180
    Rectangle { anchors.fill: parent; color: "#123456"
        PlasmaCore.Dialog { id: d; visible: false; mainItem: Item {} }
        Component.onCompleted: console.log("IN_WINDOW_LOADED", d !== null)
    }
    Timer { interval: 500; running: true; onTriggered: Qt.exit(0) }
}
