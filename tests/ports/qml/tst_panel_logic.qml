import QtQuick
import QtTest
import "../../../src/ports/package/contents/ui" as Ports

TestCase {
    id: testCase
    name: "PanelLogic"
    when: windowShown

    readonly property string wrapperPath: localPath("../../../target/release/cachy-ports")
    readonly property string portsScript: localPath("../fixtures/ports_fixed.py")

    function localPath(relative) {
        return decodeURIComponent(String(Qt.resolvedUrl(relative)).replace(/^file:\/\//, ""))
    }

    Component { id: panelComp; Ports.CachyPanel {} }

    function makePanel(config, extra) {
        var props = {
            autoEnvProbe: false, autoScan: false, envReady: false,
            wrapperPath: wrapperPath, portsScript: portsScript
        }
        if (config !== undefined) props.config = config
        if (extra) for (var k in extra) props[k] = extra[k]
        var p = createTemporaryObject(panelComp, testCase, props)
        verify(p !== null)
        return p
    }

    function listener(port, proto, scope, owner, extra) {
        var l = {
            key: proto + ":" + port + ":pid:" + (owner.pid !== undefined ? owner.pid : "None"),
            proto: proto, port: port, addresses: ["127.0.0.1"], interfaces: [],
            scope: scope, actions: ["open", "copy"], url: "http://localhost:" + port,
            owner: owner
        }
        if (extra) for (var k in extra) l[k] = extra[k]
        return l
    }

    function samplePayload() {
        return {
            scannedAt: 1700000000,
            warnings: ["first warning"],
            listeners: [
                listener(22, "tcp", "local",
                    { kind: "unknown", guess: "SSH", guessFrom: "port" }),
                listener(3000, "tcp", "local",
                    { kind: "process", name: "node", pid: 101, owned: true, verified: true,
                      start: 1699900000, startedAt: 1699900000,
                      command: "node server.js", cwd: "/home/test/proj" },
                    { actions: ["open", "copy", "terminate", "kill"], url: "http://localhost:3000" }),
                listener(5432, "tcp", "network",
                    { kind: "container", name: "db", id: "a".repeat(64), image: "postgres:16",
                      project: "app", service: "db", containerPort: 5432, startedAt: 1699800000 },
                    { addresses: ["0.0.0.0"], actions: ["open", "copy", "stop"] }),
                listener(6379, "tcp", "local",
                    { kind: "unknown", guess: "Redis", guessFrom: "port" }),
                listener(8080, "tcp", "network",
                    { kind: "process", name: "python3", pid: 102, owned: true, verified: true,
                      start: 1699900001, startedAt: 1699900001,
                      command: "python3 -m http.server 8080", cwd: "/" },
                    { addresses: ["0.0.0.0", "::"], actions: ["open", "copy", "terminate", "kill"] }),
                listener(9999, "tcp", "local",
                    { kind: "process", name: "old", pid: 200, owned: false, verified: false,
                      start: 0, startedAt: 1699700000, command: "old-bin", cwd: "/opt/old" },
                    { actions: ["open", "copy"] }),
                listener(41641, "tcp", "overlay",
                    { kind: "unknown", guess: "Tailscale", guessFrom: "interface" },
                    { addresses: ["100.64.0.5"], interfaces: ["tailscale0"] }),
                listener(51820, "udp", "overlay",
                    { kind: "process", name: "wg", pid: 103, owned: true, verified: true,
                      start: 1699900002, startedAt: 1699900002,
                      command: "wg-quick up wg0", cwd: "/etc/wireguard" },
                    { addresses: ["100.90.0.14"], interfaces: ["wg0"], url: undefined,
                      actions: ["terminate", "kill"] })
            ]
        }
    }

    function applySample(p) {
        p.applyScan(JSON.stringify(samplePayload()))
    }

    function withConfig(p, overrides) {
        p.config = Object.assign({}, p.config, overrides)
    }

    function test_defaults_settings_and_scan_command() {
        var p = makePanel()
        compare(p.refreshSec, 5)
        compare(p.includeDocker, true)
        compare(p.includeUdp, false)
        compare(p.ignoredPorts, "53,631,5353")
        compare(p.iconAlert, "Network")
        compare(p.showSystem, true)
        compare(p.showGuesses, true)
        compare(p.confirmActions, true)
        compare(p.hiddenNames.length, 0)
        compare(p.scanCommand(), [wrapperPath, "--helper", portsScript, "scan", "--ignore=53,631,5353"])
        compare(p.dockerNote, "")

        // Empty portsScript selects native Rust in-process execution.
        p.portsScript = ""
        compare(p.scanCommand(), [wrapperPath, "scan", "--ignore=53,631,5353"])
        p.portsScript = portsScript

        p.config = {
            refreshIntervalSec: 10, iconAlert: "Network and VPN", ignoredPorts: "80,8000-8010",
            hiddenNames: "", showSystem: true, showGuesses: true,
            includeDocker: true, includeUdp: true, confirmActions: false
        }
        compare(p.refreshSec, 10)
        compare(p.iconAlert, "Network and VPN")
        compare(p.scanCommand(), [wrapperPath, "--helper", portsScript, "scan",
            "--ignore=80,8000-8010", "--udp"])
        compare(p.confirmActions, false)

        p.config = { refreshIntervalSec: 5, iconAlert: "Network", ignoredPorts: "53",
            hiddenNames: "", showSystem: true, showGuesses: true,
            includeDocker: false, includeUdp: false, confirmActions: true }
        compare(p.scanCommand()[5], "--no-docker")
        compare(p.scanCommand().indexOf("--udp"), -1)
    }

    function test_remote_docker_host_note_and_no_docker_flag() {
        var p = makePanel()
        p.dockerHost = "tcp://192.0.2.1:2375"
        compare(p.dockerIsLocal, false)
        compare(p.dockerNote, "Docker skipped: DOCKER_HOST isn't a local socket")
        compare(p.scanCommand()[5], "--no-docker")
        compare(p.statusLine, p.dockerNote)
        p.dockerHost = "unix:///run/user/1000/docker.sock"
        compare(p.dockerIsLocal, true)
        compare(p.dockerNote, "")
        compare(p.scanCommand().indexOf("--no-docker"), -1)
        p.dockerHost = ""
        p.dockerContext = "rootless"
        p.dockerConfig = "/tmp/cfg"
        compare(p.helperEnvironment, {
            PATH: "/usr/bin:/bin", LC_ALL: "C",
            DOCKER_CONTEXT: "rootless", DOCKER_CONFIG: "/tmp/cfg"
        })
        p.dockerHost = "tcp://x:1"
        compare(p.helperEnvironment, { PATH: "/usr/bin:/bin", LC_ALL: "C" })
        compare(p.hasCustomDockerEndpoint, false)
        p.dockerHost = "unix:///run/user/1000/docker.sock"
        compare(p.hasCustomDockerEndpoint, true)
        compare(p.usingDbusDaemon, false)
        p.dockerHost = ""
        p.dockerContext = "rootless"
        compare(p.hasCustomDockerEndpoint, true)
        compare(p.usingDbusDaemon, false)
        p.dockerContext = ""
        p.dockerConfig = ""
        compare(p.hasCustomDockerEndpoint, false)
        p.config = { refreshIntervalSec: 5, iconAlert: "Network", ignoredPorts: "53",
            hiddenNames: "", showSystem: true, showGuesses: true,
            includeDocker: false, includeUdp: false, confirmActions: true }
        p.dockerHost = "unix:///run/user/1000/docker.sock"
        compare(p.hasCustomDockerEndpoint, false)
        p.dockerHost = ""
        compare(p.dockerNote, "")
    }

    function test_flag_string_and_numeric_compatibility() {
        var p = makePanel()
        var cases = [
            [false, false], [0, false], [true, true], [1, true],
            ["false", false], ["off", false], ["no", false], ["0", false],
            [" FALSE ", false], ["Off", false], ["No", false],
            ["true", true], ["on", true], ["yes", true], ["1", true], ["", true]
        ]
        for (var i = 0; i < cases.length; i++) {
            p.config = Object.assign({}, p.config, { showSystem: cases[i][0] })
            compare(p.showSystem, cases[i][1], "flag input " + JSON.stringify(cases[i][0]))
        }
        var refreshCases = [
            [1, 2], [0, 5], ["abc", 5], [150, 120], [-3, 2], [2, 2], [120, 120],
            [" 10 ", 10], [null, 5], [undefined, 5], ["", 5]
        ]
        for (var j = 0; j < refreshCases.length; j++) {
            p.config = Object.assign({}, p.config, { refreshIntervalSec: refreshCases[j][0] })
            compare(p.refreshSec, refreshCases[j][1], "refresh input " + JSON.stringify(refreshCases[j][0]))
        }
        var alerts = ["Network", "Network and VPN", "Never", "bogus", ""]
        var expected = ["Network", "Network and VPN", "Never", "Network", "Network"]
        for (var k = 0; k < alerts.length; k++) {
            p.config = Object.assign({}, p.config, { iconAlert: alerts[k] })
            compare(p.iconAlert, expected[k])
        }
    }

    function test_apply_scan_parsing_and_row_preservation() {
        var p = makePanel()
        compare(p.scanned, false)
        compare(p.heroMeta(), "Scanning")
        compare(p.barTooltip(), "Ports")

        p.applyScan("not json")
        compare(p.scanned, true)
        compare(p.scanError, "Scan failed. Run cachy-ports ports scan to see why.")
        compare(p.barTooltip(), "Ports · Scan failed. Run cachy-ports ports scan to see why.")

        p.applyScan(JSON.stringify({ error: "boom" }))
        compare(p.scanError, "boom")
        compare(p.listeners.length, 0)

        p.applyScan(JSON.stringify({ scannedAt: -1, warnings: "x", listeners: [] }))
        compare(p.scanError, "")
        compare(p.scannedAt, 0)
        compare(p.warnings.length, 0)
        compare(p.heroMeta(), "Nothing listening")

        var payload = samplePayload()
        p.applyScan(JSON.stringify(payload))
        compare(p.scanError, "")
        compare(p.scannedAt, 1700000000)
        compare(p.warnings, ["first warning"])
        compare(p.listeners.length, 8)
        var firstRef = p.listeners

        p.applyScan(JSON.stringify(samplePayload()))
        compare(p.listeners, firstRef)
        var changed = samplePayload()
        changed.listeners.pop()
        p.applyScan(JSON.stringify(changed))
        verify(p.listeners !== firstRef)
        compare(p.listeners.length, 7)
    }

    function test_sections_filter_and_hidden_settings() {
        var p = makePanel()
        applySample(p)
        compare(p.shown.length, 8)
        compare(p.yours.map(function(l) { return l.port }), [3000, 8080, 51820])
        compare(p.containers.map(function(l) { return l.port }), [5432])
        compare(p.others.map(function(l) { return l.port }), [22, 6379, 9999, 41641])
        compare(p.ordered.map(function(l) { return l.port }),
                [3000, 8080, 51820, 5432, 22, 6379, 9999, 41641])

        p.query = "  8080 "
        compare(p.ordered.map(function(l) { return l.port }), [8080])
        p.query = "POSTGRES"
        compare(p.ordered.map(function(l) { return l.port }), [5432])
        p.query = "app db"
        compare(p.ordered.map(function(l) { return l.port }), [5432])
        p.query = "redis"
        compare(p.ordered.map(function(l) { return l.port }), [6379])
        p.query = "100.64.0.5"
        compare(p.ordered.map(function(l) { return l.port }), [41641])
        p.query = "tailscale0"
        compare(p.ordered.map(function(l) { return l.port }), [41641])
        p.query = "node server"
        compare(p.ordered.map(function(l) { return l.port }), [3000])
        p.query = "101"
        compare(p.ordered.map(function(l) { return l.port }), [3000])
        p.query = "nothing-like-this"
        compare(p.ordered.length, 0)
        p.query = ""

        p.query = "redis"
        withConfig(p, { showGuesses: false })
        compare(p.ordered.length, 0)
        p.query = ""
        withConfig(p, { showGuesses: true })

        withConfig(p, { hiddenNames: " Redis , ,TAILSCALE " })
        compare(p.hiddenNames, ["redis", "tailscale"])
        compare(p.ordered.map(function(l) { return l.port }),
                [3000, 8080, 51820, 5432, 22, 9999])
        withConfig(p, { showGuesses: false })
        compare(p.ordered.map(function(l) { return l.port }),
                [3000, 8080, 51820, 5432, 22, 6379, 9999, 41641])
        withConfig(p, { showGuesses: true })
        withConfig(p, { hiddenNames: "" })

        withConfig(p, { hiddenNames: "db" })
        compare(p.ordered.map(function(l) { return l.port }),
                [3000, 8080, 51820, 22, 6379, 9999, 41641])
        withConfig(p, { hiddenNames: "app" })
        compare(p.ordered.length, 8)
        withConfig(p, { hiddenNames: "" })

        withConfig(p, { showSystem: false })
        compare(p.ordered.map(function(l) { return l.port }), [3000, 8080, 51820, 5432])
        compare(p.shown.length, 4)
        withConfig(p, { showSystem: true })
    }

    function test_titles_meta_details_and_reach_text() {
        var p = makePanel()
        p.home = "/home/test"
        applySample(p)
        var byPort = {}
        p.listeners.forEach(function(l) { byPort[l.port] = l })

        compare(p.title(byPort[3000]), "node")
        compare(p.title(byPort[6379]), "Redis?")
        compare(p.title(byPort[22]), "SSH?")
        compare(p.title(byPort[5432]), "db")
        compare(p.meta(byPort[3000]), "~/proj  ·  PID 101")
        compare(p.meta(byPort[8080]), "PID 102")
        compare(p.meta(byPort[51820]), "UDP  ·  /etc/wireguard  ·  PID 103")
        compare(p.meta(byPort[5432]), "app/db")
        compare(p.meta(byPort[9999]), "/opt/old  ·  PID 200  ·  read-only")
        compare(p.meta(byPort[22]), "owner hidden  ·  127.0.0.1")
        compare(p.meta(listener(9000, "tcp", "local",
            { kind: "container", name: "web", image: "nginx", containerPort: 80 },
            { owner: { kind: "container", name: "web", image: "nginx", containerPort: 80 } })),
            "nginx  ·  → :80")

        compare(p.reachTag("network"), "LAN")
        compare(p.reachTag("overlay"), "VPN")
        compare(p.reachTag("local"), "")
        compare(p.reachSentence("network"), "reachable from the network")
        compare(p.reachSentence("overlay"), "reachable from VPN peers")
        compare(p.reachSentence("local"), "this machine only")
        compare(p.actionLabel(byPort[3000], "open"), "Open http://localhost:3000")
        compare(p.actionLabel(byPort[3000], "copy"), "Copy http://localhost:3000")
        compare(p.actionLabel(byPort[5432], "stop"), "Stop container")
        compare(p.actionLabel(byPort[3000], "kill"), "Force kill (SIGKILL)")
        compare(p.actionLabel(byPort[3000], "terminate"), "Terminate (SIGTERM)")
        compare(p.actionLabel(byPort[3000], "other"), "Terminate (SIGTERM)")

        compare(p.startedAgo(1699999990, 1700000000), "Started just now")
        compare(p.startedAgo(1699999940, 1700000000), "Started 1 minute ago")
        compare(p.startedAgo(1699999880, 1700000000), "Started 2 minutes ago")
        compare(p.startedAgo(1699996400, 1700000000), "Started 1 hour ago")
        compare(p.startedAgo(1699900000, 1700000000), "Started 1 day ago")
        compare(p.startedAgo(1699800000, 1700000000), "Started 2 days ago")
        compare(p.startedAgo(0, 1700000000), "")
        compare(p.startedAgo(1699900000, 0), "")

        compare(p.detail(byPort[3000]),
            "node server.js\nStarted 1 day ago\n127.0.0.1  ·  this machine only")
        compare(p.detail(byPort[5432]),
            "postgres:16\nStarted 2 days ago\nHost :5432 → container :5432\n0.0.0.0  ·  reachable from the network")
        compare(p.detail(byPort[6379]),
            "Owned by root or another user, so the process is hidden.\nPort 6379 is usually Redis.\n127.0.0.1  ·  this machine only")
        compare(p.detail(byPort[41641]),
            "Owned by root or another user, so the process is hidden.\nBound to tailscale0, so probably Tailscale's own.\n100.64.0.5 on tailscale0  ·  reachable from VPN peers")
        compare(p.detail(byPort[9999]),
            "old-bin\nStarted 3 days ago\nIt changed or exited during the scan, so it is read-only until the next one.\n127.0.0.1  ·  this machine only")

        withConfig(p, { showGuesses: false })
        compare(p.title(byPort[6379]), "Unknown")
        compare(p.detail(byPort[6379]).indexOf("usually"), -1)
        byPort[9999].owner.owned = false
        byPort[9999].owner.verified = true
        compare(p.detail(byPort[9999]).indexOf("Owned by another user, so it is read-only.") !== -1, true)
    }

    function test_service_and_app_enrichment_and_deduplication() {
        var p = makePanel()
        p.home = "/home/test"
        var enriched = {
            scannedAt: 1700000000,
            warnings: [],
            listeners: [
                listener(8888, "tcp", "local",
                    { kind: "process", name: "python", app: "worker_api.py", pid: 401,
                      owned: true, verified: true, start: 1699900000, startedAt: 1699900000,
                      command: "python worker_api.py", cwd: "/home/test/svc" },
                    { service: "HTTP Alt", actions: ["open", "copy", "terminate", "kill"] }),
                listener(27036, "tcp", "network",
                    { kind: "process", name: "steam", app: "Steam", pid: 402,
                      owned: true, verified: true, start: 1699900000, startedAt: 1699900000,
                      command: "steam", cwd: "/" },
                    { service: "Steam", actions: ["open", "copy", "terminate", "kill"] })
            ]
        }
        p.applyScan(JSON.stringify(enriched))
        var byPort = {}
        p.listeners.forEach(function(l) { byPort[l.port] = l })

        compare(p.title(byPort[8888]), "worker_api.py")
        compare(p.meta(byPort[8888]), "HTTP Alt  ·  python  ·  ~/svc  ·  PID 401")
        compare(p.detail(byPort[8888]).indexOf("Service: HTTP Alt") !== -1, true)

        // When service matches title (case-insensitive), meta does not repeat it.
        compare(p.title(byPort[27036]), "Steam")
        compare(p.meta(byPort[27036]), "PID 402")

        p.query = "worker_api"
        compare(p.ordered.map(function(l) { return l.port }), [8888])
        p.query = "http alt"
        compare(p.ordered.map(function(l) { return l.port }), [8888])
        p.query = ""

        withConfig(p, { hiddenNames: "worker_api.py" })
        compare(p.ordered.map(function(l) { return l.port }), [27036])
        withConfig(p, { hiddenNames: "http alt" })
        compare(p.ordered.map(function(l) { return l.port }), [27036])
    }

    function test_counts_alerting_hero_and_tooltip() {
        var p = makePanel()
        compare(p.alerting, false)
        compare(p.heroMeta(), "Scanning")
        compare(p.barTooltip(), "Ports")

        applySample(p)
        compare(p.networkCount, 2)
        compare(p.vpnCount, 2)
        compare(p.alerting, true)
        compare(p.heroMeta(), "2 on the network · 2 VPN only")
        compare(p.barTooltip(), "Ports · 8 listening · 2 on the network")

        p.config = Object.assign({}, p.config, { iconAlert: "Never" })
        compare(p.alerting, false)
        p.config = Object.assign({}, p.config, { iconAlert: "Network and VPN" })
        compare(p.alerting, true)
        p.config = Object.assign({}, p.config, { iconAlert: "Network" })
        p.query = "3000"
        compare(p.alerting, true)
        compare(p.barTooltip(), "Ports · 8 listening · 2 on the network")
        compare(p.heroMeta(), "2 on the network · 2 VPN only")
        p.query = ""

        p.config = Object.assign({}, p.config, { showSystem: false })
        compare(p.networkCount, 2)
        compare(p.vpnCount, 1)
        compare(p.heroMeta(), "2 on the network · 1 VPN only")
        compare(p.barTooltip(), "Ports · 4 listening · 2 on the network")
        p.config = Object.assign({}, p.config, { showSystem: true })

        withConfig(p, { hiddenNames: "python3,db,tailscale,wg" })
        compare(p.shown.map(function(l) { return l.port }),
                [22, 3000, 6379, 9999])
        compare(p.networkCount, 0)
        compare(p.vpnCount, 0)
        compare(p.alerting, false)
        compare(p.heroMeta(), "All local")
        compare(p.barTooltip(), "Ports · 4 listening")
        withConfig(p, { hiddenNames: "" })

        // Only a VPN listener: Network does not light, Network and VPN does.
        var vpnOnly = { scannedAt: 1, warnings: [], listeners: [
            listener(41641, "tcp", "overlay",
                { kind: "unknown", guess: "Tailscale", guessFrom: "interface" },
                { addresses: ["100.64.0.5"], interfaces: ["tailscale0"] })
        ] }
        p.applyScan(JSON.stringify(vpnOnly))
        compare(p.networkCount, 0)
        compare(p.vpnCount, 1)
        compare(p.alerting, false)
        compare(p.heroMeta(), "1 VPN only")
        compare(p.barTooltip(), "Ports · 1 listening")
        p.config = Object.assign({}, p.config, { iconAlert: "Network and VPN" })
        compare(p.alerting, true)

        p.applyScan(JSON.stringify({ scannedAt: 1, warnings: [], listeners: [] }))
        compare(p.heroMeta(), "Nothing listening")
        compare(p.barTooltip(), "Ports · 0 listening")

        applySample(p)
        withConfig(p, { hiddenNames: "node,python3,wg,db,ssh,redis,old,tailscale" })
        compare(p.shown.length, 0)
        compare(p.heroMeta(), "All hidden by settings")
        compare(p.barTooltip(), "Ports · 0 listening")
    }

    function test_cursor_follows_listener_key() {
        var p = makePanel()
        applySample(p)
        compare(p.cursorIndex, -1)
        compare(p.cursorListener, null)
        p.moveCursor(1)
        compare(p.cursorKey, p.ordered[0].key)
        compare(p.cursorIndex, 0)
        compare(p.cursorFromKeyboard, true)
        compare(p.cursorActive, true)
        p.moveCursor(1)
        compare(p.cursorIndex, 1)
        p.moveCursor(-5)
        compare(p.cursorIndex, 0)
        p.moveCursor(99)
        compare(p.cursorIndex, p.ordered.length - 1)
        var lastKey = p.cursorKey

        var payload = samplePayload()
        payload.listeners.unshift(listener(1, "tcp", "local",
            { kind: "unknown", guess: "x", guessFrom: "port" }))
        p.applyScan(JSON.stringify(payload))
        compare(p.cursorKey, lastKey)
        compare(p.cursorListener.port, 41641)

        p.pointAt(p.ordered[1].key)
        compare(p.cursorFromKeyboard, false)
        compare(p.cursorActive, true)
        compare(p.cursorListener.port, 8080)

        p.cursorKey = "missing-key"
        compare(p.cursorIndex, -1)
        compare(p.cursorListener, null)
        p.moveCursor(-1)
        compare(p.cursorKey, p.ordered[p.ordered.length - 1].key)
    }

    function test_safe_url_and_actions() {
        var p = makePanel()
        applySample(p)
        var calls = []
        p.execDetachedOverride = function(argv) { calls.push(argv) }
        var host = Qt.createQmlObject('import QtQuick; QtObject { property bool expanded: true }', testCase)
        p.expandedHost = host
        var node = p.listeners.filter(function(l) { return l.port === 3000 })[0]
        var db = p.listeners.filter(function(l) { return l.port === 5432 })[0]

        compare(p.safeUrl("http://localhost:3000"), true)
        compare(p.safeUrl("https://localhost:8443"), true)
        compare(p.safeUrl("http://127.0.0.1:80"), true)
        compare(p.safeUrl("https://192.168.1.1:443"), true)
        compare(p.safeUrl("http://[::1]:8080"), true)
        compare(p.safeUrl("http://999.1.1.1:80"), false)
        compare(p.safeUrl("http://localhost:0"), false)
        compare(p.safeUrl("http://localhost:70000"), false)
        compare(p.safeUrl("http://example.com:3000"), false)
        compare(p.safeUrl("javascript:alert(1)"), false)
        compare(p.safeUrl("http://localhost"), false)
        compare(p.safeUrl(""), false)

        p.perform(node, "stop")
        compare(calls.length, 0)
        p.perform(null, "open")
        compare(calls.length, 0)

        var bad = Object.assign({}, node, { url: "http://example.com:3000" })
        p.perform(bad, "open")
        p.perform(bad, "copy")
        compare(calls.length, 0)
        compare(p.notice, "")

        p.perform(node, "copy")
        compare(calls.length, 1)
        compare(calls[0], ["/usr/bin/wl-copy", "http://localhost:3000"])
        compare(p.notice, "Copied http://localhost:3000")
        compare(p.noticeIsError, false)
        compare(host.expanded, true)

        p.perform(node, "open")
        compare(calls.length, 2)
        compare(calls[1], ["/usr/bin/xdg-open", "http://localhost:3000"])
        compare(host.expanded, false)

        host.expanded = true
        var dlg = Qt.createQmlObject(
            'import QtQuick; QtObject { property bool opened: false; property string message: ""; property string confirmText: ""; property int selectedIndex: 1 }',
            testCase)
        p.confirmDialog = dlg
        p.perform(node, "terminate")
        compare(dlg.opened, true)
        compare(dlg.selectedIndex, 0)
        compare(dlg.confirmText, "Terminate")
        compare(dlg.message, "Terminate node (PID 101) on :3000?")
        compare(p.pending.action, "terminate")
        p.cancelPending()
        compare(dlg.opened, false)
        compare(p.pending, null)

        p.perform(node, "kill")
        compare(dlg.opened, true)
        compare(dlg.confirmText, "Kill")
        compare(dlg.message, "Force kill node (PID 101)? It gets no chance to clean up.")
        dlg.opened = false
        p.pending = null

        p.perform(db, "stop")
        compare(dlg.opened, true)
        compare(dlg.confirmText, "Stop")
        compare(dlg.message, "Stop container db? It stops serving :5432.")
        dlg.opened = false
        p.pending = null

        p.busyKey = node.key
        p.perform(node, "open")
        compare(calls.length, 2)
        p.busyKey = ""

        // Invalid identities are refused before the helper runs.
        p.pending = { listener: Object.assign({}, db, { owner: Object.assign({}, db.owner, { id: "not-hex" }) }), action: "stop" }
        p.runPending()
        compare(p.notice, "Refusing an unexpected container id.")
        compare(p.noticeIsError, true)
        compare(p.busyKey, "")
        p.pending = { listener: Object.assign({}, node, { owner: Object.assign({}, node.owner, { pid: 1 }) }), action: "terminate" }
        p.runPending()
        compare(p.notice, "Refusing an unexpected process identity.")
        compare(p.noticeIsError, true)
        compare(p.busyKey, "")
    }

    function test_notice_and_status_line_priority() {
        var p = makePanel()
        applySample(p)
        compare(p.statusLine, "first warning")
        p.applyScan(JSON.stringify({ scannedAt: 1700000000, warnings: [], listeners: samplePayload().listeners }))
        compare(p.statusLine, "")
        p.dockerHost = "tcp://x:2375"
        compare(p.statusLine, p.dockerNote)
        p.say("Action done", false)
        compare(p.statusLine, "Action done")
        compare(p.noticeIsError, false)
        p.say("Action failed", true)
        compare(p.statusLine, "Action failed")
        compare(p.noticeIsError, true)
        tryVerify(function() { return p.notice === "" }, 6000)
        compare(p.statusLine, p.dockerNote)
    }

    function test_setting_updated_preserves_external_config_host() {
        var p = makePanel(undefined, { hasExternalConfigHost: true })
        var updates = []
        p.execDetachedOverride = function(_argv) {}
        p.settingUpdated.connect(function(key, value) { updates.push([key, value]) })

        var originalRef = p.config
        p.ignorePort(8080)
        p.hideName("redis")

        // Declarative config binding owned by main.qml must remain untouched.
        compare(p.config, originalRef)
        compare(updates.length, 2)
        compare(updates[0], ["ignoredPorts", "53,631,5353,8080"])
        compare(updates[1], ["hiddenNames", "redis"])
    }
}
