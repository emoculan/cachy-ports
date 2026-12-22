import QtQuick
import qs.Commons

// Compact port number pill; ports that serve something known get the warm
// accent text, unknowns stay quiet.
Rectangle {
    id: root
    required property int port
    property string service: ""
    property string klass: ""
    property string app: ""
    property bool showService: false
    property string fontFamily: DoctorPalette.sans

    readonly property bool hasNamedService: service !== ""
        && service !== "tcp" && service !== "tcp6"
        && service !== "udp" && service !== "udp6"
    readonly property bool known: hasNamedService
    readonly property string badgeText: {
        var text = String(root.port)
        if (root.showService && root.hasNamedService)
            text += " · " + root.service
        if (root.app !== "" && root.app.toLowerCase() !== root.service.toLowerCase())
            text += " (" + root.app + ")"
        return text
    }

    implicitWidth: label.implicitWidth + 12
    implicitHeight: label.implicitHeight + 4
    radius: DoctorPalette.radius
    color: known ? DoctorPalette.accentSoft : "transparent"
    border.width: 1
    border.color: known ? DoctorPalette.borderStrong : DoctorPalette.border

    Text {
        id: label
        textFormat: Text.PlainText
        anchors.centerIn: parent
        text: root.badgeText
        color: root.known ? DoctorPalette.text : DoctorPalette.secondary
        font.family: root.fontFamily
        font.pixelSize: Style.font.caption
        font.bold: root.known
    }
}
