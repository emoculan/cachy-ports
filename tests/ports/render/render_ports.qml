import QtQuick
import "../../../src/ports/package/contents/ui" as Ports

// Offscreen render harness for the Ports popup (CachyPanel + CachyPopup).
// Driven by tests/ports/render/render_ports.py; no Plasma host is needed.
// Each state is applied through the functions below so the renderer can
// reset the panel between screenshots without closing the window.
Window {
    id: win
    objectName: "portsRenderWindow"
    visible: true
    property real forcedWidth: 0
    property real forcedHeight: 0
    width: forcedWidth > 0 ? forcedWidth : popup.implicitWidth
    // CachyPopup itself caps cardHeight at 680 px unless host resizes it.
    height: forcedHeight > 0 ? forcedHeight : popup.implicitHeight
    color: "transparent"

    readonly property var defaultConfig: ({
        refreshIntervalSec: 5,
        iconAlert: "Network",
        ignoredPorts: "53,631,5353",
        hiddenNames: "",
        showSystem: true,
        showGuesses: true,
        includeDocker: true,
        includeUdp: false,
        confirmActions: true
    })

    property var detachedCalls: []

    // Stand-in for PlasmoidItem.expanded.
    QtObject {
        id: host
        property bool expanded: true
    }

    Ports.CachyPanel {
        id: panel
        autoEnvProbe: false
        autoScan: false
        envReady: false
        home: "/home/test"
        expandedHost: host
        // Open/copy would launch xdg-open/wl-copy; a render must never do that.
        execDetachedOverride: function(argv) { win.detachedCalls.push(String(argv)) }
    }

    Ports.CachyPopup {
        id: popup
        x: 0
        y: 0
        width: win.width
        height: win.height
        panel: panel
    }

    // ------------------------------------------------------------ driving API

    function resetState() {
        win.forcedWidth = 0
        win.forcedHeight = 0
        var confirm = panel.confirmDialog
        if (confirm) confirm.opened = false
        panel.pending = null
        panel.busyKey = ""
        panel.notice = ""
        panel.noticeIsError = false
        panel.doneText = ""
        panel.actionAbort = ""
        panel.scanAbort = ""
        panel.warnings = []
        panel.scanError = ""
        panel.listeners = []
        panel.listenersText = ""
        panel.scanned = false
        panel.scannedAt = 0
        panel.query = ""
        if (panel.searchField) panel.searchField.text = ""
        panel.cursorActive = false
        panel.cursorKey = ""
        panel.cursorFromKeyboard = false
        panel.config = defaultConfig
        if (panel.listFlick) panel.listFlick.contentY = 0
        detachedCalls = []
    }

    function loadPayload(jsonText) {
        panel.applyScan(jsonText)
    }

    function hideAll() {
        panel.config = Object.assign({}, defaultConfig, {
            hiddenNames: "node,python3,db,ssh,tailscale"
        })
    }

    function setQuery(text) {
        panel.query = text
        if (panel.searchField) panel.searchField.text = text
    }

    function setViewport(w, h) {
        win.forcedWidth = w
        win.forcedHeight = h
    }

    function moveCursor(dy) {
        panel.moveCursor(dy)
    }

    function openConfirm(port, action) {
        if (!panel.confirmDialog) return false
        var rows = panel.ordered
        for (var i = 0; i < rows.length; i++) {
            if (Number(rows[i].port) === Number(port)) {
                panel.perform(rows[i], action)
                return panel.confirmDialog.opened === true
            }
        }
        return false
    }

    // ------------------------------------------------------- introspection API

    function collectTexts(item, out, visibleOnly) {
        var kids = item.children || []
        for (var i = 0; i < kids.length; i++) {
            var c = kids[i]
            if (typeof c.text === "string" && c.font !== undefined) {
                if (!visibleOnly || effectiveVisible(c)) out.push(c)
            }
            if (c.children) collectTexts(c, out, visibleOnly)
        }
    }

    function effectiveVisible(item) {
        var node = item
        while (node) {
            if (node.visible === false) return false
            node = node.parent
        }
        return true
    }

    function findText(item, value) {
        var items = []
        collectTexts(item, items, false)
        for (var i = 0; i < items.length; i++)
            if (items[i].text === value) return items[i]
        return null
    }

    function collectRows(item, out) {
        var kids = item.children || []
        for (var i = 0; i < kids.length; i++) {
            var c = kids[i]
            if (c.hasCursor !== undefined && c.listener !== undefined && c.buttonsHovered !== undefined)
                out.push(c)
            if (c.children) collectRows(c, out)
        }
    }

    function actionButtons(row) {
        var out = []
        function walk(item) {
            var kids = item.children || []
            for (var i = 0; i < kids.length; i++) {
                var c = kids[i]
                if (c.iconText !== undefined && c.tooltipText !== undefined) out.push(c)
                if (c.children) walk(c)
            }
        }
        walk(row)
        return out
    }

    function reportJson() {
        var visibleTexts = []
        collectTexts(popup, visibleTexts, true)
        var rows = []
        collectRows(popup, rows)
        var errorItem = findText(popup, "Scan exploded <b>here</b>")
        var confirm = panel.confirmDialog
        var firstRow = rows.length > 0 ? rows[0] : null
        var firstButtons = firstRow ? actionButtons(firstRow) : []
        var out = {
            popupImplicitWidth: popup.implicitWidth,
            popupImplicitHeight: popup.implicitHeight,
            popupHeight: popup.height,
            windowWidth: win.width,
            windowHeight: win.height,
            cardHeight: popup.cardHeight,
            flickVisible: panel.listFlick ? panel.listFlick.visible : false,
            flickHeight: panel.listFlick ? panel.listFlick.height : -1,
            flickInteractive: panel.listFlick ? panel.listFlick.interactive : false,
            flickHasScrollbar: panel.listFlick ? panel.listFlick.hasScrollbar : false,
            flickScrollbarInset: panel.listFlick ? panel.listFlick.scrollbarInset : 0,
            orderedCount: panel.ordered.length,
            listenerCount: panel.listeners.length,
            shownCount: panel.shown.length,
            rowsRendered: rows.length,
            scanned: panel.scanned,
            scanError: panel.scanError,
            query: panel.query,
            searchFieldText: panel.searchField ? panel.searchField.text : "",
            cursorActive: panel.cursorActive,
            cursorIndex: panel.cursorIndex,
            cursorPort: panel.cursorListener ? panel.cursorListener.port : -1,
            cursorKey: panel.cursorKey,
            cursorRowHasCursor: firstRow ? firstRow.hasCursor === true : false,
            cursorRowButtonCount: firstButtons.length,
            cursorRowButtonIcons: firstButtons.map(function(b) { return b.iconText }),
            cursorRowButtonTooltips: firstButtons.map(function(b) { return b.tooltipText }),
            glyphs: panel.glyphs,
            confirmOpened: confirm ? confirm.opened === true : false,
            confirmVisible: confirm ? confirm.visible === true : false,
            confirmSelectedIndex: confirm ? confirm.selectedIndex : -1,
            confirmMessage: confirm ? confirm.message : "",
            confirmConfirmText: confirm ? confirm.confirmText : "",
            confirmCancelText: confirm ? confirm.cancelText : "",
            errorText: errorItem ? errorItem.text : "",
            errorTextFormat: errorItem ? errorItem.textFormat : -1,
            errorPlainText: errorItem ? errorItem.textFormat === Text.PlainText : false,
            errorVisible: errorItem ? effectiveVisible(errorItem) : false,
            heroMeta: panel.heroMeta(),
            texts: visibleTexts.map(function(t) { return t.text })
        }
        return JSON.stringify(out)
    }
}
