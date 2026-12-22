import QtQuick
import QtQuick.Window
import Cachy.PortDoctor 1.0
import qs.Commons
import qs.Commons as Commons

// Port Doctor — native CachyOS/KDE frontend (v0.5.0).
Window {
  id: root
  title: "Port Doctor"
  visible: true
  width: 1280
  height: 820
  minimumWidth: 1080
  minimumHeight: 680
  color: DoctorPalette.background

  // ------------------------------------------------------------- model

  readonly property string scannerPath: appHost.scannerPath
  readonly property int pollMs: {
    var v = Number(hostConfig.scanIntervalSec)
    return (isFinite(v) && v >= 30 && v <= 3600 ? Math.round(v) : 300) * 1000
  }

  property var hostsAll: []          // online rows + offline baseline rows
  property var lastSeen: ({})        // ip -> ISO timestamp last observed
  property var hostCache: ({})       // ip -> last full record
  property var lanNetwork: ({})
  property var lanStats: ({})
  property var lanIdentity: ({})
  property var controllerInfo: ({})
  property var sourcesInfo: []
  property string lanScannedAt: ""
  property bool lanFailed: false
  property string profile: "standard"
  property var history: []
  property var newIps: ({})
  property var _prevPortKeys: ({})

  property var listeners: []
  property var connections: []
  property var machineStats: ({})
  property string machineScannedAt: ""
  property bool machineFailed: false
  property string machineHostname: ""
  property var machineIdentity: ({})
  property string _listenersText: ""
  property string _connectionsText: ""

  property var rulesData: ({})
  property string actionNotice: ""
  property bool actionNoticeIsError: false
  property string _pendingDoneText: ""

  readonly property bool scanning: lanProcess.running
  readonly property bool testingSources: sourcesProcess.running
  readonly property int onlineCount: lanStats.hostsUp || 0
  readonly property int openPorts: lanStats.openPorts || 0

  readonly property bool trayActive: root.hostsAll.length > 0 || root.scanning
  readonly property string trayTooltip: root.scanning
    ? "Port Doctor · scanning " + (root.lanNetwork.cidr || "network") + "…"
    : (root.lanFailed
      ? "Port Doctor · scan failed"
      : "Port Doctor · " + root.onlineCount + " hosts · " + root.openPorts + " open ports")

  onTrayActiveChanged: appHost.trayActive = trayActive
  onTrayTooltipChanged: appHost.trayTooltip = trayTooltip

  Connections {
    target: hostConfig
    function onThemeModeChanged() {
      Commons.Color.themeMode = hostConfig.themeMode
      Style.themeMode = hostConfig.themeMode
    }
    function onPreferredInterfaceChanged() {
      root.rescanLan()
    }
    function onFirewallCheckChanged() {
      root.rescanMachine()
      root.rescanLan()
    }
  }

  function closeWindow() {
    if (appHost.trayAvailable) root.hide()
    else Qt.quit()
  }

  onClosing: function(close) {
    if (!appHost.trayAvailable) {
      close.accepted = true
      Qt.quit()
      return
    }
    close.accepted = false
    root.hide()
  }

  onVisibleChanged: if (visible) root.rescanMachine()

  Connections {
    target: appHost

    function onToggleWindowRequested() {
      if (root.visible) {
        root.hide()
      } else {
        root.show()
        root.raise()
        root.requestActivate()
      }
    }

    function onRescanRequested() {
      root.rescanLan()
    }

    function onActivateRequested(page, search) {
      if (page && String(page) !== "") appView.page = String(page)
      if (search !== undefined && search !== null && String(search) !== "")
        appView.searchText = String(search)
      root.show()
      root.raise()
      root.requestActivate()
    }
  }

  function showNotice(msg, isErr) {
    root.actionNotice = String(msg || "")
    root.actionNoticeIsError = !!isErr
    noticeClearTimer.restart()
  }

  function reloadRules() {
    try {
      var parsed = JSON.parse(appHost.readRulesJson())
      root.rulesData = (parsed && typeof parsed === "object") ? parsed : ({})
    } catch (e) {
      root.rulesData = ({})
    }
  }

  function suppressWatchFinding(ip, port) {
    var next = JSON.parse(JSON.stringify(root.rulesData || {}))
    if (!next.version) next.version = 1
    if (!next.watch || typeof next.watch !== "object") next.watch = {}
    if (!Array.isArray(next.watch.suppress)) next.watch.suppress = []
    var exists = false
    for (var i = 0; i < next.watch.suppress.length; i++) {
      var s = next.watch.suppress[i]
      if (String(s.ip || "") === String(ip) && Number(s.port) === Number(port)) {
        exists = true
        break
      }
    }
    if (!exists) {
      next.watch.suppress.push({ ip: String(ip), port: Number(port), reason: "Suppressed in UI" })
    }
    var err = appHost.saveRulesJson(JSON.stringify(next))
    if (err !== "") {
      root.showNotice("Could not save rules.json: " + err, true)
    } else {
      root.reloadRules()
      root.showNotice("Suppressed " + ip + ":" + port + " in rules.json", false)
    }
  }

  function scannerCommand(mode) {
    if (root.scannerPath.endsWith(".py")) {
      return ["/usr/bin/python3", "-I", "-B", root.scannerPath, mode]
    }
    var cmd = [root.scannerPath, "doctor", mode]
    if ((mode === "lan" || mode === "lan-quick") && String(hostConfig.preferredInterface || "") !== "") {
      cmd.push("--interface")
      cmd.push(String(hostConfig.preferredInterface))
    }
    return cmd
  }

  function rescanLan() {
    if (!lanProcess.running) {
      lanProcess.command = root.scannerCommand(profile === "quick" ? "lan-quick" : "lan")
      lanProcess.running = true
    }
  }

  function rescanMachine() {
    if (!machineProcess.running) machineProcess.running = true
  }

  function testSources() {
    if (root.scannerPath.endsWith(".py") || sourcesProcess.running) return
    sourcesProcess.command = [root.scannerPath, "doctor", "test-sources"]
    sourcesProcess.running = true
  }

  function runPortAction(req) {
    if (!req || actionProcess.running || root.scannerPath.endsWith(".py")) return
    var kind = String(req.kind || "")
    var cmd = []
    if (kind === "signal") {
      var sig = req.signal === "kill" ? "kill" : "term"
      cmd = [root.scannerPath, "ports", "signal",
             "--pid", String(req.pid), "--start", String(req.start), "--signal", sig]
      root._pendingDoneText = "Sent " + (sig === "kill" ? "SIGKILL" : "SIGTERM")
        + " to " + String(req.label || ("PID " + req.pid))
    } else if (kind === "stop") {
      cmd = [root.scannerPath, "ports", "stop", "--container", String(req.containerId)]
      root._pendingDoneText = "Stopped container " + String(req.label || "")
    } else if (kind === "unit") {
      var act = req.action === "restart" ? "restart" : "stop"
      cmd = [root.scannerPath, "ports", "unit", "--unit", String(req.unit), "--action", act]
      root._pendingDoneText = (act === "restart" ? "Restarted " : "Stopped ") + String(req.unit)
    } else {
      return
    }
    actionProcess.command = cmd
    actionProcess.running = true
  }

  CachyProcess {
    id: lanProcess
    running: false
    command: root.scannerCommand("lan")
    stdout: StdioCollector {
      waitForEnd: true
      onStreamFinished: root.applyLan(text)
    }
    stderr: StdioCollector {
      waitForEnd: true
      onStreamFinished: if (text.trim() !== "") console.warn("port-doctor", text.trim())
    }
  }

  Timer {
    interval: 16000
    repeat: false
    running: lanProcess.running
    onTriggered: {
      lanFailed = true
      lanProcess.signal(9)
    }
  }

  CachyProcess {
    id: machineProcess
    running: false
    command: root.scannerCommand("machine")
    stdout: StdioCollector {
      waitForEnd: true
      onStreamFinished: root.applyMachine(text)
    }
    stderr: StdioCollector {
      waitForEnd: true
      onStreamFinished: if (text.trim() !== "") console.warn("port-doctor", text.trim())
    }
  }

  Timer {
    interval: 5000
    repeat: false
    running: machineProcess.running
    onTriggered: {
      machineFailed = true
      machineProcess.signal(9)
    }
  }

  CachyProcess {
    id: sourcesProcess
    running: false
    stdout: StdioCollector {
      waitForEnd: true
      onStreamFinished: {
        try {
          var arr = JSON.parse(String(text || "[]"))
          if (Array.isArray(arr)) {
            root.sourcesInfo = arr
            root.showNotice("Checked " + arr.length + " network sources", false)
          }
        } catch (e) {
          root.showNotice("Source check failed", true)
        }
      }
    }
  }

  CachyProcess {
    id: actionProcess
    running: false
    stdout: StdioCollector {
      waitForEnd: true
      onStreamFinished: {
        var payload = null
        try { payload = JSON.parse(String(text || "")) } catch (e) { payload = null }
        if (payload && payload.ok === true) {
          root.showNotice(root._pendingDoneText || "Done", false)
          actionSettleTimer.restart()
        } else {
          root.showNotice(payload && payload.error ? String(payload.error) : "Action failed", true)
        }
      }
    }
  }

  Timer {
    id: actionSettleTimer
    interval: 700
    onTriggered: {
      root.rescanMachine()
      root.rescanLan()
    }
  }

  Timer {
    id: noticeClearTimer
    interval: 5000
    onTriggered: root.actionNotice = ""
  }

  Timer {
    interval: root.pollMs
    running: true
    repeat: true
    triggeredOnStart: true
    onTriggered: root.rescanLan()
  }

  Timer {
    interval: 2500
    running: root.visible
    repeat: true
    triggeredOnStart: true
    onTriggered: root.rescanMachine()
  }

  function applyLan(text) {
    var payload
    try {
      payload = JSON.parse(String(text || ""))
    } catch (e) {
      lanFailed = true
      return
    }
    if (!payload || !payload.hosts) { lanFailed = true; return }
    if (payload.error) { lanFailed = true; return }
    lanFailed = false
    lanScannedAt = String(payload.scannedAt || "")
    lanNetwork = payload.network || ({})
    lanStats = payload.stats || ({})
    lanIdentity = payload.identity || ({})
    controllerInfo = payload.controller || ({})
    if (Array.isArray(payload.sources)) sourcesInfo = payload.sources

    var incoming = payload.hosts
    var seen = {}
    var fresh = {}
    var addedHosts = []
    var removedHosts = []
    var nextPortKeys = {}
    var addedPorts = []
    var removedPorts = []

    var hadBaseline = false
    var prevOnline = {}
    for (var idx = 0; idx < hostsAll.length; idx++) {
      if (hostsAll[idx].online) prevOnline[String(hostsAll[idx].ip)] = true
    }
    for (var k in lastSeen) hadBaseline = true

    for (var i = 0; i < incoming.length; i++) {
      var h = incoming[i]
      var ip = String(h.ip || "")
      if (ip === "") continue
      h.online = true
      h.lastSeen = lanScannedAt
      seen[ip] = true
      if (hadBaseline && !lastSeen[ip]) {
        fresh[ip] = true
        addedHosts.push(ip)
      }
      var ps = h.ports || []
      for (var pIdx = 0; pIdx < ps.length; pIdx++) {
        var pk = ip + ":" + ps[pIdx].port
        nextPortKeys[pk] = true
        if (hadBaseline && !_prevPortKeys[pk]) addedPorts.push(pk)
      }
      lastSeen[ip] = lanScannedAt
      hostCache[ip] = h
    }

    if (hadBaseline) {
      for (var prevIp in prevOnline) {
        if (!seen[prevIp]) removedHosts.push(prevIp)
      }
      for (var oldPk in _prevPortKeys) {
        if (!nextPortKeys[oldPk]) removedPorts.push(oldPk)
      }
    }
    _prevPortKeys = nextPortKeys

    var merged = []
    for (var j = 0; j < incoming.length; j++) merged.push(incoming[j])
    var expiryMs = 2 * 3600 * 1000
    var nowMs = Date.now()
    for (var knownIp in lastSeen) {
      if (seen[knownIp]) continue
      var seenMs = new Date(lastSeen[knownIp]).getTime()
      if (isNaN(seenMs) || nowMs - seenMs > expiryMs) {
        delete lastSeen[knownIp]
        delete hostCache[knownIp]
        continue
      }
      var prior = hostCache[knownIp] || {}
      merged.push({
        ip: knownIp,
        hostname: String(prior.hostname || ""),
        alias: String(prior.alias || ""),
        note: String(prior.note || ""),
        mac: String(prior.mac || ""),
        macPrivate: !!prior.macPrivate,
        vendor: String(prior.vendor || ""),
        type: String(prior.type || "unknown"),
        isSelf: !!prior.isSelf, isGateway: !!prior.isGateway,
        via: String(prior.via || "scan"), latencyMs: null, ports: [],
        mdnsServices: prior.mdnsServices || [],
        network: String(prior.network || ""),
        vlan: (prior.vlan !== undefined && prior.vlan !== null) ? prior.vlan : null,
        remoteNet: !!prior.remoteNet,
        online: false, lastSeen: lastSeen[knownIp]
      })
    }
    merged.sort(function(a, b) {
      var pa = String(a.ip).split("."), pb = String(b.ip).split(".")
      for (var o = 0; o < 4; o++) {
        var d = (parseInt(pa[o], 10) || 0) - (parseInt(pb[o], 10) || 0)
        if (d !== 0) return d
      }
      return 0
    })
    newIps = fresh
    hostsAll = merged
    lastSeen = lastSeen
    hostCache = hostCache

    // Optional KDE desktop notification when enabled and baseline changed.
    if (hadBaseline && hostConfig.notificationsEnabled && (addedHosts.length > 0 || addedPorts.length > 0)) {
      var bits = []
      if (addedHosts.length > 0) bits.push("+" + addedHosts.length + " host(s): " + addedHosts.slice(0, 3).join(", "))
      if (addedPorts.length > 0) bits.push("+" + addedPorts.length + " port(s): " + addedPorts.slice(0, 3).join(", "))
      appHost.sendNotification("Network change detected", bits.join(" · "), 1)
    }

    var entry = {
      at: lanScannedAt,
      profile: String(payload.profile || profile),
      hostsUp: lanStats.hostsUp || 0,
      openPorts: lanStats.openPorts || 0,
      scanMs: lanStats.scanMs || 0,
      addedHosts: addedHosts,
      removedHosts: removedHosts,
      addedPorts: addedPorts,
      removedPorts: removedPorts
    }
    var next = history.slice()
    next.unshift(entry)
    history = next.slice(0, 30)
  }

  function applyMachine(text) {
    var payload
    try {
      payload = JSON.parse(String(text || ""))
    } catch (e) {
      machineFailed = true
      return
    }
    if (!payload || !payload.listeners) { machineFailed = true; return }
    if (payload.error) { machineFailed = true; return }
    machineFailed = false
    machineScannedAt = String(payload.scannedAt || "")
    machineHostname = String(payload.hostname || "")
    machineIdentity = payload.identity || ({})
    machineStats = payload.stats || ({})

    // Diff-aware assignment avoids tearing down MachineView delegates every 2.5 s.
    var nextListeners = JSON.stringify(payload.listeners)
    if (nextListeners !== _listenersText) {
      _listenersText = nextListeners
      listeners = payload.listeners
    }
    var conns = payload.connections || []
    var nextConns = JSON.stringify(conns)
    if (nextConns !== _connectionsText) {
      _connectionsText = nextConns
      connections = conns
    }
  }

  // ------------------------------------------------------------- window

  AppView {
    id: appView
    anchors.fill: parent
    fontMono: Style.font.family
    hosts: root.hostsAll
    network: root.lanNetwork
    identity: String(root.lanIdentity.hostname || "") !== ""
      ? root.lanIdentity : root.machineIdentity
    controller: root.controllerInfo
    sources: root.sourcesInfo
    testingSources: root.testingSources
    rulesData: root.rulesData
    scannedAt: root.lanScannedAt
    scanning: root.scanning
    scanFailed: root.lanFailed
    profile: root.profile
    history: root.history
    newIps: root.newIps
    listeners: root.listeners
    connections: root.connections
    machineHostname: root.machineHostname
    machineScannedAt: root.machineScannedAt
    machineFailed: root.machineFailed
    noticeText: root.actionNotice
    noticeIsError: root.actionNoticeIsError
    onProfileSelected: function(profile) { root.profile = profile }
    onRescanRequested: root.rescanLan()
    onRescanMachineRequested: root.rescanMachine()
    onCloseRequested: root.closeWindow()
    onPortActionRequested: function(req) { root.runPortAction(req) }
    onTestSourcesRequested: root.testSources()
    onSuppressFindingRequested: function(ip, port) { root.suppressWatchFinding(ip, port) }
    onNoticeRequested: function(msg, isErr) { root.showNotice(msg, isErr) }
  }

  function setPage(page) {
    appView.page = page
  }

  Component.onCompleted: {
    Commons.Color.themeMode = hostConfig.themeMode
    Style.themeMode = hostConfig.themeMode
    appHost.trayActive = trayActive
    appHost.trayTooltip = trayTooltip
    root.reloadRules()
    root.rescanLan()
    if (root.visible) root.rescanMachine()
  }
}
