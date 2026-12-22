import QtQuick

Window {
    id: win
    width: 240
    height: 140
    visible: true
    title: "probe"
    Rectangle {
        id: root
        anchors.fill: parent
        color: "#1e3a5f"
        Rectangle { x: 20; y: 20; width: 80; height: 40; radius: 8; color: "#f39c12" }
        Text { anchors.centerIn: parent; text: "Offscreen QML"; color: "white"; font.pixelSize: 20 }
    }
    Timer {
        interval: 600; running: true
        onTriggered: {
            root.grabToImage(function(result) {
                var ok = result.saveToFile("/tmp/opencode/research/analysis/probes/offscreen-qml.png")
                console.log("GRAB_SAVE", ok)
                Qt.exit(ok ? 0 : 3)
            })
        }
    }
    Component.onCompleted: console.log("PLATFORM", Qt.platform.pluginName)
}
