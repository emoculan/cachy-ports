import QtQuick
import org.cachy.ports.bridge 1.0
import qs.Commons
import qs.Commons as Commons
import "lib"
import "lib/dockerHost.js" as DockerHost

// Ports state machine and native Qt6 D-Bus / QProcess bridge.
//
// Zero plasma5support, zero /bin/sh:
//   * Uses org.cachy.Ports1 session D-Bus service when running (with live
//     PortsChanged push updates) and transparently falls back to direct
//     QProcess execution of cachy-ports-helper (or `--helper <fixture.py>`).
//   * Adds scope quick filters, inline detail drawer, systemd user unit
//     controls, one-click ignore/hide, Plasma theme sync, and Port Doctor launch.
Item {
    id: root

    visible: false
    implicitWidth: 0
    implicitHeight: 0

    // ------------------------------------------------------------ host glue

    property var expandedHost: null
    property bool _openedFallback: false
    readonly property bool opened: expandedHost
        ? (!!expandedHost.expanded || !!expandedHost.planar)
        : _openedFallback

    function toggle() {
        if (root.expandedHost) root.expandedHost.expanded = !root.expandedHost.expanded
        else root._openedFallback = !root._openedFallback
    }

    function close() {
        if (root.expandedHost) root.expandedHost.expanded = false
        else root._openedFallback = false
    }

    property var config: ({
        refreshIntervalSec: 5,
        iconAlert: "Network",
        ignoredPorts: "53,631,5353",
        hiddenNames: "",
        showSystem: true,
        showGuesses: true,
        includeDocker: true,
        includeUdp: false,
        confirmActions: true,
        themeMode: "omarchy"
    })

    // Leaving `portsScript` empty runs the native Rust backend (via D-Bus daemon
    // when available or direct cachy-ports-helper). Setting it runs `--helper <path>`.
    property string wrapperPath: "/usr/bin/cachy-ports-helper"
    property string portsScript: ""
    property int maxHelperChars: 2 * 1024 * 1024
    property int scanDeadlineMs: 40000
    property int actionDeadlineMs: 50000
    property bool autoEnvProbe: true
    property bool autoScan: true
    property bool useDbus: true
    property bool hasExternalConfigHost: false
    property var execDetachedOverride: null

    signal settingUpdated(string key, var value)

    // Popup items, bound by CachyPopup while its content exists.
    property var listFlick: null
    property var listItems: null
    property var searchLoader: null
    property var confirmDialog: null
    property var keyCatcher: null
    readonly property var searchField: root.searchLoader ? root.searchLoader.field : null

    // Environment
    property bool envReady: false
    property string home: ""
    property string dockerHost: ""
    property string dockerContext: ""
    property string dockerConfig: ""
    readonly property bool dockerIsLocal: DockerHost.isLocal(root.dockerHost)
    readonly property string dockerNote: root.includeDocker && !root.dockerIsLocal ? DockerHost.skippedNote : ""
    readonly property var helperEnvironment: DockerHost.helperEnvironment(
        root.dockerHost, root.dockerContext, root.dockerConfig)

    readonly property string themeMode: String(root.setting("themeMode", "omarchy")) === "plasma" ? "plasma" : "omarchy"
    onThemeModeChanged: {
        Commons.Color.themeMode = root.themeMode
        Style.themeMode = root.themeMode
    }

    readonly property color ink: Commons.Color.foreground
    readonly property color urgent: Commons.Color.urgent
    readonly property color dim: Commons.Color.usePlasma ? Commons.Color.muted : Qt.darker(root.ink, 1.55)
    readonly property string fontFamily: Style.font.family

    readonly property int refreshSec: Math.max(2, Math.min(120, Number(root.setting("refreshIntervalSec", 5)) || 5))
    readonly property bool includeDocker: root.flag("includeDocker", true)
    readonly property bool includeUdp: root.flag("includeUdp", false)
    readonly property string ignoredPorts: String(root.setting("ignoredPorts", "53,631,5353"))

    readonly property string iconAlert: {
        var value = String(root.setting("iconAlert", "Network"))
        return ["Network", "Network and VPN", "Never"].indexOf(value) !== -1 ? value : "Network"
    }
    readonly property bool showSystem: root.flag("showSystem", true)
    readonly property bool showGuesses: root.flag("showGuesses", true)
    readonly property bool confirmActions: root.flag("confirmActions", true)
    readonly property var hiddenNames: String(root.setting("hiddenNames", "")).split(",")
        .map(function(name) { return name.trim().toLowerCase() })
        .filter(function(name) { return name !== "" })

    function setting(name, fallback) {
        var value = root.config ? root.config[name] : undefined
        return value !== undefined && value !== null ? value : fallback
    }

    function flag(name, fallback) {
        var value = root.setting(name, fallback)
        if (typeof value === "string") {
            var text = value.trim().toLowerCase()
            return !(text === "false" || text === "off" || text === "no" || text === "0")
        }
        return value !== false && value !== 0
    }

    function settingsChanged() {
        root.refresh()
    }

    readonly property var glyphs: ({
        radar: String.fromCodePoint(0xF0437),
        open: String.fromCodePoint(0xF03CC),
        copy: String.fromCodePoint(0xF018F),
        stop: String.fromCodePoint(0xF04DB),
        terminate: String.fromCodePoint(0xF04DB),
        kill: String.fromCodePoint(0xF068C),
        info: String.fromCodePoint(0xF02FD),
        doctor: String.fromCodePoint(0xF0317),
        hide: String.fromCodePoint(0xF056C),
        close: String.fromCodePoint(0xF0156)
    })

    // ------------------------------------------------------------------ scan

    property var listeners: []
    property var warnings: []
    property string scanError: ""
    property bool scanned: false
    property int scannedAt: 0
    property string listenersText: ""
    property string scanAbort: ""
    property bool _dbusScanRunning: false

    // Route through the applet-side helper whenever a custom local Docker endpoint
    // (`DOCKER_HOST`, `DOCKER_CONTEXT`, or `DOCKER_CONFIG`) is set so scans and
    // container stops honor the applet's environment rather than the daemon's defaults.
    readonly property bool hasCustomDockerEndpoint: root.includeDocker && root.dockerIsLocal
        && (String(root.dockerHost).trim() !== ""
            || String(root.dockerContext).trim() !== ""
            || String(root.dockerConfig).trim() !== "")
    readonly property bool usingDbusDaemon: root.useDbus && root.portsScript === ""
        && dbusClient.daemonAvailable && !root.hasCustomDockerEndpoint

    readonly property var shown: root.listeners.filter(function(l) { return root.isShown(l) })
    readonly property int networkCount: root.countScope(root.shown, "network")
    readonly property int vpnCount: root.countScope(root.shown, "overlay")
    readonly property int containerCount: {
        var n = 0
        for (var i = 0; i < root.shown.length; i++)
            if (root.shown[i].owner && root.shown[i].owner.kind === "container") n++
        return n
    }
    readonly property bool alerting: root.iconAlert !== "Never"
        && (root.networkCount > 0 || (root.iconAlert === "Network and VPN" && root.vpnCount > 0))

    function countScope(rows, scope) {
        var n = 0
        for (var i = 0; i < rows.length; i++) if (rows[i].scope === scope) n++
        return n
    }

    function scanCommand() {
        var command = [root.wrapperPath]
        if (root.portsScript !== "") {
            command.push("--helper")
            command.push(root.portsScript)
        }
        command.push("scan")
        command.push("--ignore=" + root.ignoredPorts)
        if (root.includeUdp) command.push("--udp")
        if (!root.includeDocker || !root.dockerIsLocal) command.push("--no-docker")
        return command
    }

    function refresh() {
        if (!root.envReady) return
        scanQueue.request()
    }

    function startScan() {
        root.scanAbort = ""
        if (root.usingDbusDaemon) {
            root._dbusScanRunning = true
            dbusClient.requestScan(
                root.includeUdp,
                root.includeDocker && root.dockerIsLocal,
                root.ignoredPorts)
            scanDeadline.restart()
            return
        }
        scanner.command = root.scanCommand()
        scanner.running = true
        scanDeadline.restart()
    }

    function abortScan(reason) {
        if (root._dbusScanRunning) {
            root._dbusScanRunning = false
            root.scanAbort = reason
            root.applyScan("")
            scanQueue.finished()
            return
        }
        if (!scanner.running) return
        root.scanAbort = reason
        scanner.signal(9)
    }

    function applyScan(text) {
        scanDeadline.stop()
        if (root.scanAbort !== "") {
            root.scanned = true
            root.scanError = root.scanAbort
            root.scanAbort = ""
            return
        }
        var payload = null
        try { payload = JSON.parse(String(text || "")) } catch (e) { payload = null }
        root.scanned = true
        if (!payload || !Array.isArray(payload.listeners)) {
            root.scanError = payload && payload.error
                ? String(payload.error)
                : "Scan failed. Run cachy-ports ports scan to see why."
            return
        }
        root.scanError = ""
        root.scannedAt = Number.isInteger(payload.scannedAt) && payload.scannedAt > 0 ? payload.scannedAt : 0
        root.warnings = Array.isArray(payload.warnings) ? payload.warnings : []
        var next = JSON.stringify(payload.listeners)
        if (next !== root.listenersText) {
            root.listenersText = next
            root.listeners = payload.listeners
        }
    }

    // -------------------------------------------------------------- sections & filters

    property string query: ""
    property string scopeFilter: "all" // "all" | "network" | "overlay" | "container"
    property string expandedKey: ""

    function toggleDetail(key) {
        root.expandedKey = (root.expandedKey === key) ? "" : String(key || "")
    }

    readonly property var scopeFiltered: {
        if (root.scopeFilter === "all") return root.shown
        return root.shown.filter(function(l) {
            if (root.scopeFilter === "network") return l.scope === "network"
            if (root.scopeFilter === "overlay") return l.scope === "overlay"
            if (root.scopeFilter === "container") return l.owner && l.owner.kind === "container"
            return true
        })
    }

    readonly property var visibleListeners: filtered(root.scopeFiltered, root.query)
    readonly property var yours: visibleListeners.filter(function(l) {
        return root.isYours(l)
    })
    readonly property var containers: visibleListeners.filter(function(l) {
        return l.owner.kind === "container"
    })
    readonly property var others: visibleListeners.filter(function(l) {
        return !(l.owner.kind === "container" || root.isYours(l))
    })
    readonly property var ordered: yours.concat(containers, others)

    // Virtualized ListView flat model: preserves exact reading order and carries
    // section header metadata for ListView.section.
    readonly property var flatRows: {
        var out = []
        function appendGroup(title, rows) {
            var count = rows.length
            for (var i = 0; i < count; i++) {
                out.push({
                    sectionTitle: title,
                    sectionCount: count,
                    listener: rows[i]
                })
            }
        }
        appendGroup("YOUR PROCESSES", root.yours)
        appendGroup("CONTAINERS", root.containers)
        appendGroup("SYSTEM", root.others)
        return out
    }

    function isYours(l) {
        return l.owner.kind === "process" && l.owner.owned
    }

    function isShown(l) {
        var o = l.owner || {}
        if (!root.showSystem && !(o.kind === "container" || root.isYours(l))) return false
        if (root.hiddenNames.length === 0) return true
        var names = [o.app, o.name, o.unit, o.service, l.service, root.showGuesses ? o.guess : ""]
        for (var i = 0; i < names.length; i++) {
            if (names[i] && root.hiddenNames.indexOf(String(names[i]).toLowerCase()) !== -1) return false
        }
        return true
    }

    function filtered(rows, text) {
        var needle = String(text || "").trim().toLowerCase()
        if (needle === "") return rows
        return rows.filter(function(l) {
            var o = l.owner || {}
            var fields = [l.port, l.proto, l.service, (l.addresses || []).join(" "),
                          (l.interfaces || []).join(" "), o.app, o.name, o.unit,
                          root.showGuesses ? o.guess : "", o.pid,
                          o.command, o.cwd, o.image, o.project, o.service, o.runtime]
            return fields.filter(function(v) { return v !== undefined && v !== null && v !== "" })
                .join(" ").toLowerCase().indexOf(needle) !== -1
        })
    }

    function shortPath(path) {
        var p = String(path || "")
        if (root.home !== "" && (p === root.home || p.indexOf(root.home + "/") === 0))
            return "~" + p.slice(root.home.length)
        return p
    }

    function title(l) {
        var o = l.owner || {}
        if (o.kind === "unknown") return root.showGuesses && o.guess ? o.guess + "?" : "Unknown"
        if (o.kind === "process") return String(o.app || o.name || "Unknown")
        return String(o.name || "Unknown")
    }

    function meta(l) {
        var o = l.owner || {}
        var parts = []
        if (l.proto !== "tcp") parts.push(String(l.proto).toUpperCase())
        var heading = root.title(l).toLowerCase()
        var svc = String(l.service || "")
        if ((o.kind === "process" || o.kind === "container") && svc !== "" && svc.toLowerCase() !== heading)
            parts.push(svc)
        if (o.kind === "process") {
            var app = String(o.app || "")
            var procName = String(o.name || "")
            if (app !== "" && procName !== "" && app.toLowerCase() !== procName.toLowerCase())
                parts.push(procName)
            if (o.unit && String(o.unit) !== "") parts.push(String(o.unit))
            if (o.cwd && o.cwd !== "/") parts.push(root.shortPath(o.cwd))
            parts.push("PID " + o.pid)
            if (!o.owned) parts.push("read-only")
        } else if (o.kind === "container") {
            if (o.runtime && o.runtime !== "docker") parts.push(String(o.runtime))
            parts.push(o.project && o.service ? o.project + "/" + o.service : String(o.image || ""))
            if (o.containerPort && o.containerPort !== l.port) parts.push("→ :" + o.containerPort)
        } else {
            parts.push("owner hidden")
            parts.push((l.addresses || []).join(", "))
        }
        return parts.filter(function(p) { return p !== "" }).join("  ·  ")
    }

    function reachTag(scope) {
        if (scope === "network") return "LAN"
        if (scope === "overlay") return "VPN"
        return ""
    }

    function reachSentence(scope) {
        if (scope === "network") return "reachable from the network"
        if (scope === "overlay") return "reachable from VPN peers"
        return "this machine only"
    }

    function startedAgo(startedAt, now) {
        if (!(Number.isInteger(startedAt) && startedAt > 0 && now > 0)) return ""
        var seconds = Math.max(0, now - startedAt)
        var units = [[86400, "day"], [3600, "hour"], [60, "minute"]]
        for (var i = 0; i < units.length; i++) {
            var n = Math.floor(seconds / units[i][0])
            if (n >= 1) return "Started " + n + " " + units[i][1] + (n === 1 ? "" : "s") + " ago"
        }
        return "Started just now"
    }

    function detail(l) {
        var o = l.owner || {}
        var lines = []
        if (o.kind === "process") {
            if (o.command) lines.push(o.command)
            if (o.unit) lines.push("Unit: " + o.unit + (o.unitScope ? " (" + o.unitScope + ")" : ""))
            lines.push(root.startedAgo(o.startedAt, root.scannedAt))
            if (o.verified === false) lines.push("It changed or exited during the scan, so it is read-only until the next one.")
            else if (!o.owned) lines.push("Owned by another user, so it is read-only.")
        } else if (o.kind === "container") {
            var rt = o.runtime ? " [" + o.runtime + "]" : ""
            lines.push(String(o.image || "") + rt)
            lines.push(root.startedAgo(o.startedAt, root.scannedAt))
            lines.push("Host :" + l.port + " → container :" + o.containerPort)
        } else {
            lines.push("Owned by root or another user, so the process is hidden.")
            if (root.showGuesses && o.guess) {
                lines.push(o.guessFrom === "interface"
                    ? "Bound to " + (l.interfaces || []).join(", ") + ", so probably " + o.guess + "'s own."
                    : "Port " + l.port + " is usually " + o.guess + ".")
            }
        }
        var svcLine = String(l.service || "")
        if (svcLine !== "") lines.push("Service: " + svcLine)
        if (l.firewall) lines.push("Firewall: " + String(l.firewall))
        var bound = (l.interfaces || []).length > 0 ? " on " + l.interfaces.join(", ") : ""
        lines.push((l.addresses || []).join(", ") + bound + "  ·  " + root.reachSentence(l.scope))
        return lines.filter(function(s) { return s !== "" }).join("\n")
    }

    function actionLabel(l, action) {
        if (action === "open") return "Open " + l.url
        if (action === "copy") return "Copy " + l.url
        if (action === "stop") return "Stop container"
        if (action === "kill") return "Force kill (SIGKILL)"
        if (action === "info") return "Toggle details (i)"
        return "Terminate (SIGTERM)"
    }

    function heroMeta() {
        if (!root.scanned) return "Scanning"
        if (root.shown.length === 0) return root.listeners.length === 0 ? "Nothing listening" : "All hidden by settings"
        var parts = []
        if (root.networkCount > 0) parts.push(root.networkCount + " on the network")
        if (root.vpnCount > 0) parts.push(root.vpnCount + " VPN only")
        return parts.length > 0 ? parts.join(" · ") : "All local"
    }

    function barTooltip() {
        if (root.scanError !== "") return "Ports · " + root.scanError
        if (!root.scanned) return "Ports"
        var text = "Ports · " + root.shown.length + " listening"
        if (root.networkCount > 0) text += " · " + root.networkCount + " on the network"
        return text
    }

    // ---------------------------------------------------------------- cursor

    property string cursorKey: ""
    property bool cursorActive: false
    property bool cursorFromKeyboard: false
    readonly property int cursorIndex: {
        for (var i = 0; i < ordered.length; i++) if (ordered[i].key === cursorKey) return i
        return -1
    }
    readonly property var cursorListener: cursorIndex >= 0 ? ordered[cursorIndex] : null

    function moveCursor(dy) {
        if (root.ordered.length === 0) return
        var next = root.cursorIndex < 0
            ? (dy > 0 ? 0 : root.ordered.length - 1)
            : Math.max(0, Math.min(root.ordered.length - 1, root.cursorIndex + dy))
        root.cursorFromKeyboard = true
        root.cursorActive = true
        root.cursorKey = root.ordered[next].key
        if (root.listFlick && typeof root.listFlick.positionViewAtIndex === "function")
            root.listFlick.positionViewAtIndex(next, ListView.Contain)
    }

    function pointAt(key) {
        root.cursorFromKeyboard = false
        root.cursorActive = true
        root.cursorKey = key
    }

    function reveal(item) {
        var flick = root.listFlick
        if (!root.cursorFromKeyboard || !flick) return
        if (typeof flick.positionViewAtIndex === "function" && root.cursorIndex >= 0) {
            flick.positionViewAtIndex(root.cursorIndex, ListView.Contain)
            return
        }
        if (!item || !root.listItems) return
        var pad = Style.space(6)
        var top = item.mapToItem(root.listItems, 0, 0).y
        var bottom = top + item.height
        var maxY = Math.max(0, flick.contentHeight - flick.height)
        if (top - pad < flick.contentY) flick.contentY = Math.max(0, top - pad)
        else if (bottom + pad > flick.contentY + flick.height)
            flick.contentY = Math.min(maxY, bottom + pad - flick.height)
    }

    // --------------------------------------------------------------- actions

    property var pending: null
    property string actionAbort: ""
    property string busyKey: ""
    property string doneText: ""
    property string notice: ""
    property bool noticeIsError: false

    function has(l, action) {
        return !!l && (l.actions || []).indexOf(action) !== -1
    }

    // Strict local URL validation: http:// or https://, real IPv4 octets 0..255,
    // localhost, or bracketed IPv6, and valid port 1..65535.
    function safeUrl(url) {
        var m = /^https?:\/\/(localhost|(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})|\[[0-9a-fA-F:]+\]):(\d{1,5})$/.exec(String(url || ""))
        if (!m) return false
        var port = parseInt(m[6], 10)
        if (!(port >= 1 && port <= 65535)) return false
        if (m[2] !== undefined) {
            for (var i = 2; i <= 5; i++) {
                var oct = parseInt(m[i], 10)
                if (!(oct >= 0 && oct <= 255)) return false
            }
        }
        return true
    }

    function copyText(text, label) {
        var val = String(text || "")
        if (val === "") return
        if (root.execDetachedOverride) {
            root.execDetached(["/usr/bin/wl-copy", val])
        } else if (!dbusClient.copyText(val)) {
            root.execDetached(["/usr/bin/wl-copy", val])
        }
        root.say("Copied " + (label || val), false)
    }

    function openPortDoctor(search) {
        var q = String(search || root.query || "").trim()
        var page = q !== "" ? "ports" : "machine"
        if (root.execDetachedOverride) {
            var argv = ["/usr/bin/cachy-port-doctor", "--page", page]
            if (q !== "") { argv.push("--search"); argv.push(q) }
            root.execDetachedOverride(argv)
        } else {
            dbusClient.openPortDoctor(page, q)
        }
        root.close()
    }

    function _applySettingUpdate(key, nextValue) {
        root.settingUpdated(key, nextValue)
        if (!root.hasExternalConfigHost) {
            var patch = {}
            patch[key] = nextValue
            root.config = Object.assign({}, root.config, patch)
        }
        if (root.usingDbusDaemon) {
            dbusClient.setConfig("dev.reuk.ports", key, nextValue)
        } else {
            root.execDetached([root.wrapperPath.replace(/-helper$/, ""), "set", "dev.reuk.ports", key, nextValue])
        }
    }

    function ignorePort(port) {
        var p = Number(port)
        if (!(p >= 1 && p <= 65535)) return
        var cur = root.ignoredPorts.split(",").map(function(s) { return s.trim() }).filter(function(s) { return s !== "" })
        if (cur.indexOf(String(p)) === -1) cur.push(String(p))
        var next = cur.join(",")
        root._applySettingUpdate("ignoredPorts", next)
        root.say("Ignored port :" + p, false)
        root.refresh()
    }

    function hideName(name) {
        var clean = String(name || "").trim()
        if (clean === "") return
        var cur = String(root.setting("hiddenNames", "")).split(",").map(function(s) { return s.trim() }).filter(function(s) { return s !== "" })
        if (cur.map(function(s) { return s.toLowerCase() }).indexOf(clean.toLowerCase()) === -1)
            cur.push(clean)
        var next = cur.join(",")
        root._applySettingUpdate("hiddenNames", next)
        root.say("Hidden " + clean, false)
        root.refresh()
    }

    function stopUserService(l) {
        if (!l || !l.owner || !l.owner.unit || l.owner.unitScope !== "user" || root.busyKey !== "") return
        var unit = String(l.owner.unit)
        root.busyKey = l.key
        root.actionAbort = ""
        root.doneText = "Stopped " + unit
        if (root.usingDbusDaemon) {
            dbusClient.controlUserService(unit, "stop")
            actionDeadline.restart()
            return
        }
        actor.command = [root.wrapperPath, "unit", "--unit", unit, "--action", "stop"]
        actor.running = true
        actionDeadline.restart()
    }

    function perform(l, action) {
        if (!root.has(l, action) || root.busyKey !== "") return
        if ((action === "open" || action === "copy") && !root.safeUrl(l.url)) return
        if (action === "open") {
            root.execDetached(["/usr/bin/xdg-open", l.url])
            root.close()
        } else if (action === "copy") {
            root.copyText(l.url, l.url)
        } else if (!root.confirmActions) {
            root.pending = { listener: l, action: action }
            root.runPending()
        } else if (root.confirmDialog) {
            var confirm = root.confirmDialog
            root.pending = { listener: l, action: action }
            confirm.message = root.confirmMessage(l, action)
            confirm.confirmText = action === "stop" ? "Stop" : (action === "kill" ? "Kill" : "Terminate")
            confirm.selectedIndex = 0
            confirm.opened = true
        }
    }

    function confirmMessage(l, action) {
        var o = l.owner
        if (action === "stop") return "Stop container " + o.name + "? It stops serving :" + l.port + "."
        if (action === "kill") return "Force kill " + o.name + " (PID " + o.pid + ")? It gets no chance to clean up."
        var unitHint = (o.unit && o.unitScope === "user") ? " (managed by " + o.unit + ")" : ""
        return "Terminate " + o.name + " (PID " + o.pid + ")" + unitHint + " on :" + l.port + "?"
    }

    function dismissConfirm() {
        if (root.confirmDialog) root.confirmDialog.opened = false
        root.pending = null
        if (root.keyCatcher) root.keyCatcher.forceActiveFocus()
    }

    function cancelPending() {
        root.dismissConfirm()
    }

    function runPending() {
        var p = root.pending
        root.dismissConfirm()
        if (!p || actor.running) return
        var l = p.listener
        var o = l.owner
        if (p.action === "stop") {
            if (!/^[0-9a-f]{12,64}$/.test(String(o.id))) {
                root.say("Refusing an unexpected container id.", true)
                return
            }
            root.doneText = "Stopped " + o.name
            root.busyKey = l.key
            root.actionAbort = ""
            if (root.usingDbusDaemon) {
                dbusClient.stopContainer(String(o.id))
                actionDeadline.restart()
                return
            }
            var stopCmd = [root.wrapperPath]
            if (root.portsScript !== "") {
                stopCmd.push("--helper")
                stopCmd.push(root.portsScript)
            }
            stopCmd.push("stop")
            stopCmd.push("--container")
            stopCmd.push(String(o.id))
            actor.command = stopCmd
            actor.running = true
            actionDeadline.restart()
        } else {
            if (!(Number.isInteger(o.pid) && o.pid > 1 && Number.isInteger(o.start) && o.start > 0)) {
                root.say("Refusing an unexpected process identity.", true)
                return
            }
            var kill = p.action === "kill"
            root.doneText = "Sent " + (kill ? "SIGKILL" : "SIGTERM") + " to " + o.name + " (PID " + o.pid + ")"
            root.busyKey = l.key
            root.actionAbort = ""
            if (root.usingDbusDaemon) {
                dbusClient.signalProcess(o.pid, o.start, kill ? "kill" : "term")
                actionDeadline.restart()
                return
            }
            var sigCmd = [root.wrapperPath]
            if (root.portsScript !== "") {
                sigCmd.push("--helper")
                sigCmd.push(root.portsScript)
            }
            sigCmd.push("signal")
            sigCmd.push("--pid")
            sigCmd.push(String(o.pid))
            sigCmd.push("--start")
            sigCmd.push(String(o.start))
            sigCmd.push("--signal")
            sigCmd.push(kill ? "kill" : "term")
            actor.command = sigCmd
            actor.running = true
            actionDeadline.restart()
        }
    }

    function abortAction(reason) {
        if (root.busyKey === "") return
        root.actionAbort = reason
        if (actor.running) {
            actor.signal(9)
        } else {
            root.finishAction("")
        }
    }

    function finishAction(text) {
        actionDeadline.stop()
        if (root.actionAbort !== "") {
            root.busyKey = ""
            root.say(root.actionAbort, true)
            root.actionAbort = ""
            return
        }
        var payload = null
        try { payload = JSON.parse(String(text || "")) } catch (e) { payload = null }
        root.busyKey = ""
        if (payload && payload.ok === true) {
            root.say(root.doneText, false)
            settle.restart()
        } else {
            root.say(payload && payload.error ? String(payload.error) : "That did not work.", true)
        }
    }

    readonly property string statusLine: root.notice !== ""
        ? root.notice
        : (root.warnings.length > 0 ? String(root.warnings[0]) : root.dockerNote)

    function say(text, isError) {
        root.notice = text
        root.noticeIsError = isError
        noticeTimer.restart()
    }

    onOpenedChanged: {
        if (opened) {
            root.cursorActive = false
            root.cursorKey = ""
            root.expandedKey = ""
            root.refresh()
            if (root.listFlick) root.listFlick.contentY = 0
        } else {
            if (root.confirmDialog) root.confirmDialog.opened = false
            root.pending = null
            root.expandedKey = ""
            root.scopeFilter = "all"
            root.clearFilter()
        }
    }

    function clearFilter() {
        root.query = ""
        if (root.searchField) root.searchField.text = ""
    }

    function execDetached(argv) {
        if (root.execDetachedOverride) {
            root.execDetachedOverride(argv)
            return
        }
        dbusClient.execDetached(argv)
    }

    // ------------------------------------------------------------ environment

    function applyEnvText(text) {
        if (root.envReady) return
        var parsed = null
        try { parsed = JSON.parse(String(text || "")) } catch (e) { parsed = null }
        if (parsed) {
            root.home = String(parsed.HOME || "")
            root.dockerHost = String(parsed.DOCKER_HOST || "")
            root.dockerContext = String(parsed.DOCKER_CONTEXT || "")
            root.dockerConfig = String(parsed.DOCKER_CONFIG || "")
            if (parsed.CACHY_PORTS_HELPER) root.wrapperPath = String(parsed.CACHY_PORTS_HELPER)
            if (parsed.CACHY_PORTS_PORTS_PY) root.portsScript = String(parsed.CACHY_PORTS_PORTS_PY)
        }
        root.envReady = true
    }

    Component.onCompleted: {
        Commons.Color.themeMode = root.themeMode
        Style.themeMode = root.themeMode
        if (!root.autoEnvProbe) return
        // Instant zero-subprocess environment lookup via native Qt6 C++ bridge!
        root.applyEnvText(JSON.stringify({
            HOME: dbusClient.envVar("HOME"),
            DOCKER_HOST: dbusClient.envVar("DOCKER_HOST"),
            DOCKER_CONTEXT: dbusClient.envVar("DOCKER_CONTEXT"),
            DOCKER_CONFIG: dbusClient.envVar("DOCKER_CONFIG"),
            CACHY_PORTS_HELPER: dbusClient.envVar("CACHY_PORTS_HELPER"),
            CACHY_PORTS_PORTS_PY: dbusClient.envVar("CACHY_PORTS_PORTS_PY")
        }))
    }

    // ------------------------------------------------------------------ wires

    CachyDbusClient {
        id: dbusClient
        onPortsChanged: function(_payloadJson) {
            if (root.usingDbusDaemon && root.envReady) root.refresh()
        }
        onScanFinished: function(payloadJson, ok) {
            root._dbusScanRunning = false
            if (ok && payloadJson !== "") {
                root.applyScan(payloadJson)
                scanQueue.finished()
            } else {
                // Transparent fallback to direct helper execution if daemon dropped.
                scanner.command = root.scanCommand()
                scanner.running = true
                scanDeadline.restart()
            }
        }
        onActionFinished: function(payloadJson, ok) {
            root.finishAction(ok ? payloadJson : "")
        }
    }

    ScanQueue {
        id: scanQueue
        busy: scanner.running || root._dbusScanRunning
        onStart: root.startScan()
    }

    HelperProcess {
        id: scanner
        clearEnvironment: true
        environment: root.helperEnvironment
        onExited: scanQueue.finished()
        stdout: StdioCollector {
            id: scanOutput
            waitForEnd: true
            onDataChanged: if (scanOutput.text.length > root.maxHelperChars)
                root.abortScan("The scan printed too much output, so it was stopped.")
            onStreamFinished: root.applyScan(scanOutput.text)
        }
    }

    HelperProcess {
        id: actor
        clearEnvironment: true
        environment: root.helperEnvironment
        stdout: StdioCollector {
            id: actorOutput
            waitForEnd: true
            onDataChanged: if (actorOutput.text.length > root.maxHelperChars)
                root.abortAction("The action printed too much output, so it was stopped.")
            onStreamFinished: root.finishAction(actorOutput.text)
        }
    }

    Timer {
        interval: root.refreshSec * 1000
        running: root.autoScan && root.envReady
        repeat: true
        triggeredOnStart: true
        onTriggered: root.refresh()
    }

    Timer {
        id: settle
        interval: 700
        onTriggered: root.refresh()
    }

    Timer {
        id: noticeTimer
        interval: 5000
        onTriggered: root.notice = ""
    }

    Timer {
        id: scanDeadline
        interval: root.scanDeadlineMs
        onTriggered: root.abortScan("The scan took too long, so it was stopped.")
    }

    Timer {
        id: actionDeadline
        interval: root.actionDeadlineMs
        onTriggered: root.abortAction("That took too long, so it was stopped.")
    }
}
