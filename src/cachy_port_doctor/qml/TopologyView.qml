import QtQuick
import QtQuick.Controls
import qs.Commons
import qs.Ui

// Network map: gateway at center, non-overlapping self placement, NEW badges,
// and collapsible right-hand Device Inspector panel with quick actions.
Item {
  id: root
  property string fontMono: "monospace"
  property var hosts: []
  property bool onlineOnly: true
  property var network: ({})
  property string selfName: ""
  property bool scanning: false
  property bool scanFailed: false
  property var newIps: ({})
  property int ageTick: 0
  property string mode: "map"
  property string selectedIp: ""
  signal hostSelected(string ip)
  signal actionRequested(var request)
  signal inspectPortsRequested(string ip)

  readonly property var mapHosts: {
    var out = []
    for (var i = 0; i < hosts.length; i++)
      if (hosts[i].online) out.push(hosts[i])
    return out
  }

  readonly property var selectedHost: {
    if (root.selectedIp === "") return null
    for (var i = 0; i < hosts.length; i++)
      if (String(hosts[i].ip) === root.selectedIp) return hosts[i]
    return null
  }

  function hostLabel(host) {
    if (!host) return ""
    if (String(host.alias || "") !== "") return String(host.alias)
    if (host.isSelf) return root.selfName !== "" ? root.selfName : "This machine"
    var nm = String(host.hostname || "")
    if (nm !== "") return nm.replace(/\.local$/, "")
    if (host.isGateway) return "Gateway"
    return String(host.vendor || "")
  }

  function webUrlForHost(host) {
    if (!host) return ""
    var ports = host.ports || []
    var webOrder = [443, 8443, 80, 8080, 8000, 3000, 5000, 8096, 8123, 9443, 9000]
    for (var i = 0; i < webOrder.length; i++) {
      for (var j = 0; j < ports.length; j++) {
        if (ports[j].port === webOrder[i]) {
          var p = webOrder[i]
          var scheme = (p === 443 || p === 8443 || p === 9443) ? "https" : "http"
          return scheme + "://" + String(host.ip) + ":" + p
        }
      }
    }
    return ""
  }

  // ---------------------------------------------------------- geometry
  property var nodePlacements: []

  function layout() {
    var w = mapArea.width, h = mapArea.height
    if (w < 100 || h < 100) return
    var cx = w / 2, cy = h / 2 - 6
    var self = null, gateway = null, locals = [], remotes = []
    var list = mapHosts
    for (var i = 0; i < list.length; i++) {
      var hst = list[i]
      if (hst.isSelf) self = hst
      else if (hst.isGateway) gateway = hst
      else if (hst.remoteNet === true) remotes.push(hst)
      else locals.push(hst)
    }
    var placed = []
    var n = locals.length
    var baseRx = Math.min(w * 0.36, Math.max(190, n * 24))
    var baseRy = Math.min(h * 0.35, Math.max(115, n * 13))
    var twoRings = n > 10

    // Reserve a small angular gap around bottom-center (+PI/2) when `self` sits there,
    // preventing orbit nodes from colliding with `self`.
    var gapHalf = self ? 0.34 : 0.0
    var span = 2 * Math.PI - 2 * gapHalf
    var startAngle = Math.PI / 2 + gapHalf

    for (var j = 0; j < n; j++) {
      var inner = twoRings && (j % 2 === 0)
      var total = twoRings ? (inner ? Math.ceil(n / 2) : Math.floor(n / 2)) : n
      var slot = twoRings ? Math.floor(j / 2) : j
      var frac = (slot + 0.5) / Math.max(1, total)
      var angle = startAngle + frac * span
      var rx = inner ? baseRx * 0.60 : baseRx
      var ry = inner ? baseRy * 0.58 : baseRy
      placed.push({ host: locals[j],
                    x: cx + Math.cos(angle) * rx,
                    y: cy + Math.sin(angle) * ry })
    }
    var rn = remotes.length
    var rxOuter = Math.min(w * 0.45, baseRx + 92)
    var ryOuter = Math.min(h * 0.44, baseRy + 72)
    for (var r = 0; r < rn; r++) {
      var rAngle = startAngle + ((r + 0.5) / Math.max(1, rn)) * span
      placed.push({ host: remotes[r],
                    x: cx + Math.cos(rAngle) * rxOuter,
                    y: cy + Math.sin(rAngle) * ryOuter })
    }
    var result = []
    if (gateway) result.push({ host: gateway, x: cx, y: cy, big: true })
    for (var m = 0; m < placed.length; m++)
      result.push({ host: placed[m].host, x: placed[m].x, y: placed[m].y, big: false })
    if (self) result.push({ host: self, x: cx, y: cy + Math.min(h * 0.33, 148), big: true })
    nodePlacements = result
    linksCanvas.requestPaint()
  }

  onModeChanged: if (mode === "map") layout()
  onHostsChanged: layout()
  onSelectedIpChanged: linksCanvas.requestPaint()

  // ---------------------------------------------------------- views
  Item {
    visible: root.mode === "map"
    anchors.fill: parent

    Item {
      id: mapAndInspector
      anchors.left: parent.left
      anchors.right: parent.right
      anchors.top: parent.top
      height: Math.max(320, parent.height * 0.58)

      Item {
        id: mapArea
        anchors.left: parent.left
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        anchors.right: inspectorPanel.visible ? inspectorPanel.left : parent.right
        onWidthChanged: root.layout()
        onHeightChanged: root.layout()
        Component.onCompleted: root.layout()

        Canvas {
          id: linksCanvas
          anchors.fill: parent
          onPaint: {
            var c = getContext("2d")
            c.reset()
            var ns = root.nodePlacements
            var core = null
            for (var i = 0; i < ns.length; i++)
              if (ns[i].host.isGateway) { core = ns[i]; break }
            if (!core && ns.length > 0) core = ns[ns.length - 1]
            if (!core) return
            for (var k = 0; k < ns.length; k++) {
              var nd = ns[k]
              if (nd === core) continue
              var ip = String(nd.host.ip || "")
              var hot = (ip === root.selectedIp || ip === mapHover.hoverIp)
              var routed = nd.host.remoteNet === true
              c.beginPath()
              c.moveTo(core.x, core.y)
              var mx = (core.x + nd.x) / 2, my = (core.y + nd.y) / 2
              var dx = nd.x - core.x, dy = nd.y - core.y
              c.quadraticCurveTo(mx - dy * 0.06, my + dx * 0.06, nd.x, nd.y)
              c.setLineDash(routed && !hot ? [4, 4] : [])
              c.strokeStyle = hot ? DoctorPalette.alpha(DoctorPalette.teal, 0.75)
                : (nd.host.isSelf ? DoctorPalette.alpha(DoctorPalette.accent, 0.45)
                : (routed ? DoctorPalette.alpha(DoctorPalette.blue, 0.5) : DoctorPalette.linkIdle))
              c.lineWidth = hot ? 1.6 : 1.1
              c.stroke()
            }
            c.setLineDash([])
          }
          Connections {
            target: DoctorPalette
            function onBackgroundChanged() { linksCanvas.requestPaint() }
            function onAccentChanged() { linksCanvas.requestPaint() }
            function onLinkIdleChanged() { linksCanvas.requestPaint() }
            function onUsePlasmaChanged() { linksCanvas.requestPaint() }
          }
        }

        Repeater {
          model: root.nodePlacements

          Item {
            id: nodeItem
            required property var modelData
            readonly property var host: modelData.host
            readonly property string ip: String(host.ip || "")
            readonly property bool selected: root.selectedIp === ip
            readonly property bool hovered: mapHover.hoverIp === ip
            readonly property bool isNew: !!(root.newIps && root.newIps[ip])
            readonly property int portCount: (host.ports || []).length
            readonly property int nodeSize: modelData.big ? 64 : 52

            x: modelData.x - nodeSize / 2
            y: modelData.y - nodeSize / 2
            width: nodeSize
            height: nodeSize + 34

            Rectangle {
              width: nodeItem.nodeSize
              height: nodeItem.nodeSize
              radius: width / 2
              color: nodeItem.selected ? DoctorPalette.raised : (nodeItem.hovered ? DoctorPalette.hover : DoctorPalette.surface)
              border.width: nodeItem.host.isGateway ? 2 : 1.4
              border.color: nodeItem.host.isGateway ? DoctorPalette.accent
                : (nodeItem.selected ? DoctorPalette.blue : (nodeItem.hovered ? DoctorPalette.teal : DoctorPalette.borderStrong))
              Behavior on border.color { ColorAnimation { duration: Style.duration(90) } }

              DeviceIcon {
                anchors.centerIn: parent
                type: nodeItem.host.type || "unknown"
                ink: nodeItem.host.isGateway ? DoctorPalette.accent
                  : (nodeItem.portCount > 0 ? DoctorPalette.text : DoctorPalette.secondary)
                glyphSize: nodeItem.nodeSize * 0.44
                fontFamily: root.fontMono
              }
            }

            StatusDot {
              online: true
              x: nodeItem.width - 14
              y: 2
            }

            // NEW badge when host freshly joined since previous baseline.
            Rectangle {
              visible: nodeItem.isNew
              x: -6
              y: -4
              implicitWidth: newBadgeTxt.implicitWidth + 8
              height: 14
              radius: DoctorPalette.radius
              color: DoctorPalette.teal
              Text {
                id: newBadgeTxt
                textFormat: Text.PlainText
                anchors.centerIn: parent
                text: "NEW"
                color: DoctorPalette.accentText
                font.family: DoctorPalette.sans
                font.pixelSize: 8
                font.bold: true
              }
            }

            Column {
              anchors.top: parent.top
              anchors.topMargin: nodeItem.nodeSize + 5
              width: 116
              anchors.horizontalCenter: parent.horizontalCenter
              spacing: 1

              Text {
                textFormat: Text.PlainText
                anchors.horizontalCenter: parent.horizontalCenter
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                elide: Text.ElideRight
                text: nodeItem.ip
                color: DoctorPalette.secondary
                font.family: root.fontMono
                font.pixelSize: 10
              }
              Text {
                textFormat: Text.PlainText
                anchors.horizontalCenter: parent.horizontalCenter
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                elide: Text.ElideRight
                text: root.hostLabel(nodeItem.host)
                color: nodeItem.selected ? DoctorPalette.text : DoctorPalette.secondary
                font.family: DoctorPalette.sans
                font.pixelSize: 11
                font.weight: nodeItem.selected ? Font.Medium : Font.Normal
              }
              Text {
                textFormat: Text.PlainText
                visible: nodeItem.host.remoteNet === true
                  && String(nodeItem.host.network || "") !== ""
                anchors.horizontalCenter: parent.horizontalCenter
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                elide: Text.ElideRight
                text: String(nodeItem.host.network || "")
                color: DoctorPalette.blue
                font.family: DoctorPalette.sans
                font.pixelSize: 9
              }
            }

            MouseArea {
              anchors.fill: parent
              hoverEnabled: true
              cursorShape: Qt.PointingHandCursor
              onEntered: mapHover.hoverIp = nodeItem.ip
              onExited: if (mapHover.hoverIp === nodeItem.ip) mapHover.hoverIp = ""
              onClicked: root.hostSelected(nodeItem.selected ? "" : nodeItem.ip)
            }
          }
        }

        QtObject {
          id: mapHover
          property string hoverIp: ""
          onHoverIpChanged: linksCanvas.requestPaint()
        }

        Text {
          textFormat: Text.PlainText
          anchors.centerIn: parent
          visible: root.mapHosts.length === 0
          text: root.scanFailed
            ? "The network scan did not complete."
            : (root.scanning ? "Listening for hosts…" : "Nothing on the map yet.")
          color: DoctorPalette.muted
          font.family: DoctorPalette.sans
          font.pixelSize: 13
        }
      }

      // Collapsible right-hand Device Inspector drawer when a host is selected.
      Rectangle {
        id: inspectorPanel
        visible: root.selectedHost !== null
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        anchors.margins: 10
        width: 304
        radius: DoctorPalette.radius
        color: DoctorPalette.surface
        border.width: 1
        border.color: DoctorPalette.borderStrong

        Item {
          anchors.fill: parent
          anchors.margins: 12

          Flickable {
            id: inspectorFlick
            anchors.top: parent.top
            anchors.bottom: parent.bottom
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.rightMargin: inspScrollBar.gutter
            contentWidth: width
            contentHeight: inspCol.implicitHeight
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            interactive: inspScrollBar.activeScroll
            ScrollBar.vertical: inspScrollBar

            Column {
              id: inspCol
              width: parent.width
              spacing: 10

              Item {
                width: parent.width
                height: 26

                Row {
                  spacing: 8
                  anchors.left: parent.left
                  anchors.right: inspCloseBtn.left
                  anchors.rightMargin: 6
                  anchors.verticalCenter: parent.verticalCenter
                  DeviceIcon {
                    type: root.selectedHost ? (root.selectedHost.type || "unknown") : "unknown"
                    ink: DoctorPalette.accent
                    glyphSize: 18
                    fontFamily: root.fontMono
                    anchors.verticalCenter: parent.verticalCenter
                  }
                  Text {
                    textFormat: Text.PlainText
                    text: root.selectedHost ? (root.hostLabel(root.selectedHost) || root.selectedHost.ip) : ""
                    color: DoctorPalette.text
                    font.family: DoctorPalette.sans
                    font.pixelSize: Style.font.subtitle
                    font.bold: true
                    width: Math.max(0, parent.width - 26)
                    elide: Text.ElideRight
                    anchors.verticalCenter: parent.verticalCenter
                  }
                }

                Rectangle {
                  id: inspCloseBtn
                  anchors.right: parent.right
                  anchors.verticalCenter: parent.verticalCenter
                  width: 22
                  height: 22
                  radius: DoctorPalette.radius
                  color: inspCloseHover.containsMouse ? DoctorPalette.hover : "transparent"
                  border.width: inspCloseHover.containsMouse ? 1 : 0
                  border.color: DoctorPalette.border
                  Text {
                    textFormat: Text.PlainText
                    anchors.centerIn: parent
                    text: "\u{F0156}"
                    color: DoctorPalette.secondary
                    font.family: root.fontMono
                    font.pixelSize: 12
                  }
                  MouseArea {
                    id: inspCloseHover
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: root.hostSelected("")
                  }
                }
              }

              Rectangle { width: parent.width; height: 1; color: DoctorPalette.border }

              Text {
                textFormat: Text.PlainText
                width: parent.width
                wrapMode: Text.WordWrap
                text: {
                  var h = root.selectedHost
                  if (!h) return ""
                  var lines = []
                  lines.push("IP: " + String(h.ip || ""))
                  if (String(h.hostname || "") !== "") lines.push("Hostname: " + String(h.hostname))
                  if (String(h.mac || "") !== "") lines.push("MAC: " + String(h.mac) + (h.macPrivate ? " (private)" : ""))
                  if (String(h.vendor || "") !== "") lines.push("Vendor: " + String(h.vendor))
                  lines.push("Type: " + String(h.type || "unknown") + "  ·  via " + String(h.via || "scan"))
                  if (h.latencyMs !== null && h.latencyMs !== undefined) lines.push("Latency: " + h.latencyMs + " ms")
                  if (String(h.network || "") !== "")
                    lines.push("Network: " + String(h.network) + (h.vlan ? " (VLAN " + h.vlan + ")" : ""))
                  if (Array.isArray(h.mdnsServices) && h.mdnsServices.length > 0)
                    lines.push("mDNS: " + h.mdnsServices.join(", "))
                  if (String(h.note || "") !== "") lines.push("Note: " + String(h.note))
                  return lines.join("\n")
                }
                color: DoctorPalette.secondary
                font.family: root.fontMono
                font.pixelSize: Style.font.caption
              }

              // Quick Actions
              Flow {
                width: parent.width
                spacing: 6

                InspectorChip {
                  visible: root.webUrlForHost(root.selectedHost) !== ""
                  label: "Open Web"
                  accented: true
                  onClicked: root.actionRequested({ kind: "open", url: root.webUrlForHost(root.selectedHost) })
                }
                InspectorChip {
                  visible: root.selectedHost !== null
                  label: "Copy IP"
                  onClicked: if (root.selectedHost) root.actionRequested({ kind: "copy", text: root.selectedHost.ip, label: root.selectedHost.ip })
                }
                InspectorChip {
                  visible: root.selectedHost !== null && (root.selectedHost.ports || []).some(function(p) { return p.port === 22 })
                  label: "Copy SSH"
                  onClicked: if (root.selectedHost) root.actionRequested({ kind: "copy", text: "ssh " + root.selectedHost.ip, label: "ssh " + root.selectedHost.ip })
                }
                InspectorChip {
                  visible: root.selectedHost !== null && (root.selectedHost.ports || []).length > 0
                  label: "Open Ports"
                  onClicked: if (root.selectedHost) root.inspectPortsRequested(root.selectedHost.ip)
                }
              }

              Text {
                textFormat: Text.PlainText
                visible: root.selectedHost !== null
                text: "OPEN PORTS (" + (root.selectedHost && root.selectedHost.ports ? root.selectedHost.ports.length : 0) + ")"
                color: DoctorPalette.secondary
                font.family: DoctorPalette.sans
                font.pixelSize: 9
                font.bold: true
                font.letterSpacing: 1.1
              }

              Flow {
                width: parent.width
                spacing: 5
                Repeater {
                  model: root.selectedHost ? (root.selectedHost.ports || []) : []
                  PortBadge {
                    required property var modelData
                    port: modelData.port
                    service: modelData.service
                    klass: modelData.class
                    showService: true
                    app: String(modelData.app || modelData.container || modelData.process || "")
                    fontFamily: DoctorPalette.sans
                  }
                }
              }
            }
          }

          SlimScrollBar {
            id: inspScrollBar
            anchors.top: parent.top
            anchors.bottom: parent.bottom
            anchors.right: parent.right
            activeScroll: inspectorFlick.contentHeight > inspectorFlick.height + 1
            viewportHeight: inspectorFlick.height
            ink: DoctorPalette.text
          }
        }
      }
    }

    // Condensed devices panel under the map.
    Rectangle {
      anchors.left: parent.left
      anchors.right: parent.right
      anchors.bottom: parent.bottom
      anchors.leftMargin: 12
      anchors.rightMargin: 12
      anchors.bottomMargin: 12
      height: Math.max(0, parent.height - mapAndInspector.height - 22)
      color: DoctorPalette.surface
      radius: DoctorPalette.radius
      border.width: 1
      border.color: DoctorPalette.border

      DeviceTable {
        anchors.fill: parent
        anchors.margins: 14
        fontMono: root.fontMono
        hosts: root.hosts
        title: "Devices on Your Network"
        compact: true
        selfName: root.selfName
        selectedIp: root.selectedIp
        ageTick: root.ageTick
        onHostSelected: function(ip) { root.hostSelected(ip) }
        onActionRequested: function(req) { root.actionRequested(req) }
      }
    }
  }

  // List mode: device cards with dedicated slim scrollbar.
  Item {
    visible: root.mode === "list"
    anchors.fill: parent

    Flickable {
      id: listModeFlick
      anchors.top: parent.top
      anchors.bottom: parent.bottom
      anchors.left: parent.left
      anchors.right: parent.right
      anchors.rightMargin: listModeScrollBar.gutter
      contentWidth: width
      contentHeight: cardFlow.implicitHeight + 32
      clip: true
      boundsBehavior: Flickable.StopAtBounds
      interactive: listModeScrollBar.activeScroll
      ScrollBar.vertical: listModeScrollBar

      Flow {
        id: cardFlow
        x: 20
        y: 16
        width: Math.max(0, parent.width - 40)
        spacing: 12

        Repeater {
          model: root.mapHosts

          Rectangle {
            id: listCard
            required property var modelData
            readonly property var host: modelData
            readonly property string ip: String(host.ip || "")
            width: 168
            height: 118
            radius: DoctorPalette.radius
            color: root.selectedIp === ip ? DoctorPalette.raised
              : (cardHover.containsMouse ? DoctorPalette.hover : DoctorPalette.surface)
            border.width: 1
            border.color: root.selectedIp === ip ? DoctorPalette.accent
              : (cardHover.containsMouse ? DoctorPalette.borderStrong : DoctorPalette.border)
            Behavior on color { ColorAnimation { duration: Style.duration(80) } }

            Column {
              anchors.centerIn: parent
              spacing: 5
              DeviceIcon {
                anchors.horizontalCenter: parent.horizontalCenter
                type: listCard.host.type || "unknown"
                ink: (listCard.host.ports || []).length > 0 ? DoctorPalette.accent : DoctorPalette.secondary
                glyphSize: 30
                fontFamily: root.fontMono
              }
              Text {
                textFormat: Text.PlainText
                anchors.horizontalCenter: parent.horizontalCenter
                text: listCard.ip
                color: DoctorPalette.secondary
                font.family: root.fontMono
                font.pixelSize: Style.font.caption
              }
              Text {
                textFormat: Text.PlainText
                anchors.horizontalCenter: parent.horizontalCenter
                width: 148
                horizontalAlignment: Text.AlignHCenter
                elide: Text.ElideRight
                text: {
                  var label = root.hostLabel(listCard.host)
                  return label !== "" ? label : "Unknown device"
                }
                color: DoctorPalette.text
                font.family: DoctorPalette.sans
                font.pixelSize: Style.font.bodySmall
                font.bold: true
              }
              Text {
                textFormat: Text.PlainText
                anchors.horizontalCenter: parent.horizontalCenter
                width: 148
                horizontalAlignment: Text.AlignHCenter
                elide: Text.ElideRight
                text: {
                  var base = (listCard.host.ports || []).length + " open"
                  var net = String(listCard.host.network || "")
                  if (listCard.host.remoteNet === true && net !== "")
                    return base + " · " + net
                  return base
                }
                color: DoctorPalette.muted
                font.family: DoctorPalette.sans
                font.pixelSize: Style.font.caption
              }
            }

            MouseArea {
              id: cardHover
              anchors.fill: parent
              hoverEnabled: true
              cursorShape: Qt.PointingHandCursor
              onClicked: root.hostSelected(listCard.ip)
            }
          }
        }
      }
    }

    SlimScrollBar {
      id: listModeScrollBar
      anchors.top: parent.top
      anchors.bottom: parent.bottom
      anchors.right: parent.right
      anchors.rightMargin: 4
      activeScroll: listModeFlick.contentHeight > listModeFlick.height + 1
      viewportHeight: listModeFlick.height
      ink: DoctorPalette.text
    }
  }

  // Table mode: full-width device table.
  DeviceTable {
    visible: root.mode === "table"
    anchors.fill: parent
    anchors.margins: 16
    fontMono: root.fontMono
    hosts: root.hosts
    title: ""
    compact: false
    selfName: root.selfName
    selectedIp: root.selectedIp
    ageTick: root.ageTick
    onHostSelected: function(ip) { root.hostSelected(ip) }
    onActionRequested: function(req) { root.actionRequested(req) }
  }

  component InspectorChip: Rectangle {
    id: ichip
    property string label: ""
    property bool accented: false
    signal clicked()

    implicitWidth: ichipTxt.implicitWidth + 14
    height: 24
    radius: DoctorPalette.radius
    color: accented
      ? (ichipHover.containsMouse ? Qt.lighter(DoctorPalette.accent, 1.08) : DoctorPalette.accent)
      : (ichipHover.containsMouse ? DoctorPalette.hover : "transparent")
    border.width: 1
    border.color: accented ? DoctorPalette.accent : DoctorPalette.borderStrong

    Text {
      id: ichipTxt
      textFormat: Text.PlainText
      anchors.centerIn: parent
      text: ichip.label
      color: ichip.accented ? DoctorPalette.accentText : DoctorPalette.text
      font.family: DoctorPalette.sans
      font.pixelSize: Style.font.caption
      font.bold: ichip.accented
    }

    MouseArea {
      id: ichipHover
      anchors.fill: parent
      hoverEnabled: true
      cursorShape: Qt.PointingHandCursor
      onClicked: ichip.clicked()
    }
  }
}
