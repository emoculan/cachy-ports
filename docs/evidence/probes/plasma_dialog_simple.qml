import QtQuick
import org.kde.plasma.core as PlasmaCore

PlasmaCore.Dialog {
    id: dialog
    visible: true
    width: 320
    height: 180
    mainItem: Rectangle {
        color: "#004070"
        implicitWidth: 320
        implicitHeight: 180
        Text { anchors.centerIn: parent; text: "PlasmaCore.Dialog " + Qt.platform.pluginName; color: "white"; font.pixelSize: 16 }
    }
}
