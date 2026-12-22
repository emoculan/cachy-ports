import QtQuick
import org.kde.plasma.core as PlasmaCore

PlasmaCore.Dialog {
    id: dialog
    visible: true
    width: 320
    height: 180
    mainItem: Rectangle {
        id: root
        color: "#004070"
        Text { anchors.centerIn: parent; text: "PlasmaCore.Dialog " + Qt.platform.pluginName; color: "white"; font.pixelSize: 16 }
        Component.onCompleted: console.log("DIALOG_MAINITEM_READY")
        Timer {
            interval: 900; running: true
            onTriggered: root.grabToImage(function(result) {
                var ok = result.saveToFile("/tmp/opencode/research/analysis/probes/plasma-dialog-" + Qt.platform.pluginName + ".png")
                console.log("DIALOG_GRAB_SAVE", ok, Qt.platform.pluginName)
                Qt.exit(ok ? 0 : 3)
            })
        }
    }
}
