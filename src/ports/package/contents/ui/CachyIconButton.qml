import QtQuick
import qs.Commons
import qs.Commons as Commons

// Compact representation: the Ports bar button.
//
// Upstream Panel.qml's BarIconButton: radar glyph U+F0437, coloured urgent
// while `alerting`. Left click toggles the popup, middle click rescans, and
// right click passes through to Plasma's native applet context menu (S13). The
// hover tooltip is PlasmoidItem.toolTipMainText, bound to panel.barTooltip().
Item {
    id: root

    property var panel: null

    readonly property color ink: Commons.Color.foreground
    readonly property color urgentColor: Commons.Color.urgent
    readonly property bool alerting: panel ? panel.alerting : false

    implicitWidth: Style.bar.iconSlot
    implicitHeight: Style.bar.sizeHorizontal

    Text {
        id: glyph
        textFormat: Text.PlainText
        anchors.centerIn: parent
        text: root.panel ? root.panel.glyphs.radar : String.fromCodePoint(0xF0437)
        color: root.alerting ? root.urgentColor : root.ink
        font.family: Style.font.family
        font.pixelSize: Style.bar.iconFont
        renderType: Text.NativeRendering
        scale: mouse.pressed ? 0.9 : 1

        Behavior on color {
            ColorAnimation { duration: Style.duration(160) }
        }
        Behavior on scale {
            NumberAnimation {
                duration: Style.duration(160)
                easing.type: Easing.Bezier
                easing.bezierCurve: Style.easeOut
            }
        }
    }

    MouseArea {
        id: mouse
        anchors.fill: parent
        acceptedButtons: Qt.LeftButton | Qt.MiddleButton
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        Accessible.role: Accessible.Button
        Accessible.name: "Ports"
        onClicked: function(mouseEvent) {
            if (!root.panel) return
            if (mouseEvent.button === Qt.MiddleButton) root.panel.refresh()
            else root.panel.toggle()
        }
    }
}
