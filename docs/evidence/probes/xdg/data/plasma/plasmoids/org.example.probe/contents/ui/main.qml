import QtQuick
import QtQuick.Layouts
import org.kde.plasma.plasmoid
import org.kde.plasma.core as PlasmaCore
import org.kde.plasma.components as PlasmaComponents3
import org.kde.plasma.extras as PlasmaExtras
import org.kde.kirigami as Kirigami

PlasmoidItem {
    id: root
    preferredRepresentation: fullRepresentation
    Plasmoid.status: PlasmaCore.Types.ActiveStatus
    fullRepresentation: ColumnLayout {
        PlasmaExtras.Heading { text: "Probe Applet"; level: 2 }
        PlasmaComponents3.Button { text: "Action" }
        Kirigami.Icon { source: "network-wired"; implicitWidth: 24; implicitHeight: 24 }
    }
    Component.onCompleted: console.log("PROBE_APPLET_LOADED")
}
