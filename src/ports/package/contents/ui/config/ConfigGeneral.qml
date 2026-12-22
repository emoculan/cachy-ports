import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kcmutils as KCM
import org.kde.kirigami as Kirigami
import org.kde.plasma.plasmoid

KCM.SimpleKCM {
    id: page

    property int cfg_refreshIntervalSec: Plasmoid.configuration.refreshIntervalSec
    property string cfg_iconAlert: Plasmoid.configuration.iconAlert
    property string cfg_ignoredPorts: Plasmoid.configuration.ignoredPorts
    property string cfg_hiddenNames: Plasmoid.configuration.hiddenNames
    property bool cfg_showSystem: Plasmoid.configuration.showSystem
    property bool cfg_showGuesses: Plasmoid.configuration.showGuesses
    property bool cfg_includeDocker: Plasmoid.configuration.includeDocker
    property bool cfg_includeUdp: Plasmoid.configuration.includeUdp
    property bool cfg_confirmActions: Plasmoid.configuration.confirmActions
    property string cfg_themeMode: Plasmoid.configuration.themeMode

    Kirigami.FormLayout {
        QQC2.SpinBox {
            id: refreshInterval
            Kirigami.FormData.label: "Refresh interval (seconds):"
            from: 2
            to: 120
            stepSize: 1
            editable: true
            value: page.cfg_refreshIntervalSec
            onValueModified: page.cfg_refreshIntervalSec = refreshInterval.value
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.text: "Seconds between scans. Opening the panel always scans immediately."
        }

        QQC2.ComboBox {
            id: iconAlert
            Kirigami.FormData.label: "Icon alert:"
            model: ["Network", "Network and VPN", "Never"]
            currentIndex: Math.max(0, model.indexOf(page.cfg_iconAlert))
            onActivated: function(index) { page.cfg_iconAlert = iconAlert.textAt(index) }
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.text: "When the bar icon turns the urgent colour. Never keeps it the same colour as the rest of the bar."
        }

        QQC2.TextField {
            id: ignoredPorts
            Kirigami.FormData.label: "Ignored ports:"
            text: page.cfg_ignoredPorts
            placeholderText: "53,631,5353"
            onTextEdited: page.cfg_ignoredPorts = ignoredPorts.text
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.text: "Comma-separated ports or ranges to leave out, e.g. 53,631,8000-8010."
        }

        QQC2.TextField {
            id: hiddenNames
            Kirigami.FormData.label: "Hidden names:"
            text: page.cfg_hiddenNames
            placeholderText: "spotify,kdeconnectd"
            onTextEdited: page.cfg_hiddenNames = hiddenNames.text
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.text: "Comma-separated process, container, service or guessed names to leave out."
        }

        Item {
            Kirigami.FormData.isSection: true
        }

        QQC2.CheckBox {
            id: showSystem
            Kirigami.FormData.label: "Show system listeners:"
            checked: page.cfg_showSystem
            onToggled: page.cfg_showSystem = showSystem.checked
        }

        QQC2.CheckBox {
            id: showGuesses
            Kirigami.FormData.label: "Guess unnamed services:"
            checked: page.cfg_showGuesses
            onToggled: page.cfg_showGuesses = showGuesses.checked
        }

        QQC2.CheckBox {
            id: includeDocker
            Kirigami.FormData.label: "Include Docker:"
            checked: page.cfg_includeDocker
            onToggled: page.cfg_includeDocker = includeDocker.checked
        }

        QQC2.CheckBox {
            id: includeUdp
            Kirigami.FormData.label: "Include UDP:"
            checked: page.cfg_includeUdp
            onToggled: page.cfg_includeUdp = includeUdp.checked
        }

        QQC2.CheckBox {
            id: confirmActions
            Kirigami.FormData.label: "Confirm stop and kill:"
            checked: page.cfg_confirmActions
            onToggled: page.cfg_confirmActions = confirmActions.checked
        }

        QQC2.ComboBox {
            id: themeMode
            Kirigami.FormData.label: "Theme:"
            model: [
                { value: "omarchy", label: "Omarchy (Dark Charcoal)" },
                { value: "plasma", label: "Follow Plasma Theme" }
            ]
            textRole: "label"
            currentIndex: page.cfg_themeMode === "plasma" ? 1 : 0
            onActivated: function(index) { page.cfg_themeMode = index === 1 ? "plasma" : "omarchy" }
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.text: "Use pinned Omarchy colors or follow your active KDE Plasma color scheme."
        }
    }
}
