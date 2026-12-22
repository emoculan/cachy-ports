import QtQuick
import QtQuick.Controls
import qs.Commons
import qs.Commons as Commons
import qs.Ui

// Port Doctor main layout: navigation rail, streamlined header, live age clock,
// persistent failure banner, confirmation dialog, toast notices, and page router.
Rectangle {
  id: root
  color: DoctorPalette.background

  property string fontMono: Style.font.family

  property var hosts: []
  property var network: ({})
  property var identity: ({})
  property var controller: ({})
  property var sources: []
  property bool testingSources: false
  property var rulesData: ({})
  property string scannedAt: ""
  property bool scanning: false
  property bool scanFailed: false
  property string profile: "standard"
  property var history: []
  property var newIps: ({})

  property var listeners: []
  property var connections: []
  property string machineHostname: ""
  property string machineScannedAt: ""
  property bool machineFailed: false

  property string noticeText: ""
  property bool noticeIsError: false

  signal rescanRequested
  signal rescanMachineRequested
  signal closeRequested
  signal profileSelected(string profile)
  signal portActionRequested(var request)
  signal testSourcesRequested
  signal suppressFindingRequested(string ip, int port)
  signal noticeRequested(string msg, bool isErr)

  property string page: "topology"
  property string topoMode: "map"
  property string searchText: ""
  property string selectedIp: ""
  property int ageTick: 0
  property var pendingAction: null

  readonly property string selfName: String(identity.label || identity.hostname || machineHostname || "")

  // Live 15-second tick keeps "just now / 1m ago" labels fresh while window is open.
  Timer {
    interval: 15000
    running: root.visible
    repeat: true
    onTriggered: root.ageTick += 1
  }

  function requestAction(req) {
    if (!req) return
    if (req.kind === "open") {
      if (typeof appHost !== "undefined" && appHost) {
        if (!appHost.openUrl(req.url)) root.noticeRequested("Refused unsafe URL", true)
      }
      return
    }
    if (req.kind === "copy") {
      if (typeof appHost !== "undefined" && appHost) {
        appHost.copyText(req.text)
        root.noticeRequested("Copied " + (req.label || req.text), false)
      }
      return
    }
    // Destructive actions ask confirmation first.
    root.pendingAction = req
    confirmOverlay.message = String(req.confirmMessage || "Confirm this action?")
    confirmOverlay.confirmText = String(req.confirmText || "Confirm")
    confirmOverlay.selectedIndex = 0
    confirmOverlay.opened = true
  }

  function exportCurrentPage(fmt) {
    if (typeof appHost === "undefined" || !appHost) return
    var data = null
    var base = "cachy-ports-" + root.page
    if (root.page === "ports") data = portsView.rows
    else if (root.page === "machine") data = { listeners: root.listeners, connections: root.connections }
    else if (root.page === "history") data = root.history
    else data = root.visibleHosts

    var text = ""
    var ext = fmt === "csv" ? "csv" : "json"
    if (ext === "json") {
      text = JSON.stringify(data, null, 2) + "\n"
    } else if (Array.isArray(data)) {
      if (root.page === "ports") {
        var lines = ["port,proto,service,app,class,ip,device"]
        for (var i = 0; i < data.length; i++) {
          var r = data[i]
          lines.push([r.port, r.proto, r.service, r.app || r.container || r.process, r.klass, r.ip, r.name]
            .map(function(v) { return '"' + String(v || "").replace(/"/g, '""') + '"' }).join(","))
        }
        text = lines.join("\n") + "\n"
      } else {
        var dlines = ["ip,hostname,alias,vendor,type,online,ports"]
        for (var j = 0; j < data.length; j++) {
          var h = data[j]
          var ps = (h.ports || []).map(function(p) { return p.port }).join(";")
          dlines.push([h.ip, h.hostname, h.alias, h.vendor, h.type, h.online, ps]
            .map(function(v) { return '"' + String(v || "").replace(/"/g, '""') + '"' }).join(","))
        }
        text = dlines.join("\n") + "\n"
      }
    } else {
      text = JSON.stringify(data, null, 2) + "\n"
      ext = "json"
    }
    var saved = appHost.exportText(base + "." + ext, text)
    if (saved !== "") root.noticeRequested("Exported to " + saved, false)
    else root.noticeRequested("Export failed", true)
  }

  focus: true
  Keys.onEscapePressed: {
    if (confirmOverlay.opened) {
      confirmOverlay.opened = false
      root.pendingAction = null
    } else if (root.searchText !== "") {
      root.searchText = ""
      topBar.clearSearch()
      root.forceActiveFocus()
    } else if (root.selectedIp !== "" && root.page === "topology") {
      root.selectedIp = ""
    } else {
      root.closeRequested()
    }
  }
  Keys.onPressed: function(event) {
    if (confirmOverlay.opened && confirmOverlay.handleKey(event)) {
      event.accepted = true
      return
    }
    if ((event.modifiers & Qt.ControlModifier) && event.key === Qt.Key_F) {
      topBar.focusSearch()
      event.accepted = true
    } else if ((event.modifiers & Qt.ControlModifier) && event.key === Qt.Key_R) {
      root.rescanRequested()
      event.accepted = true
    }
  }

  readonly property var visibleHosts: {
    var q = searchText.trim().toLowerCase()
    if (q === "") return hosts
    var out = []
    for (var i = 0; i < hosts.length; i++) {
      var h = hosts[i]
      var hay = (String(h.ip) + " " + String(h.hostname || "") + " "
                 + String(h.alias || "") + " " + String(h.note || "") + " "
                 + String(h.vendor || "") + " " + String(h.type || "") + " "
                 + String(h.network || "") + " " + String(h.via || "")).toLowerCase()
      var ports = h.ports || []
      for (var j = 0; j < ports.length; j++)
        hay += " " + ports[j].port + " " + String(ports[j].service || "").toLowerCase()
          + " " + String(ports[j].app || "").toLowerCase()
          + " " + String(ports[j].process || "").toLowerCase()
          + " " + String(ports[j].container || "").toLowerCase()
          + " " + String(ports[j].unit || "").toLowerCase()
      if (hay.indexOf(q) >= 0) out.push(h)
    }
    return out
  }

  readonly property var onlineHosts: {
    var out = []
    for (var i = 0; i < hosts.length; i++) if (hosts[i].online) out.push(hosts[i])
    return out
  }

  readonly property var onlineVisibleHosts: {
    var out = []
    for (var i = 0; i < visibleHosts.length; i++)
      if (visibleHosts[i].online) out.push(visibleHosts[i])
    return out
  }

  readonly property int totalOpenPorts: {
    var n = 0
    for (var i = 0; i < onlineHosts.length; i++) n += (onlineHosts[i].ports || []).length
    return n
  }

  readonly property int networkCount: {
    var seen = {}
    var n = 0
    for (var i = 0; i < hosts.length; i++) {
      var name = String(hosts[i].network || "")
      if (name !== "" && !seen[name]) { seen[name] = true; n++ }
    }
    return Math.max(1, n)
  }

  Row {
    anchors.fill: parent

    Sidebar {
      id: sidebar
      width: root.width < 940 ? 56 : (root.width < 1160 ? 184 : 212)
      height: parent.height
      fontMono: root.fontMono
      page: root.page
      profile: root.profile
      lastScanAt: root.scannedAt
      ageTick: root.ageTick
      scanning: root.scanning
      compact: root.width < 1160
      rail: root.width < 940
      selfName: root.selfName
      watchCount: watchView.findings.length
      onNavigate: function(page) { root.page = page }
      onProfileSelected: function(profile) { root.profileSelected(profile) }
      onScanRequested: root.rescanRequested()
    }

    Rectangle {
      width: 1
      height: parent.height
      color: DoctorPalette.border
    }

    Column {
      width: parent.width - sidebar.width - 1
      height: parent.height

      TopBar {
        id: topBar
        width: parent.width
        fontMono: root.fontMono
        network: root.network
        hostsOnline: root.onlineHosts.length
        hostsTotal: root.hosts.length
        openPorts: root.totalOpenPorts
        networkCount: root.networkCount
        scannedAt: root.scannedAt
        ageTick: root.ageTick
        scanning: root.scanning
        page: root.page
        topoMode: root.topoMode
        searchText: root.searchText
        onSearchEdited: function(text) { root.searchText = text }
        onTopoModeSelected: function(mode) { root.topoMode = mode }
        onNavigate: function(page) { root.page = page }
        onRescanRequested: root.rescanRequested()
        onExportRequested: function(fmt) { root.exportCurrentPage(fmt) }
        onInterfaceSelected: function(ifname) {
          if (typeof hostConfig !== "undefined" && hostConfig)
            hostConfig.setPreferredInterface(ifname)
        }
      }

      Rectangle {
        width: parent.width
        height: 1
        color: DoctorPalette.border
      }

      // Scan progress line under the header.
      Rectangle {
        visible: root.scanning
        width: parent.width
        height: 2
        color: DoctorPalette.alpha(DoctorPalette.accent, 0.18)
        Rectangle {
          id: progressRunner
          width: parent.width * 0.28
          height: 2
          color: DoctorPalette.accent
          SequentialAnimation on x {
            running: root.scanning
            loops: Animation.Infinite
            NumberAnimation { from: 0; to: progressRunner.parent.width - progressRunner.width; duration: Style.duration(1100); easing.type: Easing.InOutQuad }
            NumberAnimation { to: 0; duration: Style.duration(1100); easing.type: Easing.InOutQuad }
          }
        }
      }

      // Persistent LAN scan failure banner (keeps last good view visible below).
      Rectangle {
        id: failedBanner
        visible: root.scanFailed
        width: parent.width
        height: 34
        color: DoctorPalette.alpha(DoctorPalette.red, 0.12)
        border.width: 0

        Rectangle {
          anchors.left: parent.left
          anchors.right: parent.right
          anchors.bottom: parent.bottom
          height: 1
          color: DoctorPalette.alpha(DoctorPalette.red, 0.35)
        }

        Row {
          anchors.left: parent.left
          anchors.leftMargin: 18
          anchors.verticalCenter: parent.verticalCenter
          spacing: 10

          Text {
            textFormat: Text.PlainText
            text: "Last network scan failed — showing previous snapshot."
            color: DoctorPalette.text
            font.family: DoctorPalette.sans
            font.pixelSize: Style.font.caption
            anchors.verticalCenter: parent.verticalCenter
          }
        }

        Rectangle {
          anchors.right: parent.right
          anchors.rightMargin: 16
          anchors.verticalCenter: parent.verticalCenter
          width: retryLbl.implicitWidth + 18
          height: 22
          radius: DoctorPalette.radius
          color: retryHover.containsMouse ? DoctorPalette.alpha(DoctorPalette.red, 0.28) : DoctorPalette.alpha(DoctorPalette.red, 0.14)
          border.width: 1
          border.color: DoctorPalette.red

          Text {
            id: retryLbl
            textFormat: Text.PlainText
            anchors.centerIn: parent
            text: "Retry"
            color: DoctorPalette.text
            font.family: DoctorPalette.sans
            font.pixelSize: Style.font.caption
            font.bold: true
          }
          MouseArea {
            id: retryHover
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: root.rescanRequested()
          }
        }
      }

      // Toast notice banner for actions & exports.
      Rectangle {
        id: noticeBanner
        visible: root.noticeText !== ""
        width: parent.width
        height: 30
        color: root.noticeIsError ? DoctorPalette.alpha(DoctorPalette.red, 0.16) : DoctorPalette.alpha(DoctorPalette.accent, 0.08)

        Rectangle {
          anchors.left: parent.left
          anchors.right: parent.right
          anchors.bottom: parent.bottom
          height: 1
          color: root.noticeIsError ? DoctorPalette.alpha(DoctorPalette.red, 0.35) : DoctorPalette.border
        }

        Text {
          textFormat: Text.PlainText
          anchors.left: parent.left
          anchors.leftMargin: 18
          anchors.right: parent.right
          anchors.rightMargin: 18
          anchors.verticalCenter: parent.verticalCenter
          text: root.noticeText
          color: root.noticeIsError ? DoctorPalette.red : DoctorPalette.text
          font.family: DoctorPalette.sans
          font.pixelSize: Style.font.caption
          elide: Text.ElideRight
        }
      }

      Item {
        width: parent.width
        height: parent.height - topBar.height - 1
          - (root.scanning ? 2 : 0)
          - (failedBanner.visible ? failedBanner.height : 0)
          - (noticeBanner.visible ? noticeBanner.height : 0)

        TopologyView {
          anchors.fill: parent
          visible: root.page === "topology"
          fontMono: root.fontMono
          hosts: root.visibleHosts
          onlineOnly: true
          network: root.network
          selfName: root.selfName
          scanning: root.scanning
          scanFailed: root.scanFailed
          newIps: root.newIps
          ageTick: root.ageTick
          mode: root.topoMode
          selectedIp: root.selectedIp
          onHostSelected: function(ip) { root.selectedIp = ip }
          onActionRequested: function(req) { root.requestAction(req) }
          onInspectPortsRequested: function(ip) {
            root.searchText = ip
            topBar.setSearchText(ip)
            root.page = "ports"
          }
        }

        DevicesView {
          anchors.fill: parent
          visible: root.page === "devices"
          fontMono: root.fontMono
          hosts: root.visibleHosts
          selfName: root.selfName
          selectedIp: root.selectedIp
          ageTick: root.ageTick
          onHostSelected: function(ip) { root.selectedIp = ip }
          onActionRequested: function(req) { root.requestAction(req) }
        }

        PortsView {
          id: portsView
          anchors.fill: parent
          visible: root.page === "ports"
          fontMono: root.fontMono
          hosts: root.onlineVisibleHosts
          localListeners: root.listeners
          machineHostname: root.machineHostname
          selfIp: String(root.network.selfIp || "")
          searchText: root.searchText
          onActionRequested: function(req) { root.requestAction(req) }
        }

        ServicesView {
          anchors.fill: parent
          visible: root.page === "services"
          fontMono: root.fontMono
          hosts: root.onlineVisibleHosts
          onServiceSelected: function(svc) {
            root.searchText = svc
            topBar.setSearchText(svc)
            root.page = "ports"
          }
        }

        MachineView {
          anchors.fill: parent
          visible: root.page === "machine"
          fontMono: root.fontMono
          hostname: root.machineHostname
          identity: root.identity
          listeners: root.listeners
          connections: root.connections
          scannedAt: root.machineScannedAt
          ageTick: root.ageTick
          failed: root.machineFailed
          searchText: root.searchText
          onRefreshRequested: root.rescanMachineRequested()
          onActionRequested: function(req) { root.requestAction(req) }
        }

        WatchView {
          id: watchView
          anchors.fill: parent
          visible: root.page === "watch"
          fontMono: root.fontMono
          hosts: root.onlineHosts
          network: root.network
          rulesData: root.rulesData
          searchText: root.searchText
          onInspectRequested: function(ip, port) {
            root.searchText = String(ip)
            topBar.setSearchText(String(ip))
            root.page = "ports"
          }
          onSuppressRequested: function(ip, port) { root.suppressFindingRequested(ip, port) }
        }

        HistoryView {
          anchors.fill: parent
          visible: root.page === "history"
          fontMono: root.fontMono
          history: root.history
        }

        SettingsView {
          anchors.fill: parent
          visible: root.page === "settings"
          fontMono: root.fontMono
          profile: root.profile
          network: root.network
          controller: root.controller
          sources: root.sources
          testingSources: root.testingSources
          onProfileSelected: function(profile) { root.profileSelected(profile) }
          onTestSourcesRequested: root.testSourcesRequested()
        }
      }
    }
  }

  ConfirmDialog {
    id: confirmOverlay
    anchors.fill: parent
    z: 20
    background: DoctorPalette.background
    foreground: DoctorPalette.text
    selectedText: DoctorPalette.accent
    fontFamily: root.fontMono
    cornerRadius: DoctorPalette.radius
    onCanceled: {
      confirmOverlay.opened = false
      root.pendingAction = null
    }
    onConfirmed: {
      var req = root.pendingAction
      confirmOverlay.opened = false
      root.pendingAction = null
      if (req) root.portActionRequested(req)
    }
  }
}
