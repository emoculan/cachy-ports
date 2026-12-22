import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtTest
import "../../../src/ports/package/contents/ui" as Ports

TestCase {
    id: testCase
    name: "PopupAndIcon"
    when: windowShown
    width: 700
    height: 800

    readonly property string wrapperPath: localPath("../../../target/release/cachy-ports")
    readonly property string fixedScript: localPath("../fixtures/ports_fixed.py")
    readonly property string echoScript: localPath("../fixtures/ports_echo.py")

    function localPath(relative) {
        return decodeURIComponent(String(Qt.resolvedUrl(relative)).replace(/^file:\/\//, ""))
    }

    Component { id: panelComp; Ports.CachyPanel {} }
    Component { id: popupComp; Ports.CachyPopup {} }
    Component { id: iconComp; Ports.CachyIconButton {} }

    function defaultConfig() {
        return {
            refreshIntervalSec: 5, iconAlert: "Network", ignoredPorts: "53,631,5353",
            hiddenNames: "", showSystem: true, showGuesses: true,
            includeDocker: true, includeUdp: false, confirmActions: true
        }
    }

    function makePanel(props) {
        var base = {
            autoEnvProbe: false, autoScan: false, envReady: false,
            wrapperPath: wrapperPath, portsScript: fixedScript
        }
        if (props) for (var k in props) base[k] = props[k]
        var p = createTemporaryObject(panelComp, testCase, base)
        verify(p !== null)
        return p
    }

    function fakeHost(expanded, planar) {
        return Qt.createQmlObject(
            'import QtQuick; QtObject { property bool expanded: ' + (expanded ? "true" : "false")
            + '; property bool planar: ' + (planar ? "true" : "false") + ' }',
            testCase)
    }

    function fixturePayload() {
        return {
            scannedAt: 1700000000,
            warnings: [],
            listeners: [
                {
                    key: "tcp:22:pid:None", proto: "tcp", port: 22,
                    addresses: ["127.0.0.1"], interfaces: [], scope: "local",
                    url: "http://localhost:22", actions: ["open", "copy"],
                    owner: { kind: "unknown", guess: "SSH", guessFrom: "port" }
                },
                {
                    key: "tcp:3000:pid:101", proto: "tcp", port: 3000,
                    addresses: ["127.0.0.1"], interfaces: [], scope: "local",
                    url: "http://localhost:3000",
                    actions: ["open", "copy", "terminate", "kill"],
                    owner: { kind: "process", name: "node", pid: 101, owned: true,
                             verified: true, start: 1699900000, startedAt: 1699900000,
                             command: "node server.js", cwd: "/home/test/proj" }
                },
                {
                    key: "tcp:5432:container:" + "a".repeat(64), proto: "tcp", port: 5432,
                    addresses: ["0.0.0.0"], interfaces: [], scope: "network",
                    url: "http://localhost:5432", actions: ["open", "copy", "stop"],
                    owner: { kind: "container", name: "db", id: "a".repeat(64),
                             image: "postgres:16", project: "app", service: "db",
                             containerPort: 5432, startedAt: 1699800000 }
                },
                {
                    key: "tcp:8080:pid:102", proto: "tcp", port: 8080,
                    addresses: ["0.0.0.0", "::"], interfaces: [], scope: "network",
                    url: "http://localhost:8080",
                    actions: ["open", "copy", "terminate", "kill"],
                    owner: { kind: "process", name: "python3", pid: 102, owned: true,
                             verified: true, start: 1699900001, startedAt: 1699900001,
                             command: "python3 -m http.server 8080", cwd: "/" }
                },
                {
                    key: "tcp:41641:pid:None", proto: "tcp", port: 41641,
                    addresses: ["100.64.0.5"], interfaces: ["tailscale0"], scope: "overlay",
                    url: "http://localhost:41641", actions: ["open", "copy"],
                    owner: { kind: "unknown", guess: "Tailscale", guessFrom: "interface" }
                }
            ]
        }
    }

    function loadFixture(p, extraRows) {
        var payload = fixturePayload()
        if (extraRows) {
            for (var i = 0; i < extraRows; i++) {
                payload.listeners.push({
                    key: "tcp:" + (20000 + i) + ":pid:None", proto: "tcp",
                    port: 20000 + i, addresses: ["127.0.0.1"], interfaces: [],
                    scope: "local", url: "http://localhost:" + (20000 + i),
                    actions: ["open", "copy"],
                    owner: { kind: "unknown", guess: "Extra" + i, guessFrom: "port" }
                })
            }
        }
        p.applyScan(JSON.stringify(payload))
    }

    function openPopup(extra) {
        var p = makePanel(extra)
        loadFixture(p)
        p.home = "/home/test"
        var host = fakeHost(true)
        p.expandedHost = host
        var popup = createTemporaryObject(popupComp, testCase.parent, {
            panel: p, x: 0, y: 0, width: 520
        })
        verify(popup !== null)
        tryVerify(function() {
            return p.listFlick !== null && p.searchLoader !== null
                && p.confirmDialog !== null && p.keyCatcher !== null
                && p.listFlick.height >= 200
        })
        // Wait one frame for ColumnLayout / ListView delegate polish to finish.
        wait(20)
        // Plasma hides the AppletPopup when expanded turns false; mirror that
        // for the test item so closed popups stop receiving hover.
        popup.visible = Qt.binding(function() { return p.opened })
        return { p: p, host: host, popup: popup }
    }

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

    function textValues(visibleOnly) {
        var out = []
        var texts = []
        collectTexts(testCase.contentItem ? testCase.contentItem : testCase, texts, false)
        // The popup is a child of the TestCase's content item; collect from it
        // specifically when provided by callers instead.
        return out
    }

    function popupTexts(popup, visibleOnly) {
        var items = []
        collectTexts(popup, items, !!visibleOnly)
        return items.map(function(t) { return t.text })
    }

    function findTextItem(popup, value) {
        var items = []
        collectTexts(popup, items, false)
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

    function test_open_close_and_filter_field_privacy() {
        var p = makePanel()
        loadFixture(p)
        var host = fakeHost(false)
        p.expandedHost = host
        var popup = createTemporaryObject(popupComp, testCase.parent, { panel: p, x: 0, y: 0, width: 520, height: 620 })
        verify(popup !== null)
        tryVerify(function() { return p.listFlick !== null && p.searchLoader !== null })
        popup.visible = Qt.binding(function() { return p.opened })
        compare(p.searchLoader.active, false)
        compare(p.searchLoader.field, null)
        compare(p.searchField, null)

        host.expanded = true
        tryVerify(function() { return p.searchField !== null })
        compare(p.searchLoader.active, true)
        var field = p.searchField
        compare(field.placeholderText, "Filter by port, name, project or image")
        compare(field.text, "")
        compare(popup.horizontalInset === undefined, true)
        verify(p.searchLoader.height > 0)

        field.text = "8080"
        compare(p.query, "8080")
        compare(p.ordered.length, 1)
        compare(p.searchLoader.clear(), true)
        compare(field.text, "")
        compare(p.query, "")
        compare(p.searchLoader.clear(), false)

        p.searchLoader.takeKey("8")
        compare(field.text, "8")
        compare(p.query, "8")
        p.searchLoader.takeKey("/")
        compare(field.text, "8")

        p.query = "8080"
        field.text = "8080"
        host.expanded = false
        compare(p.query, "")
        tryVerify(function() { return p.searchLoader.field === null && p.searchLoader.active === false })
        compare(p.searchField, null)

        host.expanded = true
        tryVerify(function() { return p.searchField !== null })
        compare(p.searchField.text, "")
        verify(p.searchField !== field)
    }

    function test_hero_sections_rows_footer_and_visibility() {
        var t = openPopup()
        var p = t.p, popup = t.popup
        compare(popup.implicitWidth, 520)
        verify(popup.implicitHeight > 0 && popup.implicitHeight <= 680)

        var texts = popupTexts(popup, true)
        verify(texts.indexOf("Ports") !== -1)
        verify(texts.indexOf("2 ON THE NETWORK · 1 VPN ONLY") !== -1)
        verify(texts.indexOf("5") !== -1)
        verify(texts.indexOf("YOUR PROCESSES") !== -1)
        verify(texts.indexOf("CONTAINERS") !== -1)
        verify(texts.indexOf("SYSTEM") !== -1)
        verify(texts.indexOf("↵ open   c copy   x stop   K kill   i info   / filter   r refresh") !== -1)
        verify(texts.indexOf(":3000") !== -1)
        verify(texts.indexOf("node") !== -1)
        verify(texts.indexOf("~/proj  ·  PID 101") !== -1)
        verify(texts.indexOf(":8080") !== -1)
        verify(texts.indexOf("python3") !== -1)
        verify(texts.indexOf("LAN") !== -1)
        verify(texts.indexOf("VPN") !== -1)
        verify(texts.indexOf(":5432") !== -1)
        verify(texts.indexOf("db") !== -1)
        verify(texts.indexOf("app/db") !== -1)
        verify(texts.indexOf(":22") !== -1)
        verify(texts.indexOf("SSH?") !== -1)
        verify(texts.indexOf(":41641") !== -1)
        verify(texts.indexOf("Tailscale?") !== -1)
        verify(texts.indexOf("Scanning…") === -1)
        verify(texts.indexOf("Nothing is listening.") === -1)

        var rows = []
        collectRows(popup, rows)
        compare(rows.length, 5)
        compare(rows[0].listener.port, 3000)
        compare(rows[1].listener.port, 8080)
        compare(rows[2].listener.port, 5432)
        compare(rows[3].listener.port, 22)
        compare(rows[4].listener.port, 41641)

        // Filtering updates rows and section counts, hero count stays shown.length.
        p.query = "node"
        tryVerify(function() { return p.ordered.length === 1 })
        var rowsAfter = []
        collectRows(popup, rowsAfter)
        compare(rowsAfter.length, 1)
        compare(rowsAfter[0].listener.port, 3000)
        var filteredTexts = popupTexts(popup, true)
        verify(filteredTexts.indexOf("2 ON THE NETWORK · 1 VPN ONLY") !== -1)
        verify(filteredTexts.indexOf("5") !== -1)
        verify(filteredTexts.indexOf("1") !== -1)
        verify(filteredTexts.indexOf("CONTAINERS") === -1)
        p.query = "zzz"
        tryVerify(function() { return p.ordered.length === 0 })
        verify(popupTexts(popup, true).indexOf("Nothing matches “zzz”.") !== -1)
        verify(popupTexts(popup, true).indexOf("↵ open   c copy   x stop   K kill   i info   / filter   r refresh") === -1)
    }

    function test_empty_scanning_hidden_and_error_states() {
        // Initial (not scanned yet).
        var p = makePanel()
        var host = fakeHost(true)
        p.expandedHost = host
        var popup = createTemporaryObject(popupComp, testCase.parent, { panel: p, x: 0, y: 0, width: 520, height: 400 })
        tryVerify(function() { return p.keyCatcher !== null })
        var texts = popupTexts(popup, true)
        verify(texts.indexOf("SCANNING") !== -1)
        verify(texts.indexOf("Scanning…") !== -1)
        compare(p.heroMeta(), "Scanning")

        // Nothing listening.
        p.applyScan(JSON.stringify({ scannedAt: 1, warnings: [], listeners: [] }))
        tryVerify(function() { return popupTexts(popup, true).indexOf("Nothing is listening.") !== -1 })
        texts = popupTexts(popup, true)
        verify(texts.indexOf("NOTHING LISTENING") !== -1)
        verify(texts.indexOf("0") !== -1)

        // Everything hidden by settings.
        loadFixture(p)
        p.config = Object.assign(defaultConfig(), { hiddenNames: "node,python3,db,ssh,tailscale" })
        tryVerify(function() {
            return popupTexts(popup, true).indexOf("Everything listening is hidden by your settings.") !== -1
        })
        texts = popupTexts(popup, true)
        verify(texts.indexOf("ALL HIDDEN BY SETTINGS") !== -1)
        verify(texts.indexOf("Nothing is listening.") === -1)
        p.config = defaultConfig()

        // Error card replaces the empty text.
        p.applyScan(JSON.stringify({ error: "Scan exploded <b>here</b>" }))
        tryVerify(function() { return popupTexts(popup, true).indexOf("Scan exploded <b>here</b>") !== -1 })
        texts = popupTexts(popup, true)
        verify(texts.indexOf("Nothing is listening.") === -1)
        verify(texts.indexOf("Scanning…") === -1)
        var errorText = findTextItem(popup, "Scan exploded <b>here</b>")
        verify(errorText !== null)
        compare(errorText.textFormat, Text.PlainText)
        verify(effectiveVisible(errorText))
        verify(p.barTooltip().indexOf("Ports · Scan exploded") === 0)
    }

    function test_status_line_warning_notice_and_error_color() {
        var t = openPopup()
        var p = t.p, popup = t.popup
        compare(p.statusLine, "")
        p.applyScan(JSON.stringify({
            scannedAt: 1700000000, warnings: ["warn one", "warn two"],
            listeners: fixturePayload().listeners
        }))
        tryVerify(function() { return popupTexts(popup, true).indexOf("warn one") !== -1 })
        verify(popupTexts(popup, true).indexOf("warn two") === -1)
        var warnText = findTextItem(popup, "warn one")
        compare(String(warnText.color), String(p.dim))

        p.say("Copied http://localhost:3000", false)
        tryVerify(function() { return popupTexts(popup, true).indexOf("Copied http://localhost:3000") !== -1 })
        var noticeText = findTextItem(popup, "Copied http://localhost:3000")
        compare(String(noticeText.color), String(p.dim))

        p.say("That failed", true)
        tryVerify(function() { return popupTexts(popup, true).indexOf("That failed") !== -1 })
        var errNotice = findTextItem(popup, "That failed")
        compare(String(errNotice.color), String(p.urgent))
        compare(p.noticeIsError, true)

        p.say("", false)
        p.applyScan(JSON.stringify({ scannedAt: 1700000000, warnings: [], listeners: fixturePayload().listeners }))
        p.dockerHost = "tcp://192.0.2.1:2375"
        tryVerify(function() {
            return popupTexts(popup, true).indexOf("Docker skipped: DOCKER_HOST isn't a local socket") !== -1
        })
        compare(p.statusLine, p.dockerNote)
    }

    function test_hero_icon_alert_color() {
        var t = openPopup()
        var p = t.p, popup = t.popup
        var radar = findTextItem(popup, p.glyphs.radar)
        verify(radar !== null)
        compare(radar.textFormat, Text.PlainText)
        compare(String(radar.color), String(p.urgent))
        p.config = Object.assign(defaultConfig(), { iconAlert: "Never" })
        tryVerify(function() { return String(radar.color) === String(p.ink) })
        p.config = Object.assign(defaultConfig(), { iconAlert: "Network" })
        tryVerify(function() { return String(radar.color) === String(p.urgent) })
    }

    function test_card_metrics_and_colors() {
        var t = openPopup()
        var p = t.p, popup = t.popup
        var cards = []
        function walk(item) {
            if (item.borderSpec !== undefined && item.contentTopInset !== undefined) cards.push(item)
            var kids = item.children || []
            for (var i = 0; i < kids.length; i++) walk(kids[i])
        }
        walk(popup)
        verify(cards.length > 0)
        var card = cards[0]
        compare(card.padding, 14)
        compare(card.topPadding, 14)
        compare(card.contentTopInset, 16)
        compare(card.contentLeftInset, 16)
        compare(card.radius, 0)
        compare(card.color, "#101315")
        compare(card.border.width, 2)
        compare(card.borderSpec.widths, [2, 2, 2, 2])
        compare(card.borderSpec.color, "#cacccc")
        verify(p.keyCatcher.activeFocus, "key catcher holds the keyboard")
        // Layout column spans the card's content width with 12 px gaps.
        var layout = null
        var kids = p.keyCatcher.children || []
        for (var i = 0; i < kids.length; i++) {
            if (kids[i].spacing !== undefined && kids[i].width !== undefined) layout = kids[i]
        }
        verify(layout !== null)
        compare(layout.spacing, 12)
        compare(layout.width, 488)

        // With enough rows the list caps at 430 px and the card at 680 px.
        loadFixture(p, 30)
        tryVerify(function() { return p.ordered.length > 20 && Math.abs(p.listFlick.height - 430) < 0.5 })
        compare(p.listFlick.interactive, true)
        verify(popup.implicitHeight <= 680)
    }

    function test_compact_icon_glyph_alert_and_clicks() {
        var p = makePanel()
        loadFixture(p)
        var host = fakeHost(false)
        p.expandedHost = host
        var icon = createTemporaryObject(iconComp, testCase.parent, {
            panel: p, x: 10, y: 10, width: 27, height: 26
        })
        verify(icon !== null)
        compare(icon.implicitWidth, 27)
        compare(icon.alerting, true)
        var glyphs = []
        function walk(item) {
            var kids = item.children || []
            for (var i = 0; i < kids.length; i++) {
                if (typeof kids[i].text === "string") glyphs.push(kids[i])
                walk(kids[i])
            }
        }
        walk(icon)
        compare(glyphs.length, 1)
        compare(glyphs[0].text, String.fromCodePoint(0xF0437))
        compare(glyphs[0].textFormat, Text.PlainText)
        compare(String(glyphs[0].color), String(p.urgent))

        p.config = Object.assign(defaultConfig(), { iconAlert: "Never" })
        tryVerify(function() { return String(glyphs[0].color) === String(p.ink) })
        compare(icon.alerting, false)

        mouseClick(icon, 10, 10, Qt.LeftButton)
        compare(host.expanded, true)
        mouseClick(icon, 10, 10, Qt.LeftButton)
        compare(host.expanded, false)

        // Right click is left unhandled so Plasma opens the native applet menu (S13).
        p.envReady = true
        p.autoScan = false
        p.portsScript = echoScript
        p.scanned = false
        mouseClick(icon, 10, 10, Qt.RightButton)
        compare(host.expanded, false)
        wait(150)
        compare(p.scanned, false)

        // Middle click rescans without toggling the popup (S13).
        mouseClick(icon, 10, 10, Qt.MiddleButton)
        compare(host.expanded, false)
        tryVerify(function() { return p.scanned === true && p.warnings.length === 1 }, 4000)
        compare(JSON.parse(p.warnings[0]), ["scan", "--ignore=53,631,5353"])
    }

    function keyCatcherFocus(p) {
        if (p.keyCatcher) p.keyCatcher.forceActiveFocus()
    }

    function test_keyboard_cursor_confirm_and_filter() {
        var t = openPopup()
        var p = t.p, popup = t.popup, host = t.host
        var calls = []
        p.execDetachedOverride = function(argv) { calls.push(argv) }
        keyCatcherFocus(p)
        verify(p.keyCatcher.activeFocus)
        compare(p.cursorIndex, -1)

        keyClick(Qt.Key_Down)
        compare(p.cursorIndex, 0)
        compare(p.cursorKey, p.ordered[0].key)
        compare(p.cursorFromKeyboard, true)
        keyClick(Qt.Key_J)
        compare(p.cursorIndex, 1)
        keyClick(Qt.Key_K)
        compare(p.cursorIndex, 0)
        keyClick(Qt.Key_Up)
        compare(p.cursorIndex, 0)

        // The cursor row swaps the reach tag for its action buttons.
        var rows = []
        collectRows(popup, rows)
        compare(rows.length, 5)
        var rowNode = rows[0]
        compare(rowNode.hasCursor, true)
        var buttons = actionButtons(rowNode)
        compare(buttons.length, 5)
        compare(buttons[0].iconText, p.glyphs.open)
        compare(buttons[1].iconText, p.glyphs.copy)
        compare(buttons[2].iconText, p.glyphs.terminate)
        compare(buttons[3].iconText, p.glyphs.kill)
        compare(buttons[4].iconText, p.glyphs.info)
        compare(buttons[0].tooltipText, "Open http://localhost:3000")
        compare(buttons[1].tooltipText, "Copy http://localhost:3000")
        compare(buttons[2].tooltipText, "Terminate (SIGTERM)")
        compare(buttons[3].tooltipText, "Force kill (SIGKILL)")
        compare(buttons[4].tooltipText, "Toggle details (i)")
        // Pressing `i` toggles the inline detail drawer.
        p.keyCatcher.textKey("i", 0)
        compare(p.expandedKey, p.ordered[0].key)
        p.keyCatcher.textKey("i", 0)
        compare(p.expandedKey, "")
        buttons[1].clicked()
        compare(calls.length, 1)
        compare(calls[0], ["/usr/bin/wl-copy", "http://localhost:3000"])
        compare(p.notice, "Copied http://localhost:3000")

        // Delete on a container asks to stop it; Right/Tab toggle, Enter confirms.
        p.moveCursor(1)
        p.moveCursor(1)
        compare(p.cursorListener.port, 5432)
        keyClick(Qt.Key_Delete)
        compare(p.confirmDialog.opened, true)
        compare(p.confirmDialog.confirmText, "Stop")
        compare(p.confirmDialog.selectedIndex, 0)
        compare(p.confirmDialog.message, "Stop container db? It stops serving :5432.")
        keyClick(Qt.Key_Right)
        compare(p.confirmDialog.selectedIndex, 1)
        keyClick(Qt.Key_Tab)
        compare(p.confirmDialog.selectedIndex, 0)
        keyClick(Qt.Key_Right)
        compare(p.confirmDialog.selectedIndex, 1)
        keyClick(Qt.Key_Return)
        compare(p.confirmDialog.opened, false)
        compare(p.busyKey, p.ordered[2].key)
        tryVerify(function() { return p.notice === "Stopped db" && p.busyKey === "" }, 3000)

        // Esc cancels the dialog; Delete on a process asks to terminate; Shift+K kills.
        p.moveCursor(-2)
        compare(p.cursorListener.port, 3000)
        keyClick(Qt.Key_Delete)
        compare(p.confirmDialog.opened, true)
        compare(p.confirmDialog.confirmText, "Terminate")
        keyClick(Qt.Key_Escape)
        compare(p.confirmDialog.opened, false)
        compare(p.pending, null)
        compare(host.expanded, true)
        // QTest cannot type an uppercase letter directly; drive the signal the
        // way PanelKeyCatcher would for Shift+K (text "K").
        p.keyCatcher.textKey("K", 0)
        compare(p.confirmDialog.opened, true)
        compare(p.confirmDialog.confirmText, "Kill")
        keyClick(Qt.Key_Escape)
        compare(p.confirmDialog.opened, false)

        // Enter opens the cursor listener and closes the popup.
        keyClick(Qt.Key_Return)
        compare(calls.length, 2)
        compare(calls[1], ["/usr/bin/xdg-open", "http://localhost:3000"])
        compare(host.expanded, false)
        tryVerify(function() { return p.searchLoader.field === null })
        // Upstream clears the cursor state on open, not on close.
        compare(p.cursorActive, true)
        compare(p.cursorKey, p.ordered[0].key)

        // Reopen: cursor resets; c copies; a digit hands the keyboard to the
        // filter and keeps it; Esc clears the filter, the next Esc closes.
        host.expanded = true
        tryVerify(function() { return p.searchField !== null })
        compare(p.cursorActive, false)
        compare(p.cursorKey, "")
        keyCatcherFocus(p)
        keyClick(Qt.Key_Down)
        compare(p.cursorListener.port, 3000)
        keyClick(Qt.Key_C)
        compare(calls.length, 3)
        compare(calls[2], ["/usr/bin/wl-copy", "http://localhost:3000"])
        compare(p.notice, "Copied http://localhost:3000")
        compare(host.expanded, true)
        keyClick(Qt.Key_8)
        tryVerify(function() { return p.searchField !== null && p.searchField.text === "8" })
        compare(p.query, "8")
        tryVerify(function() { return p.searchLoader.typing === true })
        keyClick(Qt.Key_0)
        tryVerify(function() { return p.searchField.text === "80" })
        compare(p.query, "80")
        keyClick(Qt.Key_Escape)
        tryVerify(function() { return p.searchField !== null && p.searchField.text === "" })
        compare(p.query, "")
        verify(p.keyCatcher.activeFocus)
        compare(host.expanded, true)
        keyClick(Qt.Key_Escape)
        compare(host.expanded, false)

        // "/" focuses the filter without inserting; Down moves into the list;
        // Tab outside the dialog is a no-op in Plasma.
        host.expanded = true
        tryVerify(function() { return p.searchField !== null })
        keyCatcherFocus(p)
        keyClick(Qt.Key_Slash)
        tryVerify(function() { return p.searchLoader.typing === true })
        verify(p.searchLoader.field.activeFocus)
        compare(p.searchField.text, "")
        keyClick(Qt.Key_Down)
        tryVerify(function() { return p.keyCatcher.activeFocus })
        compare(p.cursorIndex, 0)
        keyClick(Qt.Key_Tab)
        compare(host.expanded, true)
    }

    function test_r_refreshes_and_tab_inside_confirm() {
        var t = openPopup({ envReady: true, portsScript: echoScript })
        var p = t.p, popup = t.popup, host = t.host
        keyCatcherFocus(p)
        p.applyScan(JSON.stringify({ scannedAt: 1700000000, warnings: [], listeners: fixturePayload().listeners }))
        p.scanned = false
        keyClick(Qt.Key_R)
        tryVerify(function() { return p.scanned === true && p.warnings.length === 1 }, 4000)
        compare(JSON.parse(p.warnings[0]), ["scan", "--ignore=53,631,5353"])

        // Wait for the initial scan started by opening (envReady true) to settle.
        tryVerify(function() { return p.warnings.length === 1 })
    }

    function test_hover_pointer_and_keyboard_reveal() {
        var t = openPopup()
        var p = t.p, popup = t.popup
        loadFixture(p, 30)
        tryVerify(function() { return p.ordered.length === 35 && Math.abs(p.listFlick.height - 430) < 0.5 })
        wait(50)
        var rows = []
        collectRows(popup, rows)
        // Virtualized ListView instantiates only visible rows + cacheBuffer, never all 35.
        verify(rows.length >= 4 && rows.length < 35, "expected virtualized delegate count, got " + rows.length)
        rows.sort(function(a, b) { return a.y - b.y })
        var row0 = rows[0]
        var pos = row0.mapToItem(popup, row0.width / 2, row0.height / 2)
        mouseMove(popup, pos.x, pos.y)
        tryVerify(function() { return p.cursorKey === row0.listener.key })
        compare(p.cursorFromKeyboard, false)
        compare(row0.hasCursor, true)
        compare(p.listFlick.contentY, 0)

        p.moveCursor(1)
        compare(p.cursorFromKeyboard, true)
        p.moveCursor(200)
        tryVerify(function() { return p.listFlick.contentY > 0 })
        verify(p.cursorListener !== null)
        compare(p.cursorListener.port, 20029)
        var yScrolled = p.listFlick.contentY
        verify(yScrolled > 0)

        p.listFlick.positionViewAtBeginning()
        wait(50)
        var yAtTop = p.listFlick.contentY
        rows = []
        collectRows(popup, rows)
        rows.sort(function(a, b) { return a.y - b.y })
        verify(rows.length >= 2)
        var row1 = rows[1]
        var pos1 = row1.mapToItem(popup, row1.width / 2, row1.height / 2)
        mouseMove(popup, pos1.x, pos1.y)
        tryVerify(function() { return p.cursorKey === row1.listener.key })
        compare(p.cursorFromKeyboard, false)
        compare(p.listFlick.contentY, yAtTop)
        compare(row1.hasCursor, true)
    }

    function test_responsive_widget_sizing_scrollbar_and_no_overflow() {
        // Move test pointer outside popup bounds so prior hover tests don't pre-select a row.
        mouseMove(testCase, 680, 780)
        var t = openPopup()
        var p = t.p, popup = t.popup
        loadFixture(p, 30)
        tryVerify(function() { return p.ordered.length === 35 && p.listFlick.hasScrollbar })
        wait(50)

        // Move cursor to first row (:3000, 5 action buttons) while scrollbar is visible.
        p.cursorActive = false
        p.cursorKey = ""
        p.moveCursor(1)
        tryVerify(function() { return p.cursorIndex === 0 })
        wait(50)

        verify(p.listFlick.scrollbarInset >= 10, "expected reserved scrollbar inset, got " + p.listFlick.scrollbarInset)
        var listSlot = p.listFlick.parent
        verify(p.listFlick.width <= listSlot.width - p.listFlick.scrollbarInset + 0.5,
               "ListView must stop before dedicated scrollbar gutter")
        var rows = []
        collectRows(popup, rows)
        rows.sort(function(a, b) { return a.y - b.y })
        verify(rows.length >= 2)

        var row0 = rows[0]
        var row1 = rows[1]
        compare(row0.hasCursor, true)
        compare(row1.hasCursor, false)
        verify(row0.width <= listSlot.width - p.listFlick.scrollbarInset + 0.5,
               "row must stop before scrollbar inset")

        // All 5 action buttons stay strictly inside row bounds and clear of the scrollbar.
        var buttons = actionButtons(row0)
        compare(buttons.length, 5)
        for (var i = 0; i < buttons.length; i++) {
            var leftPt = buttons[i].mapToItem(row0, 0, 0)
            var rightPt = buttons[i].mapToItem(row0, buttons[i].width, 0)
            verify(leftPt.x >= 0, "button " + i + " overflows left")
            verify(rightPt.x <= row0.width + 0.5, "button " + i + " overflows row right edge")
        }

        // Non-hovered row must not waste 118 px on hidden buttons; its text column is wider.
        var texts0 = findTextItem(row0, "node")
        var texts1 = findTextItem(row1, "python3")
        verify(texts0 !== null && texts1 !== null)
        verify(texts1.width > texts0.width + 40,
               "non-cursor row should reclaim unused action space (" + texts1.width + " vs " + texts0.width + ")")

        // Shrinking widget height shrinks the list and keeps the footer inside the card.
        popup.height = 320
        wait(50)
        var footer = findTextItem(popup, "↵ open   c copy   x stop   K kill   i info   / filter   r refresh")
        verify(footer !== null)
        var footerBottom = footer.mapToItem(popup, 0, footer.height).y
        verify(footerBottom <= popup.height - 14,
               "footer overflowed short widget: bottom=" + footerBottom + " height=" + popup.height)
        verify(p.listFlick.height >= 44 && p.listFlick.height < 220,
               "expected compact list height, got " + p.listFlick.height)
        compare(p.listFlick.interactive, true)

        // Stretching desktop widget taller expands ListView beyond the 430 px popup cap.
        popup.height = 760
        wait(50)
        verify(p.listFlick.height > 430,
               "expected list to grow when widget is taller, got " + p.listFlick.height)

        // Narrow widget (360 px minimumWidth) wraps footer, respects Layout.minimumHeight,
        // and keeps all 5 row action buttons strictly inside row bounds.
        popup.width = 360
        popup.height = 320
        wait(50)
        verify(footer.width <= 328 + 0.5)
        verify(footer.lineCount >= 2, "footer should wrap cleanly at 360 px")
        var footerBottomNarrow = footer.mapToItem(popup, 0, footer.height).y
        verify(footerBottomNarrow <= popup.height - 14)

        var narrowRows = []
        collectRows(popup, narrowRows)
        narrowRows.sort(function(a, b) { return a.y - b.y })
        verify(narrowRows.length >= 1)
        var narrowButtons = actionButtons(narrowRows[0])
        compare(narrowButtons.length, 5)
        for (var j = 0; j < narrowButtons.length; j++) {
            var nLeft = narrowButtons[j].mapToItem(narrowRows[0], 0, 0)
            var nRight = narrowButtons[j].mapToItem(narrowRows[0], narrowButtons[j].width, 0)
            verify(nLeft.x >= 0, "narrow button " + j + " overflows left")
            verify(nRight.x <= narrowRows[0].width + 0.5, "narrow button " + j + " overflows right")
        }

        // Resizing to advertised Layout.minimumHeight must not clip the footer.
        var minH = popup.Layout.minimumHeight
        verify(minH >= 220, "expected realistic minimumHeight, got " + minH)
        popup.height = minH
        wait(50)
        var footerBottomMin = footer.mapToItem(popup, 0, footer.height).y
        verify(footerBottomMin <= popup.height - 14 + 0.5,
               "footer clipped at Layout.minimumHeight: bottom=" + footerBottomMin + " minH=" + minH)

        // Scrollbar thumb visibility must stay strictly aligned with hasScrollbar (no (0, 1] leak).
        compare(p.listFlick.interactive, p.listFlick.hasScrollbar)
        var vbar = p.listFlick.ScrollBar.vertical
        verify(vbar !== null)
        compare(vbar.policy, p.listFlick.hasScrollbar ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff)

        // RTL mirroring moves scrollbar to the left edge and shifts ListView right by scrollbarInset.
        listSlot.LayoutMirroring.enabled = true
        listSlot.LayoutMirroring.childrenInherit = true
        wait(50)
        compare(vbar.x, 0)
        compare(p.listFlick.x, p.listFlick.scrollbarInset)
        verify(vbar.x + vbar.width <= p.listFlick.x, "RTL scrollbar must not overlap ListView")
        listSlot.LayoutMirroring.enabled = false

        // Desktop widget (Planar) has expanded=false yet panel.opened=true so filter works.
        var pPlanar = makePanel()
        loadFixture(pPlanar)
        var planarHost = fakeHost(false, true)
        pPlanar.expandedHost = planarHost
        var planarPopup = createTemporaryObject(popupComp, testCase.parent, {
            panel: pPlanar, x: 0, y: 0, width: 520, height: 500
        })
        verify(planarPopup !== null)
        tryVerify(function() { return pPlanar.opened === true && pPlanar.searchField !== null })
    }
}
