import QtQuick
import QtTest
import "../../../src/ports/package/contents/ui" as Ports

// CachyPanel scan/action integration through HelperProcess + the real
// cachy-ports-helper wrapper and Python fixtures.
TestCase {
    id: testCase
    name: "PanelScanActions"
    when: windowShown

    readonly property string wrapperPath: localPath("../../../target/release/cachy-ports")
    readonly property string fixedScript: localPath("../fixtures/ports_fixed.py")
    readonly property string echoScript: localPath("../fixtures/ports_echo.py")
    readonly property string sleepScript: localPath("../fixtures/ports_sleep.py")
    readonly property string floodScript: localPath("../fixtures/ports_flood.py")

    function localPath(relative) {
        return decodeURIComponent(String(Qt.resolvedUrl(relative)).replace(/^file:\/\//, ""))
    }

    Component { id: panelComp; Ports.CachyPanel {} }

    function makePanel(script, extra) {
        var props = {
            autoEnvProbe: false, autoScan: false, envReady: true,
            wrapperPath: wrapperPath, portsScript: script || fixedScript
        }
        if (extra) for (var k in extra) props[k] = extra[k]
        var p = createTemporaryObject(panelComp, testCase, props)
        verify(p !== null)
        return p
    }

    function defaultConfig() {
        return {
            refreshIntervalSec: 5, iconAlert: "Network", ignoredPorts: "53,631,5353",
            hiddenNames: "", showSystem: true, showGuesses: true,
            includeDocker: true, includeUdp: false, confirmActions: true
        }
    }

    function fakeDialog() {
        return Qt.createQmlObject(
            'import QtQuick; QtObject { property bool opened: false; property string message: ""; property string confirmText: ""; property int selectedIndex: 1 }',
            testCase)
    }

    function fakeHost(expanded) {
        return Qt.createQmlObject(
            'import QtQuick; QtObject { property bool expanded: ' + (expanded ? "true" : "false") + ' }',
            testCase)
    }

    function scanAndWait(p, predicate, timeout) {
        p.scanned = false
        p.refresh()
        tryVerify(function() { return p.scanned === true }, 4000)
        if (predicate) tryVerify(predicate, timeout || 3000)
    }

    function listenerNode() {
        return {
            key: "tcp:3000:pid:101", proto: "tcp", port: 3000,
            addresses: ["127.0.0.1"], interfaces: [], scope: "local",
            url: "http://localhost:3000",
            actions: ["open", "copy", "terminate", "kill"],
            owner: {
                kind: "process", name: "node", pid: 101, owned: true,
                verified: true, start: 1699900000, startedAt: 1699900000,
                command: "node server.js", cwd: "/home/test/proj"
            }
        }
    }

    function test_scan_through_wrapper_fills_panel() {
        var p = makePanel(fixedScript)
        p.home = "/home/test"
        p.refresh()
        tryVerify(function() { return p.scanned && p.listeners.length === 8 }, 4000)
        compare(p.scanError, "")
        compare(p.scannedAt, 1700000000)
        compare(p.warnings.length, 0)
        compare(p.networkCount, 2)
        compare(p.vpnCount, 2)
        compare(p.alerting, true)
        compare(p.yours.length, 3)
        compare(p.containers.length, 1)
        compare(p.others.length, 4)
        compare(p.title(p.ordered[0]), "node")
        compare(p.statusLine, "")
    }

    function test_scan_argv_respects_settings_and_docker_host() {
        var p = makePanel(echoScript)
        scanAndWait(p, function() { return p.warnings.length === 1 })
        compare(JSON.parse(p.warnings[0]), ["scan", "--ignore=53,631,5353"])

        p.config = Object.assign(defaultConfig(), { includeUdp: true, ignoredPorts: "80,8000-8010" })
        scanAndWait(p, function() { return p.warnings.length === 1 && p.warnings[0].indexOf("--udp") !== -1 })
        compare(JSON.parse(p.warnings[0]), ["scan", "--ignore=80,8000-8010", "--udp"])

        p.config = Object.assign(defaultConfig(), { includeDocker: false })
        scanAndWait(p, function() { return p.warnings.length === 1 && p.warnings[0].indexOf("--no-docker") !== -1 })
        compare(JSON.parse(p.warnings[0]), ["scan", "--ignore=53,631,5353", "--no-docker"])

        p.config = defaultConfig()
        p.dockerHost = "tcp://192.0.2.10:2375"
        scanAndWait(p, function() { return p.warnings.length === 1 && p.warnings[0].indexOf("--no-docker") !== -1 })
        compare(JSON.parse(p.warnings[0]), ["scan", "--ignore=53,631,5353", "--no-docker"])
        compare(p.dockerNote, "Docker skipped: DOCKER_HOST isn't a local socket")

        p.dockerHost = "unix:///run/user/1000/docker.sock"
        scanAndWait(p, function() { return p.warnings.length === 1 && p.warnings[0].indexOf("--no-docker") === -1 })
        compare(JSON.parse(p.warnings[0]), ["scan", "--ignore=53,631,5353"])
    }

    function test_scan_error_from_helper_payload() {
        var p = makePanel("/nonexistent/cachy-ports-fixture.py")
        p.refresh()
        tryVerify(function() { return p.scanned === true }, 4000)
        compare(p.scanError, "ports helper not found: /nonexistent/cachy-ports-fixture.py")
        compare(p.listeners.length, 0)
        compare(p.barTooltip(), "Ports · ports helper not found: /nonexistent/cachy-ports-fixture.py")
    }

    function test_scan_deadline_aborts_locally() {
        var p = makePanel(sleepScript)
        p.scanDeadlineMs = 120
        var started = Date.now()
        p.refresh()
        tryVerify(function() { return p.scanned === true }, 1200)
        verify(Date.now() - started < 1000)
        compare(p.scanError, "The scan took too long, so it was stopped.")
        compare(p.scanned, true)
        // Let the real wrapper finish its sleep so its late output is dropped.
        wait(1000)
        compare(p.scanError, "The scan took too long, so it was stopped.")
    }

    function test_scan_output_cap_aborts() {
        var p = makePanel(floodScript, { maxHelperChars: 100 })
        p.refresh()
        tryVerify(function() { return p.scanned === true }, 4000)
        compare(p.scanError, "The scan printed too much output, so it was stopped.")
        compare(p.listeners.length, 0)
    }

    function test_scan_preserves_previous_rows_on_later_error() {
        var p = makePanel(fixedScript)
        p.refresh()
        tryVerify(function() { return p.scanned && p.listeners.length === 8 }, 4000)
        var before = p.listeners
        p.portsScript = "/nonexistent/cachy-ports-fixture.py"
        scanAndWait(p, function() { return p.scanError !== "" })
        compare(p.listeners, before)
        compare(p.alerting, true)
    }

    function test_env_probe_populates_environment_and_refreshes_scan() {
        var p = makePanel(fixedScript)
        compare(p.envReady, true)
        p.applyEnvText("not json")
        compare(p.envReady, true)
        compare(p.home, "")

        var p2 = createTemporaryObject(panelComp, testCase, {
            autoEnvProbe: false, autoScan: false, envReady: false,
            wrapperPath: wrapperPath, portsScript: fixedScript
        })
        var host = fakeHost(false)
        p2.expandedHost = host
        p2.applyEnvText(JSON.stringify({
            HOME: "/home/probe", DOCKER_HOST: "tcp://192.0.2.5:2375",
            DOCKER_CONTEXT: "prod", DOCKER_CONFIG: "/tmp/cfg",
            CACHY_PORTS_HELPER: "/tmp/custom-helper",
            CACHY_PORTS_PORTS_PY: "/tmp/custom-ports.py"
        }))
        compare(p2.envReady, true)
        compare(p2.home, "/home/probe")
        compare(p2.dockerHost, "tcp://192.0.2.5:2375")
        compare(p2.dockerContext, "prod")
        compare(p2.dockerConfig, "/tmp/cfg")
        compare(p2.wrapperPath, "/tmp/custom-helper")
        compare(p2.portsScript, "/tmp/custom-ports.py")
        compare(p2.dockerIsLocal, false)
        compare(p2.helperEnvironment, { PATH: "/usr/bin:/bin", LC_ALL: "C" })
        compare(p2.scanCommand(), ["/tmp/custom-helper", "--helper", "/tmp/custom-ports.py",
            "scan", "--ignore=53,631,5353", "--no-docker"])

        p2.portsScript = fixedScript
        p2.wrapperPath = wrapperPath
        p2.dockerHost = ""
        p2.applyEnvText(JSON.stringify({ HOME: "/other" })) // ignored: already ready
        compare(p2.home, "/home/probe")
        scanAndWait(p2, function() { return p2.listeners.length === 8 })
        compare(p2.scanError, "")
    }

    function test_real_env_probe_and_startup_scan() {
        var p = createTemporaryObject(panelComp, testCase, {
            autoEnvProbe: true, autoScan: true,
            wrapperPath: wrapperPath, portsScript: fixedScript
        })
        tryVerify(function() { return p.envReady === true }, 4000)
        verify(p.home.length > 0)
        var homeValue = p.home
        tryVerify(function() { return p.scanned === true && p.listeners.length === 8 }, 5000)
        compare(p.scanError, "")
        compare(p.home, homeValue)
    }

    function test_periodic_timer_and_settings_change_refresh() {
        var p = createTemporaryObject(panelComp, testCase, {
            autoEnvProbe: false, autoScan: true, envReady: false,
            wrapperPath: wrapperPath, portsScript: echoScript,
            config: Object.assign(defaultConfig(), { refreshIntervalSec: 2 })
        })
        // Timer starts once the environment probe has finished.
        p.envReady = true
        tryVerify(function() { return p.scanned === true && p.warnings.length === 1 }, 4000)
        compare(JSON.parse(p.warnings[0]), ["scan", "--ignore=53,631,5353"])

        p.scanned = false
        tryVerify(function() { return p.scanned === true }, 3500)
        compare(JSON.parse(p.warnings[0]), ["scan", "--ignore=53,631,5353"])

        p.scanned = false
        p.config = Object.assign(defaultConfig(), { refreshIntervalSec: 2, ignoredPorts: "80" })
        p.settingsChanged()
        tryVerify(function() { return p.scanned === true }, 1000)
        compare(JSON.parse(p.warnings[0]), ["scan", "--ignore=80"])
    }

    function test_actions_with_confirmation_and_settle_rescan() {
        var p = makePanel(fixedScript)
        p.refresh()
        tryVerify(function() { return p.scanned && p.listeners.length === 8 }, 4000)
        var node = p.listeners.filter(function(l) { return l.port === 3000 })[0]
        var db = p.listeners.filter(function(l) { return l.port === 5432 })[0]
        var host = fakeHost(true)
        p.expandedHost = host
        var dlg = fakeDialog()
        p.confirmDialog = dlg

        p.perform(node, "terminate")
        compare(dlg.opened, true)
        compare(dlg.selectedIndex, 0)
        p.scanned = false
        p.runPending()
        compare(dlg.opened, false)
        compare(p.busyKey, node.key)
        tryVerify(function() { return p.notice === "Sent SIGTERM to node (PID 101)" }, 3000)
        compare(p.noticeIsError, false)
        compare(p.busyKey, "")
        // Successful actions settle for 700 ms and then rescan.
        tryVerify(function() { return p.scanned === true }, 3000)
        compare(p.scanError, "")

        p.perform(node, "kill")
        compare(dlg.opened, true)
        compare(dlg.confirmText, "Kill")
        p.runPending()
        tryVerify(function() { return p.notice === "Sent SIGKILL to node (PID 101)" && p.busyKey === "" }, 3000)

        p.perform(db, "stop")
        compare(dlg.opened, true)
        compare(dlg.confirmText, "Stop")
        p.runPending()
        tryVerify(function() { return p.notice === "Stopped db" && p.busyKey === "" }, 3000)

        // No confirmation needed when confirmActions is off.
        p.config = Object.assign(defaultConfig(), { confirmActions: false })
        p.pending = null
        dlg.opened = false
        p.perform(node, "terminate")
        compare(dlg.opened, false)
        compare(p.busyKey, node.key)
        tryVerify(function() { return p.notice === "Sent SIGTERM to node (PID 101)" && p.busyKey === "" }, 3000)
        // Wait for the settle rescan from the last action.
        wait(900)
    }

    function test_action_error_payload_is_shown_as_error() {
        var p = makePanel(fixedScript)
        p.refresh()
        tryVerify(function() { return p.scanned && p.listeners.length === 8 }, 4000)
        var node = p.listeners.filter(function(l) { return l.port === 3000 })[0]
        var bogus = JSON.parse(JSON.stringify(node))
        bogus.owner.start = 1234 // valid integer, but the fixture rejects it
        p.pending = { listener: bogus, action: "terminate" }
        p.runPending()
        tryVerify(function() { return p.busyKey === "" && p.notice !== "" }, 3000)
        compare(p.noticeIsError, true)
        compare(p.notice.indexOf("unexpected signal args: signal --pid 101 --start 1234 --signal term") !== -1, true)
        compare(p.notice, p.statusLine)
    }

    function test_action_timeout_and_cap() {
        var p = makePanel(sleepScript, { actionDeadlineMs: 120 })
        p.applyScan(JSON.stringify({ scannedAt: 1700000000, warnings: [], listeners: [listenerNode()] }))
        var node = p.listeners[0]
        p.pending = { listener: node, action: "terminate" }
        p.runPending()
        compare(p.busyKey, node.key)
        tryVerify(function() { return p.busyKey === "" && p.notice !== "" }, 1200)
        compare(p.notice, "That took too long, so it was stopped.")
        compare(p.noticeIsError, true)
        wait(1000) // let the wrapper finish sleeping

        var q = makePanel(floodScript, { maxHelperChars: 100 })
        q.applyScan(JSON.stringify({ scannedAt: 1700000000, warnings: [], listeners: [listenerNode()] }))
        q.pending = { listener: q.listeners[0], action: "terminate" }
        q.runPending()
        tryVerify(function() { return q.busyKey === "" && q.notice !== "" }, 4000)
        compare(q.notice, "The action printed too much output, so it was stopped.")
        compare(q.noticeIsError, true)
    }
}
