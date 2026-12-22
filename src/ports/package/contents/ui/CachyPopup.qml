import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import qs.Commons
import qs.Commons as Commons
import qs.Ui

// Ports popup card (fullRepresentation of the Plasma 6 applet).
//
// Phase 2/3/4 + responsive widget upgrades:
//   * Single virtualized ListView (reuseItems: true, section headers) replacing
//     3 full-tree Repeaters -> instant applyScan and minimal RSS at 512+ listeners.
//   * Responsive 520 px default width with Plasma Layout.* hints, dynamic
//     ListView height filling available space, slim scrollbar with reserved
//     right inset, dynamic row trailing width, and wrapping chips/footer/tooltips.
//   * Hero "Open in Port Doctor" bridge button + scope filter chips.
//   * Inline expandable detail drawer (`i` key or info icon) with Copy Command,
//     Ignore Port, Hide Name, Stop User Service, and Inspect in Port Doctor.
//   * Reactive theme support (Omarchy default or Follow Plasma via Style/Color).
Item {
    id: popupRoot

    property var panel: null

    implicitWidth: Style.space(520)
    implicitHeight: cardHeight
    focus: true

    Layout.minimumWidth: Style.space(360)
    Layout.preferredWidth: implicitWidth
    Layout.minimumHeight: Math.min(cardHeight, layout.Layout.minimumHeight + verticalInset)
    Layout.preferredHeight: implicitHeight

    readonly property real verticalInset: card.contentTopInset + card.contentBottomInset
    readonly property real cardHeight: Math.min(Style.space(680),
        Math.max(verticalInset, layout.implicitHeight + verticalInset))

    readonly property bool showScopeChips: !!panel && panel.scanned && panel.shown.length > 0
        && (panel.networkCount > 0 || panel.vpnCount > 0 || panel.containerCount > 0)

    onActiveFocusChanged: {
        if (activeFocus && keyCatcher && !keyCatcher.activeFocus)
            keyCatcher.forceActiveFocus()
    }

    Component.onCompleted: {
        if (!panel) return
        panel.listFlick = flick
        panel.listItems = flick.contentItem
        panel.searchLoader = searchLoader
        panel.confirmDialog = confirm
        panel.keyCatcher = keyCatcher
        if (panel.opened) {
            if (panel.listFlick) panel.listFlick.contentY = 0
            keyCatcher.forceActiveFocus()
        }
    }

    Component.onDestruction: {
        if (!panel) return
        if (panel.listFlick === flick) panel.listFlick = null
        if (panel.listItems === flick.contentItem) panel.listItems = null
        if (panel.searchLoader === searchLoader) panel.searchLoader = null
        if (panel.confirmDialog === confirm) panel.confirmDialog = null
        if (panel.keyCatcher === keyCatcher) panel.keyCatcher = null
    }

    Connections {
        target: popupRoot.panel
        function onOpenedChanged() {
            if (!popupRoot.panel) return
            if (popupRoot.panel.opened) {
                if (popupRoot.panel.listFlick) popupRoot.panel.listFlick.contentY = 0
                if (keyCatcher) keyCatcher.forceActiveFocus()
            }
        }
    }

    BorderSurface {
        id: card
        anchors.fill: parent
        color: Commons.Color.popups.background
        borderSpec: Border.surfaceSpec("popups", "border", Commons.Color.popups.border, Math.max(1, Style.space(2)))
        padding: Style.spacing.popupPadding
        radius: Style.cornerRadius

        Item {
            id: contentHolder
            anchors.fill: parent
            anchors.topMargin: card.contentTopInset
            anchors.rightMargin: card.contentRightInset
            anchors.bottomMargin: card.contentBottomInset
            anchors.leftMargin: card.contentLeftInset
            clip: true
            LayoutMirroring.enabled: Commons.I18n.rightToLeft
            LayoutMirroring.childrenInherit: true

            PanelKeyCatcher {
                id: keyCatcher
                property alias listFlick: flick
                property alias listItems: flick.contentItem
                property alias searchField: searchLoader.field
                property alias confirmDialog: confirm
                implicitHeight: layout.implicitHeight
                anchors.fill: parent
                blocked: searchLoader.typing && !confirm.opened

                onCloseRequested: {
                    if (confirm.opened) popupRoot.panel.cancelPending()
                    else if (!searchLoader.clear()) popupRoot.panel.close()
                }
                onTabRequested: function(direction) {
                    if (confirm.opened) confirm.selectedIndex = confirm.selectedIndex === 0 ? 1 : 0
                }
                onMoveRequested: function(dx, dy) {
                    if (confirm.opened) {
                        if (dx !== 0) confirm.selectedIndex = confirm.selectedIndex === 0 ? 1 : 0
                        return
                    }
                    if (dy !== 0) popupRoot.panel.moveCursor(dy)
                }
                onActivateRequested: {
                    if (confirm.opened) {
                        if (confirm.selectedIndex === 0) popupRoot.panel.cancelPending()
                        else popupRoot.panel.runPending()
                        return
                    }
                    popupRoot.panel.perform(popupRoot.panel.cursorListener, "open")
                }
                onDeleteRequested: {
                    if (confirm.opened) return
                    var l = popupRoot.panel.cursorListener
                    popupRoot.panel.perform(l, popupRoot.panel.has(l, "stop") ? "stop" : "terminate")
                }
                onTextKey: function(t) {
                    if (confirm.opened) return
                    if (t === "r" || t === "R") popupRoot.panel.refresh()
                    else if (t === "c") popupRoot.panel.perform(popupRoot.panel.cursorListener, "copy")
                    else if (t === "K") popupRoot.panel.perform(popupRoot.panel.cursorListener, "kill")
                    else if (t === "i" && popupRoot.panel.cursorListener)
                        popupRoot.panel.toggleDetail(popupRoot.panel.cursorListener.key)
                    else if (t === "/" || /^[0-9]$/.test(t)) searchLoader.takeKey(t)
                }

                ColumnLayout {
                    id: layout
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.top: parent.top
                    height: listSlot.visible
                        ? parent.height
                        : Math.min(parent.height, layout.implicitHeight)
                    spacing: Style.space(12)

                    PanelHero {
                        Layout.fillWidth: true
                        title: "Ports"
                        meta: popupRoot.panel.heroMeta()
                        foreground: popupRoot.panel.ink
                        fontFamily: popupRoot.panel.fontFamily

                        iconComponent: Text {
                            textFormat: Text.PlainText
                            text: popupRoot.panel.glyphs.radar
                            color: popupRoot.panel.alerting ? popupRoot.panel.urgent : popupRoot.panel.ink
                            font.family: popupRoot.panel.fontFamily
                            font.pixelSize: Style.font.display
                            Behavior on color { ColorAnimation { duration: Style.duration(240) } }
                        }

                        trailingControl: Row {
                            spacing: Style.space(8)

                            PanelActionButton {
                                anchors.verticalCenter: parent.verticalCenter
                                iconText: popupRoot.panel.glyphs.doctor
                                tooltipText: "Open in Port Doctor"
                                foreground: popupRoot.panel.dim
                                hoverColor: popupRoot.panel.ink
                                fontFamily: popupRoot.panel.fontFamily
                                onClicked: popupRoot.panel.openPortDoctor("")
                            }

                            Text {
                                textFormat: Text.PlainText
                                anchors.verticalCenter: parent.verticalCenter
                                text: popupRoot.panel.scanned ? String(popupRoot.panel.shown.length) : ""
                                color: popupRoot.panel.ink
                                font.family: popupRoot.panel.fontFamily
                                font.pixelSize: Style.font.displayLarge
                                font.bold: true
                            }
                        }
                    }

                    // Editable filter field built ONLY while popup is open (Wayland clipboard privacy).
                    Loader {
                        id: searchLoader
                        readonly property TextField field: item as TextField
                        readonly property bool typing: !!field && field.activeFocus
                        property real fieldHeight: 0
                        visible: active || fieldHeight > 0
                        Layout.fillWidth: true
                        Layout.preferredHeight: field ? field.implicitHeight : fieldHeight
                        active: popupRoot.panel.opened
                        onLoaded: fieldHeight = field.implicitHeight

                        function takeKey(t) {
                            if (!field) return
                            field.forceActiveFocus()
                            if (t !== "/") field.insert(field.cursorPosition, t)
                        }

                        function clear() {
                            if (!field || field.text === "") return false
                            field.text = ""
                            return true
                        }

                        function leaveOn(event) {
                            if (!field) return
                            if (event.key === Qt.Key_Escape) field.text = ""
                            else if (event.key !== Qt.Key_Down && event.key !== Qt.Key_Return) return
                            keyCatcher.forceActiveFocus()
                            if (event.key !== Qt.Key_Escape) popupRoot.panel.moveCursor(1)
                            event.accepted = true
                        }

                        sourceComponent: Component {
                            TextField {
                                placeholderText: "Filter by port, name, project or image"
                                foreground: popupRoot.panel.ink
                                font.family: popupRoot.panel.fontFamily
                                Component.onCompleted: text = popupRoot.panel.query
                                onTextChanged: popupRoot.panel.query = text
                                Keys.onPressed: function(event) { searchLoader.leaveOn(event) }
                            }
                        }
                    }

                    // Compact quick-filter chips (All / LAN / VPN / Containers); wraps cleanly on narrow widgets.
                    Flow {
                        id: scopeChips
                        visible: popupRoot.showScopeChips
                        Layout.fillWidth: true
                        spacing: Style.space(6)

                        Repeater {
                            model: [
                                { id: "all", label: "All", count: popupRoot.panel ? popupRoot.panel.shown.length : 0, show: true },
                                { id: "network", label: "LAN", count: popupRoot.panel ? popupRoot.panel.networkCount : 0, show: popupRoot.panel && popupRoot.panel.networkCount > 0 },
                                { id: "overlay", label: "VPN", count: popupRoot.panel ? popupRoot.panel.vpnCount : 0, show: popupRoot.panel && popupRoot.panel.vpnCount > 0 },
                                { id: "container", label: "Containers", count: popupRoot.panel ? popupRoot.panel.containerCount : 0, show: popupRoot.panel && popupRoot.panel.containerCount > 0 }
                            ]

                            BorderSurface {
                                id: chip
                                required property var modelData
                                visible: modelData.show
                                readonly property bool active: popupRoot.panel.scopeFilter === modelData.id
                                implicitWidth: chipLabel.implicitWidth + Style.space(14)
                                implicitHeight: Style.space(22)
                                radius: Style.cornerRadius
                                color: active
                                    ? Util.alpha(modelData.id === "network" ? popupRoot.panel.urgent : popupRoot.panel.ink, 0.16)
                                    : (chipMouse.containsMouse ? Util.alpha(popupRoot.panel.ink, 0.08) : "transparent")
                                borderSpec: Border.flat(
                                    active
                                        ? (modelData.id === "network" ? popupRoot.panel.urgent : popupRoot.panel.ink)
                                        : Util.alpha(popupRoot.panel.ink, 0.25),
                                    1)

                                Text {
                                    id: chipLabel
                                    textFormat: Text.PlainText
                                    anchors.centerIn: parent
                                    text: chip.modelData.label + " " + chip.modelData.count
                                    color: chip.active
                                        ? (chip.modelData.id === "network" ? popupRoot.panel.urgent : popupRoot.panel.ink)
                                        : popupRoot.panel.dim
                                    font.family: popupRoot.panel.fontFamily
                                    font.pixelSize: Style.font.caption
                                    font.bold: chip.active
                                }

                                MouseArea {
                                    id: chipMouse
                                    anchors.fill: parent
                                    hoverEnabled: true
                                    cursorShape: Qt.PointingHandCursor
                                    onClicked: popupRoot.panel.scopeFilter = chip.modelData.id
                                }
                            }
                        }
                    }

                    BorderSurface {
                        visible: popupRoot.panel.scanError !== ""
                        Layout.fillWidth: true
                        implicitHeight: errorText.implicitHeight + Style.spacing.xl * 2
                        Layout.preferredHeight: implicitHeight
                        color: Util.alpha(popupRoot.panel.urgent, 0.10)
                        borderSpec: Border.flat(Util.alpha(popupRoot.panel.urgent, 0.35), 1)
                        radius: Style.cornerRadius

                        Text {
                            textFormat: Text.PlainText
                            id: errorText
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.verticalCenter: parent.verticalCenter
                            anchors.leftMargin: Style.space(12)
                            anchors.rightMargin: Style.space(12)
                            text: popupRoot.panel.scanError
                            color: popupRoot.panel.ink
                            font.family: popupRoot.panel.fontFamily
                            font.pixelSize: Style.font.caption
                            wrapMode: Text.WrapAtWordBoundaryOrAnywhere
                        }
                    }

                    Text {
                        textFormat: Text.PlainText
                        Layout.fillWidth: true
                        visible: text !== ""
                        text: popupRoot.panel.statusLine
                        color: popupRoot.panel.notice !== "" && popupRoot.panel.noticeIsError
                            ? popupRoot.panel.urgent : popupRoot.panel.dim
                        font.family: popupRoot.panel.fontFamily
                        font.pixelSize: Style.font.caption
                        wrapMode: Text.WrapAtWordBoundaryOrAnywhere
                    }

                    Text {
                        textFormat: Text.PlainText
                        Layout.fillWidth: true
                        visible: popupRoot.panel.scanError === "" && popupRoot.panel.ordered.length === 0
                        topPadding: Style.space(8)
                        bottomPadding: Style.space(8)
                        horizontalAlignment: Text.AlignHCenter
                        text: !popupRoot.panel.scanned
                            ? "Scanning…"
                            : (popupRoot.panel.query.trim() !== ""
                              ? "Nothing matches “" + popupRoot.panel.query.trim() + "”."
                              : (popupRoot.panel.scopeFilter !== "all"
                                ? "No listeners match this filter."
                                : (popupRoot.panel.listeners.length > 0
                                  ? "Everything listening is hidden by your settings."
                                  : "Nothing is listening.")))
                        color: popupRoot.panel.dim
                        font.family: popupRoot.panel.fontFamily
                        font.pixelSize: Style.font.body
                        wrapMode: Text.WordWrap
                    }

                    // Virtualized ListView container: adapts smoothly when resized shorter or taller.
                    Item {
                        id: listSlot
                        visible: popupRoot.panel.flatRows.length > 0
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        Layout.minimumHeight: Style.space(44)
                        Layout.preferredHeight: flick.naturalHeight

                        ListView {
                            id: flick
                            visible: listSlot.visible
                            anchors.top: parent.top
                            anchors.bottom: parent.bottom
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.rightMargin: flick.scrollbarInset
                            readonly property int sectionGroupCount:
                                (popupRoot.panel.yours.length > 0 ? 1 : 0)
                                + (popupRoot.panel.containers.length > 0 ? 1 : 0)
                                + (popupRoot.panel.others.length > 0 ? 1 : 0)
                            readonly property real estimatedHeight:
                                popupRoot.panel.flatRows.length * Style.space(44)
                                + sectionGroupCount * Style.space(34)
                            readonly property real naturalHeight: listSlot.visible
                                ? Math.min(Style.space(430), Math.max(Style.space(44), contentHeight > 0 ? contentHeight : estimatedHeight))
                                : 0
                            readonly property bool hasScrollbar: contentHeight > height + 1
                            readonly property real scrollbarInset: hasScrollbar
                                ? Math.max(Style.space(10), listScrollBar.width + Style.space(6))
                                : 0
                            clip: true
                            spacing: Style.space(4)
                            cacheBuffer: Style.space(160)
                            reuseItems: true
                            boundsBehavior: Flickable.StopAtBounds
                            flickableDirection: Flickable.VerticalFlick
                            interactive: hasScrollbar
                            ScrollBar.vertical: listScrollBar

                            model: popupRoot.panel.flatRows

                            section.property: "sectionTitle"
                            section.criteria: ViewSection.FullString
                            section.delegate: SectionHeadDelegate {}

                            delegate: ListenerRow {
                                required property var modelData
                                width: ListView.view ? ListView.view.width : 0
                                listener: modelData.listener
                            }
                        }

                        // Dedicated scrollbar gutter beside ListView (auto-mirrors cleanly under RTL).
                        ScrollBar {
                            id: listScrollBar
                            anchors.top: parent.top
                            anchors.bottom: parent.bottom
                            anchors.right: parent.right
                            policy: flick.hasScrollbar ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff
                            minimumSize: Math.min(1.0, Style.space(24) / Math.max(1, flick.height))
                            implicitWidth: Style.space(6)
                            padding: 0
                            topPadding: 0
                            bottomPadding: 0
                            leftPadding: 0
                            rightPadding: 0
                            background: Item {}
                            contentItem: Rectangle {
                                implicitWidth: Style.space(4)
                                implicitHeight: Style.space(24)
                                radius: Style.themeMode === "plasma" ? width / 2 : 0
                                visible: flick.hasScrollbar && listScrollBar.size < 1.0
                                color: listScrollBar.pressed
                                    ? Util.alpha(popupRoot.panel.ink, 0.55)
                                    : (listScrollBar.hovered
                                        ? Util.alpha(popupRoot.panel.ink, 0.38)
                                        : Util.alpha(popupRoot.panel.ink, 0.24))
                            }
                        }

                        // Soft bottom fade hints that more rows lie below and hides clipped top slivers.
                        Rectangle {
                            anchors.left: flick.left
                            anchors.right: flick.right
                            anchors.bottom: flick.bottom
                            height: Style.space(10)
                            visible: flick.hasScrollbar && !flick.atYEnd
                            z: 2
                            gradient: Gradient {
                                GradientStop { position: 0.0; color: "transparent" }
                                GradientStop { position: 1.0; color: Commons.Color.popups.background }
                            }
                        }
                    }

                    Text {
                        id: footerText
                        textFormat: Text.PlainText
                        Layout.fillWidth: true
                        visible: popupRoot.panel.ordered.length > 0
                        horizontalAlignment: Text.AlignHCenter
                        text: "↵ open   c copy   x stop   K kill   i info   / filter   r refresh"
                        color: popupRoot.panel.dim
                        font.family: popupRoot.panel.fontFamily
                        font.pixelSize: Style.font.caption
                        wrapMode: Text.WordWrap
                    }
                }

                ConfirmDialog {
                    id: confirm
                    anchors.fill: parent
                    z: 10
                    background: Commons.Color.popups.background
                    foreground: popupRoot.panel.ink
                    selectedText: Commons.Color.accent
                    fontFamily: popupRoot.panel.fontFamily
                    onCanceled: popupRoot.panel.cancelPending()
                    onConfirmed: popupRoot.panel.runPending()
                }
            }
        }
    }

    component SectionHeadDelegate: Column {
        id: secHead
        required property string section
        width: ListView.view ? ListView.view.width : 0
        spacing: Style.space(4)
        topPadding: Style.space(4)
        bottomPadding: Style.space(2)

        readonly property int sectionCount: {
            if (!popupRoot.panel) return 0
            if (section === "YOUR PROCESSES") return popupRoot.panel.yours.length
            if (section === "CONTAINERS") return popupRoot.panel.containers.length
            return popupRoot.panel.others.length
        }

        PanelSeparator { foreground: popupRoot.panel.ink }

        Item { width: 1; height: Style.space(4) }

        Item {
            width: parent.width
            implicitHeight: Math.max(headLabel.implicitHeight, headValue.implicitHeight)

            PanelSectionHeader {
                id: headLabel
                anchors.left: parent.left
                anchors.right: headValue.left
                anchors.rightMargin: Style.space(8)
                anchors.verticalCenter: parent.verticalCenter
                elide: Text.ElideRight
                text: secHead.section
                foreground: popupRoot.panel.ink
                fontFamily: popupRoot.panel.fontFamily
            }

            Text {
                textFormat: Text.PlainText
                id: headValue
                anchors.right: parent.right
                anchors.rightMargin: Style.space(6)
                anchors.verticalCenter: parent.verticalCenter
                text: String(secHead.sectionCount)
                color: popupRoot.panel.dim
                font.family: popupRoot.panel.fontFamily
                font.pixelSize: Style.font.caption
                font.bold: true
            }
        }
    }

    component ListenerRow: CursorSurface {
        id: row
        property var listener: null
        property int buttonsHovered: 0

        readonly property var owner: listener ? listener.owner : ({})
        readonly property bool guessed: owner.kind === "unknown"
        readonly property bool busy: !!listener && popupRoot.panel.busyKey === listener.key
        readonly property bool expanded: !!listener && popupRoot.panel.expandedKey === listener.key

        implicitHeight: mainRow.height + (expanded ? drawer.implicitHeight : 0)
        hasCursor: !!listener && popupRoot.panel.cursorActive && popupRoot.panel.cursorKey === listener.key
        foreground: popupRoot.panel.ink
        opacity: busy ? 0.45 : 1

        ListView.onReused: {
            buttonsHovered = 0
        }

        onHasCursorChanged: if (hasCursor) popupRoot.panel.reveal(row)

        Item {
            id: mainRow
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            height: Math.max(Style.space(40), texts.implicitHeight + Style.space(12))

            MouseArea {
                id: rowMouse
                anchors.fill: parent
                hoverEnabled: true
                cursorShape: popupRoot.panel.has(row.listener, "open") ? Qt.PointingHandCursor : Qt.ArrowCursor
                onEntered: if (row.listener) popupRoot.panel.pointAt(row.listener.key)
                onClicked: popupRoot.panel.perform(row.listener, "open")
            }

            Rectangle {
                id: reachDot
                width: Style.space(6)
                height: width
                radius: width / 2
                anchors.left: parent.left
                anchors.leftMargin: Style.space(8)
                anchors.verticalCenter: parent.verticalCenter
                color: !row.listener || row.listener.scope === "local"
                    ? "transparent"
                    : (row.listener.scope === "network" ? popupRoot.panel.urgent : Util.alpha(popupRoot.panel.ink, 0.5))
            }

            Text {
                textFormat: Text.PlainText
                id: portText
                anchors.left: reachDot.right
                anchors.leftMargin: Style.space(8)
                anchors.verticalCenter: parent.verticalCenter
                width: Math.max(Style.space(52), implicitWidth)
                text: row.listener ? ":" + row.listener.port : ""
                color: popupRoot.panel.ink
                font.family: popupRoot.panel.fontFamily
                font.pixelSize: Style.font.body
                font.bold: true
            }

            Column {
                id: texts
                anchors.left: portText.right
                anchors.leftMargin: Style.space(6)
                anchors.right: trailing.left
                anchors.rightMargin: trailing.width > 0 ? Style.space(8) : Style.space(6)
                anchors.verticalCenter: parent.verticalCenter
                spacing: Style.space(2)

                Text {
                    textFormat: Text.PlainText
                    width: parent.width
                    text: row.listener ? popupRoot.panel.title(row.listener) : ""
                    color: row.guessed ? popupRoot.panel.dim : popupRoot.panel.ink
                    font.family: popupRoot.panel.fontFamily
                    font.pixelSize: Style.font.body
                    font.bold: !row.guessed
                    elide: Text.ElideRight
                }

                Text {
                    textFormat: Text.PlainText
                    width: parent.width
                    visible: text !== ""
                    text: row.listener ? popupRoot.panel.meta(row.listener) : ""
                    color: popupRoot.panel.dim
                    font.family: popupRoot.panel.fontFamily
                    font.pixelSize: Style.font.caption
                    elide: Text.ElideMiddle
                }
            }

            Item {
                id: trailing
                anchors.right: parent.right
                anchors.rightMargin: Style.space(6)
                anchors.verticalCenter: parent.verticalCenter
                readonly property bool showActions: row.hasCursor && !row.busy
                readonly property bool showReach: !row.hasCursor && reachBadge.text !== ""
                width: showActions
                    ? actionsRow.implicitWidth
                    : (showReach ? (reachBadge.implicitWidth + Style.space(4)) : 0)
                height: Style.space(24)

                Text {
                    id: reachBadge
                    textFormat: Text.PlainText
                    anchors.right: parent.right
                    anchors.rightMargin: Style.space(2)
                    anchors.verticalCenter: parent.verticalCenter
                    visible: trailing.showReach
                    text: row.listener ? popupRoot.panel.reachTag(row.listener.scope) : ""
                    color: row.listener && row.listener.scope === "network" ? popupRoot.panel.urgent : popupRoot.panel.dim
                    font.family: popupRoot.panel.fontFamily
                    font.pixelSize: Style.font.caption
                    font.bold: true
                    font.letterSpacing: 1.2
                }

                Row {
                    id: actionsRow
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: Style.space(2)
                    visible: trailing.showActions

                    Repeater {
                        model: row.listener ? row.listener.actions : []

                        PanelActionButton {
                            required property string modelData
                            iconText: popupRoot.panel.glyphs[modelData] || ""
                            tooltipText: popupRoot.panel.actionLabel(row.listener, modelData)
                            foreground: popupRoot.panel.ink
                            hoverColor: modelData === "open" || modelData === "copy" ? popupRoot.panel.ink : popupRoot.panel.urgent
                            fontFamily: popupRoot.panel.fontFamily
                            onClicked: popupRoot.panel.perform(row.listener, modelData)
                            onHovered: function(isHovered) {
                                row.buttonsHovered = Math.max(0, row.buttonsHovered + (isHovered ? 1 : -1))
                            }
                        }
                    }

                    PanelActionButton {
                        iconText: popupRoot.panel.glyphs.info
                        tooltipText: "Toggle details (i)"
                        foreground: row.expanded ? popupRoot.panel.ink : popupRoot.panel.dim
                        hoverColor: popupRoot.panel.ink
                        fontFamily: popupRoot.panel.fontFamily
                        onClicked: if (row.listener) popupRoot.panel.toggleDetail(row.listener.key)
                        onHovered: function(isHovered) {
                            row.buttonsHovered = Math.max(0, row.buttonsHovered + (isHovered ? 1 : -1))
                        }
                    }
                }
            }

            PanelToolTip {
                visible: rowMouse.containsMouse && row.buttonsHovered === 0 && !row.expanded
                text: row.listener ? popupRoot.panel.detail(row.listener) : ""
                fontFamily: popupRoot.panel.fontFamily
                maxWidth: Math.max(Style.space(220), popupRoot.width - Style.space(28))
            }
        }

        // Inline expandable detail drawer with copyable info & quick controls.
        Item {
            id: drawer
            visible: row.expanded
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: mainRow.bottom
            implicitHeight: row.expanded ? (drawerCol.implicitHeight + Style.space(14)) : 0

            Rectangle {
                anchors.fill: parent
                anchors.leftMargin: Style.space(8)
                anchors.rightMargin: Style.space(8)
                anchors.bottomMargin: Style.space(6)
                radius: Style.cornerRadius
                color: Util.alpha(popupRoot.panel.ink, 0.05)
                border.width: 1
                border.color: Util.alpha(popupRoot.panel.ink, 0.14)

                Column {
                    id: drawerCol
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.top: parent.top
                    anchors.margins: Style.space(8)
                    spacing: Style.space(6)

                    Text {
                        textFormat: Text.PlainText
                        width: parent.width
                        text: row.listener ? popupRoot.panel.detail(row.listener) : ""
                        color: popupRoot.panel.dim
                        font.family: popupRoot.panel.fontFamily
                        font.pixelSize: Style.font.caption
                        wrapMode: Text.WrapAnywhere
                    }

                    Flow {
                        width: parent.width
                        spacing: Style.space(6)

                        DrawerChip {
                            visible: !!row.owner.command
                            label: "Copy cmd"
                            onTriggered: popupRoot.panel.copyText(row.owner.command, "command")
                        }
                        DrawerChip {
                            visible: !!row.owner.unit && row.owner.unitScope === "user"
                            label: "Stop unit"
                            destructive: true
                            onTriggered: popupRoot.panel.stopUserService(row.listener)
                        }
                        DrawerChip {
                            visible: !!row.listener
                            label: "Ignore :" + (row.listener ? row.listener.port : "")
                            onTriggered: if (row.listener) popupRoot.panel.ignorePort(row.listener.port)
                        }
                        DrawerChip {
                            visible: !!row.listener && popupRoot.panel.title(row.listener) !== "Unknown"
                            label: "Hide"
                            onTriggered: if (row.listener) popupRoot.panel.hideName(popupRoot.panel.title(row.listener).replace(/\?$/, ""))
                        }
                        DrawerChip {
                            visible: !!row.listener
                            label: "Port Doctor"
                            onTriggered: if (row.listener) popupRoot.panel.openPortDoctor(String(row.listener.port))
                        }
                    }
                }
            }
        }
    }

    component DrawerChip: BorderSurface {
        id: dchip
        property string label: ""
        property bool destructive: false
        signal triggered()

        implicitWidth: Math.min(parent ? parent.width : dchipText.implicitWidth + Style.space(12), dchipText.implicitWidth + Style.space(12))
        implicitHeight: Style.space(22)
        radius: Style.cornerRadius
        color: dchipMouse.containsMouse
            ? Util.alpha(destructive ? popupRoot.panel.urgent : popupRoot.panel.ink, 0.14)
            : "transparent"
        borderSpec: Border.flat(
            Util.alpha(destructive ? popupRoot.panel.urgent : popupRoot.panel.ink, 0.30), 1)

        Text {
            id: dchipText
            textFormat: Text.PlainText
            anchors.centerIn: parent
            width: Math.min(implicitWidth, Math.max(0, dchip.width - Style.space(12)))
            horizontalAlignment: Text.AlignHCenter
            elide: Text.ElideRight
            text: dchip.label
            color: dchip.destructive ? popupRoot.panel.urgent : popupRoot.panel.ink
            font.family: popupRoot.panel.fontFamily
            font.pixelSize: Style.font.caption
        }

        MouseArea {
            id: dchipMouse
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: dchip.triggered()
        }
    }
}
