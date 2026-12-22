import QtQuick
import org.kde.plasma.plasmoid
import org.kde.plasma.core as PlasmaCore

PlasmoidItem {
    id: root

    Plasmoid.title: "Ports"
    Plasmoid.icon: "network-wired"
    Plasmoid.backgroundHints: PlasmaCore.Types.NoBackground

    Plasmoid.contextualActions: [
        PlasmaCore.Action {
            text: "Refresh"
            icon.name: "view-refresh"
            onTriggered: portsPanel.refresh()
        },
        PlasmaCore.Action {
            text: "Open Port Doctor"
            icon.name: "network-wired"
            onTriggered: portsPanel.openPortDoctor("")
        }
    ]

    toolTipMainText: portsPanel.barTooltip()
    toolTipSubText: ""

    readonly property bool planar: Plasmoid.formFactor === PlasmaCore.Types.Planar
    preferredRepresentation: planar ? fullRepresentation : null

    property string _appliedConfig: ""

    CachyPanel {
        id: portsPanel
        expandedHost: root
        hasExternalConfigHost: true
        config: ({
            refreshIntervalSec: Plasmoid.configuration.refreshIntervalSec,
            iconAlert: Plasmoid.configuration.iconAlert,
            ignoredPorts: Plasmoid.configuration.ignoredPorts,
            hiddenNames: Plasmoid.configuration.hiddenNames,
            showSystem: Plasmoid.configuration.showSystem,
            showGuesses: Plasmoid.configuration.showGuesses,
            includeDocker: Plasmoid.configuration.includeDocker,
            includeUdp: Plasmoid.configuration.includeUdp,
            confirmActions: Plasmoid.configuration.confirmActions,
            themeMode: Plasmoid.configuration.themeMode || "omarchy"
        })
        onSettingUpdated: function(key, value) {
            if (key === "ignoredPorts" || key === "hiddenNames") {
                Plasmoid.configuration[key] = String(value)
            }
        }
        onConfigChanged: {
            if (!portsPanel.envReady) return
            var signature = JSON.stringify(portsPanel.config)
            if (signature === root._appliedConfig) return
            root._appliedConfig = signature
            portsPanel.settingsChanged()
        }
    }

    compactRepresentation: Component {
        CachyIconButton {
            panel: portsPanel
        }
    }

    fullRepresentation: Component {
        CachyPopup {
            panel: portsPanel
        }
    }
}
