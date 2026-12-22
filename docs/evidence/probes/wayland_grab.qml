import QtQuick

Window {
    id: win
    width: 280
    height: 150
    visible: true
    Rectangle {
        id: root
        anchors.fill: parent
        color: "#14532d"
        Text { anchors.centerIn: parent; text: "Wayland QML " + Qt.platform.pluginName; color: "white"; font.pixelSize: 18 }
    }
    Timer {
        interval: 700; running: true
        onTriggered: root.grabToImage(function(result) {
            var ok = result.saveToFile("/tmp/opencode/research/analysis/probes/wayland-qml6.png")
            console.log("WAYLAND_GRAB_SAVE", ok, Qt.platform.pluginName)
            Qt.exit(ok ? 0 : 3)
        })
    }
}
