import QtQuick
import QtQuick.Controls
import qs.Commons
import qs.Ui

// Virtualized devices table with filter chips, clickable column sorting,
// expandable detail rows, and quick Copy/Open actions.
Item {
  id: root
  property string fontMono: "monospace"
  property var hosts: []
  property string title: "Devices on Your Network"
  property bool compact: false
  property string selectedIp: ""
  property string expandedIp: ""
  property string selfName: ""
  property int ageTick: 0
  signal hostSelected(string ip)
  signal actionRequested(var request)

  property string filter: "all"
  property string networkFilter: ""
  property string sortKey: "ip"
  property bool sortAsc: true

  function toggleSort(key) {
    if (root.sortKey === key) root.sortAsc = !root.sortAsc
    else { root.sortKey = key; root.sortAsc = true }
  }

  function ipKey(ip) {
    var parts = String(ip || "").split(".")
    return ((parseInt(parts[0], 10) || 0) * 16777216)
      + ((parseInt(parts[1], 10) || 0) * 65536)
      + ((parseInt(parts[2], 10) || 0) * 256)
      + (parseInt(parts[3], 10) || 0)
  }

  onNetworksPresentChanged: {
    if (root.networkFilter !== ""
        && root.networksPresent.indexOf(root.networkFilter) < 0)
      root.networkFilter = ""
  }

  readonly property int onlineCount: {
    var n = 0
    for (var i = 0; i < hosts.length; i++) if (hosts[i].online) n++
    return n
  }
  readonly property int portsOnlyCount: {
    var n = 0
    for (var i = 0; i < hosts.length; i++)
      if (hosts[i].online && (hosts[i].ports || []).length > 0) n++
    return n
  }

  readonly property var networksPresent: {
    var seen = {}
    var out = []
    for (var i = 0; i < hosts.length; i++) {
      var name = String(hosts[i].network || "")
      if (name !== "" && !seen[name]) {
        seen[name] = true
        out.push(name)
      }
    }
    return out.sort()
  }

  readonly property var filteredHosts: {
    var out = []
    for (var i = 0; i < hosts.length; i++) {
      var h = hosts[i]
      if (filter === "online" && !h.online) continue
      if (filter === "offline" && h.online) continue
      if (filter === "ports" && ((h.ports || []).length === 0 || !h.online)) continue
      if (networkFilter !== "" && String(h.network || "") !== networkFilter) continue
      out.push(h)
    }
    var k = root.sortKey
    var dir = root.sortAsc ? 1 : -1
    out.sort(function(a, b) {
      var cmp = 0
      if (k === "ip") cmp = root.ipKey(a.ip) - root.ipKey(b.ip)
      else if (k === "name") cmp = root.displayName(a).toLowerCase().localeCompare(root.displayName(b).toLowerCase())
      else if (k === "vendor") cmp = String(a.vendor || "").localeCompare(String(b.vendor || ""))
      else if (k === "ports") cmp = (a.ports || []).length - (b.ports || []).length
      else if (k === "status") cmp = (a.online ? 1 : 0) - (b.online ? 1 : 0)
      else if (k === "seen") cmp = String(a.lastSeen || "").localeCompare(String(b.lastSeen || ""))
      return cmp !== 0 ? cmp * dir : (root.ipKey(a.ip) - root.ipKey(b.ip))
    })
    return out
  }

  readonly property var columns: [
    { key: "ip", label: "IP ADDRESS", w: 0.16 },
    { key: "name", label: "DEVICE NAME", w: 0.22 },
    { key: "vendor", label: "VENDOR", w: 0.14 },
    { key: "ports", label: "OPEN PORTS", w: 0.24 },
    { key: "seen", label: "LAST SEEN", w: 0.11 },
    { key: "status", label: "STATUS", w: 0.13 }
  ]

  function displayName(host) {
    if (String(host.alias || "") !== "") return String(host.alias)
    if (host.isSelf) return root.selfName !== "" ? root.selfName : "This machine"
    var nm = String(host.hostname || "")
    if (nm !== "") return nm.replace(/\.local$/, "")
    if (host.isGateway) return "Gateway"
    return ""
  }

  Flow {
    id: titleRow
    visible: root.title !== ""
    anchors.left: parent.left
    anchors.right: parent.right
    anchors.top: parent.top
    height: visible ? implicitHeight : 0
    spacing: 10

    Text {
      textFormat: Text.PlainText
      text: root.title
      color: DoctorPalette.text
      font.family: DoctorPalette.sans
      font.pixelSize: Style.font.title
      font.bold: true
      height: 24
      verticalAlignment: Text.AlignVCenter
    }
    Text {
      textFormat: Text.PlainText
      text: root.hosts.length + " devices"
      color: DoctorPalette.muted
      font.family: DoctorPalette.sans
      font.pixelSize: Style.font.caption
      height: 24
      verticalAlignment: Text.AlignVCenter
    }

    Row {
      spacing: 6

      Repeater {
        model: [
          { id: "all", label: "All", count: root.hosts.length },
          { id: "online", label: "Online", count: root.onlineCount },
          { id: "offline", label: "Offline", count: root.hosts.length - root.onlineCount },
          { id: "ports", label: "With Open Ports", count: root.portsOnlyCount }
        ]

        Rectangle {
          id: filterChip
          required property var modelData
          readonly property bool selected: root.filter === modelData.id
          implicitWidth: chipText.implicitWidth + 16
          implicitHeight: 24
          radius: DoctorPalette.radius
          color: selected ? DoctorPalette.accentSoft
            : (chipHover.containsMouse ? DoctorPalette.hover : "transparent")
          border.width: 1
          border.color: selected ? DoctorPalette.accent : DoctorPalette.border
          Behavior on color { ColorAnimation { duration: Style.duration(80) } }

          Text {
            id: chipText
            textFormat: Text.PlainText
            anchors.centerIn: parent
            text: filterChip.modelData.label + "  " + filterChip.modelData.count
            color: filterChip.selected ? DoctorPalette.text : DoctorPalette.secondary
            font.family: DoctorPalette.sans
            font.pixelSize: Style.font.caption
            font.bold: filterChip.selected
          }

          MouseArea {
            id: chipHover
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: root.filter = filterChip.modelData.id
          }
        }
      }
    }
  }

  Flow {
    id: networkRow
    visible: root.networksPresent.length > 1
    anchors.left: parent.left
    anchors.right: parent.right
    anchors.top: titleRow.visible ? titleRow.bottom : parent.top
    anchors.topMargin: titleRow.visible ? 8 : 0
    height: visible ? implicitHeight : 0
    spacing: 6

    Repeater {
      model: {
        var chips = [{ id: "", label: "All Networks" }]
        for (var i = 0; i < root.networksPresent.length; i++)
          chips.push({ id: root.networksPresent[i], label: root.networksPresent[i] })
        return chips
      }

      Rectangle {
        id: netChip
        required property var modelData
        readonly property bool selected: root.networkFilter === modelData.id
        implicitWidth: netChipText.implicitWidth + 16
        implicitHeight: 24
        radius: DoctorPalette.radius
        color: selected ? DoctorPalette.alpha(DoctorPalette.blue, 0.16)
          : (netChipHover.containsMouse ? DoctorPalette.hover : "transparent")
        border.width: 1
        border.color: selected ? DoctorPalette.blue : DoctorPalette.border
        Behavior on color { ColorAnimation { duration: Style.duration(80) } }

        Text {
          id: netChipText
          textFormat: Text.PlainText
          anchors.centerIn: parent
          text: netChip.modelData.label
          color: netChip.selected ? DoctorPalette.blue : DoctorPalette.secondary
          font.family: DoctorPalette.sans
          font.pixelSize: Style.font.caption
          font.bold: netChip.selected
        }

        MouseArea {
          id: netChipHover
          anchors.fill: parent
          hoverEnabled: true
          cursorShape: Qt.PointingHandCursor
          onClicked: root.networkFilter = netChip.modelData.id
        }
      }
    }
  }

  // Clickable sortable Header
  Rectangle {
    id: headerBar
    anchors.left: parent.left
    anchors.right: parent.right
    anchors.rightMargin: deviceScrollBar.gutter
    anchors.top: networkRow.visible ? networkRow.bottom
      : (titleRow.visible ? titleRow.bottom : parent.top)
    anchors.topMargin: (networkRow.visible || titleRow.visible) ? 10 : 0
    height: 32
    color: DoctorPalette.surface
    border.width: 1
    border.color: DoctorPalette.border
    radius: DoctorPalette.radius

    Row {
      anchors.fill: parent
      anchors.leftMargin: 10
      anchors.rightMargin: 10

      Repeater {
        model: root.columns

        Item {
          id: colHdr
          required property var modelData
          width: parent.width * modelData.w
          height: parent.height

          Text {
            textFormat: Text.PlainText
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            text: colHdr.modelData.label
              + (root.sortKey === colHdr.modelData.key ? (root.sortAsc ? " ▲" : " ▼") : "")
            color: root.sortKey === colHdr.modelData.key ? DoctorPalette.text : DoctorPalette.secondary
            font.family: DoctorPalette.sans
            font.pixelSize: Style.font.caption
            font.bold: true
            font.letterSpacing: 1.0
            elide: Text.ElideRight
          }

          MouseArea {
            anchors.fill: parent
            cursorShape: Qt.PointingHandCursor
            onClicked: root.toggleSort(colHdr.modelData.key)
          }
        }
      }
    }
  }

  // Virtualized ListView + dedicated slim scrollbar gutter.
  Item {
    anchors.left: parent.left
    anchors.right: parent.right
    anchors.top: headerBar.bottom
    anchors.topMargin: 4
    anchors.bottom: parent.bottom

    ListView {
      id: deviceList
      anchors.top: parent.top
      anchors.bottom: parent.bottom
      anchors.left: parent.left
      anchors.right: parent.right
      anchors.rightMargin: deviceScrollBar.gutter
      clip: true
      spacing: 2
      reuseItems: true
      cacheBuffer: 240
      boundsBehavior: Flickable.StopAtBounds
      interactive: deviceScrollBar.activeScroll
      ScrollBar.vertical: deviceScrollBar

      model: root.filteredHosts

      delegate: Column {
        id: rowDelegate
        required property var modelData
        readonly property var host: modelData
        readonly property string ip: String(host.ip || "")
        readonly property bool selected: root.selectedIp === ip
        readonly property bool expanded: root.expandedIp === ip

        width: ListView.view ? ListView.view.width : 0

        Rectangle {
          width: rowDelegate.width
          height: 40
          radius: DoctorPalette.radius
          color: rowDelegate.selected ? DoctorPalette.raised
            : (rowHover.containsMouse ? DoctorPalette.hover : "transparent")
          border.width: rowDelegate.selected || rowHover.containsMouse ? 1 : 0
          border.color: rowDelegate.selected ? DoctorPalette.borderStrong : DoctorPalette.border
          opacity: rowDelegate.host.online ? 1.0 : 0.55
          Behavior on color { ColorAnimation { duration: Style.duration(80) } }

          Row {
            anchors.fill: parent
            anchors.leftMargin: 10
            anchors.rightMargin: 10

            Item {
              width: parent.width * 0.16
              height: parent.height
              Row {
                spacing: 8
                anchors.verticalCenter: parent.verticalCenter
                DeviceIcon {
                  type: rowDelegate.host.type || "unknown"
                  ink: DoctorPalette.secondary
                  glyphSize: 14
                  fontFamily: root.fontMono
                  anchors.verticalCenter: parent.verticalCenter
                }
                Text {
                  textFormat: Text.PlainText
                  text: rowDelegate.ip
                  color: DoctorPalette.text
                  font.family: root.fontMono
                  font.pixelSize: Style.font.bodySmall
                  anchors.verticalCenter: parent.verticalCenter
                }
              }
            }

            Text {
              textFormat: Text.PlainText
              width: parent.width * 0.22
              anchors.verticalCenter: parent.verticalCenter
              elide: Text.ElideRight
              text: root.displayName(rowDelegate.host)
              color: DoctorPalette.text
              font.family: DoctorPalette.sans
              font.pixelSize: Style.font.bodySmall
              font.bold: true
            }

            Text {
              textFormat: Text.PlainText
              width: parent.width * 0.14
              anchors.verticalCenter: parent.verticalCenter
              elide: Text.ElideRight
              text: {
                var v = String(rowDelegate.host.vendor || "")
                if (v === "" && rowDelegate.host.macPrivate) return "Private"
                return v
              }
              color: DoctorPalette.secondary
              font.family: DoctorPalette.sans
              font.pixelSize: Style.font.bodySmall
            }

            Item {
              width: parent.width * 0.24
              height: parent.height
              clip: true
              Row {
                spacing: 5
                anchors.verticalCenter: parent.verticalCenter
                Repeater {
                  model: (rowDelegate.host.ports || []).slice(0, 3)
                  PortBadge {
                    required property var modelData
                    port: modelData.port
                    service: modelData.service
                    klass: modelData.class
                    showService: true
                    fontFamily: DoctorPalette.sans
                  }
                }
                Text {
                  visible: (rowDelegate.host.ports || []).length > 3
                  textFormat: Text.PlainText
                  text: "+" + ((rowDelegate.host.ports || []).length - 3)
                  color: DoctorPalette.muted
                  font.family: DoctorPalette.sans
                  font.pixelSize: Style.font.caption
                  anchors.verticalCenter: parent.verticalCenter
                }
                Text {
                  visible: (rowDelegate.host.ports || []).length === 0
                  textFormat: Text.PlainText
                  text: "—"
                  color: DoctorPalette.muted
                  font.family: DoctorPalette.sans
                  font.pixelSize: Style.font.bodySmall
                  anchors.verticalCenter: parent.verticalCenter
                }
              }
            }

            Text {
              textFormat: Text.PlainText
              width: parent.width * 0.11
              anchors.verticalCenter: parent.verticalCenter
              text: {
                void root.ageTick
                return DoctorPalette.ageText(rowDelegate.host.lastSeen || "")
              }
              color: DoctorPalette.secondary
              font.family: DoctorPalette.sans
              font.pixelSize: Style.font.caption
              elide: Text.ElideRight
            }

            Row {
              width: parent.width * 0.13
              height: parent.height
              spacing: 7
              StatusDot {
                online: !!rowDelegate.host.online
                anchors.verticalCenter: parent.verticalCenter
              }
              Text {
                textFormat: Text.PlainText
                text: rowDelegate.host.online ? "Online" : "Offline"
                color: rowDelegate.host.online ? DoctorPalette.green : DoctorPalette.muted
                font.family: DoctorPalette.sans
                font.pixelSize: Style.font.caption
                anchors.verticalCenter: parent.verticalCenter
              }
            }
          }

          MouseArea {
            id: rowHover
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: {
              root.expandedIp = rowDelegate.expanded ? "" : rowDelegate.ip
              root.hostSelected(rowDelegate.ip)
            }
          }
        }

        Rectangle {
          visible: rowDelegate.expanded
          width: rowDelegate.width
          height: rowDelegate.expanded ? detailColumn.implicitHeight + 16 : 0
          radius: DoctorPalette.radius
          color: DoctorPalette.alpha(DoctorPalette.text, 0.05)
          border.width: 1
          border.color: DoctorPalette.border

          Column {
            id: detailColumn
            x: 34
            y: 8
            width: parent.width - 44
            spacing: 6

            Text {
              textFormat: Text.PlainText
              width: parent.width
              wrapMode: Text.WordWrap
              text: {
                var h = rowDelegate.host
                var parts = []
                if (String(h.mac || "") !== "") parts.push(String(h.mac))
                parts.push("type " + String(h.type || "unknown"))
                if (h.latencyMs !== null && h.latencyMs !== undefined)
                  parts.push(String(h.latencyMs) + " ms")
                if (String(h.network || "") !== "")
                  parts.push("network " + String(h.network))
                if (Array.isArray(h.mdnsServices) && h.mdnsServices.length > 0)
                  parts.push("mDNS " + h.mdnsServices.join(", "))
                if (String(h.note || "") !== "")
                  parts.push("note: " + String(h.note))
                parts.push("via " + String(h.via || "scan"))
                return parts.join("  ·  ")
              }
              color: DoctorPalette.secondary
              font.family: root.fontMono
              font.pixelSize: Style.font.caption
            }

            Flow {
              width: parent.width
              spacing: 5
              Repeater {
                model: rowDelegate.host.ports || []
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

            Row {
              spacing: 6
              Rectangle {
                implicitWidth: cpIpTxt.implicitWidth + 14
                height: 22
                radius: DoctorPalette.radius
                color: cpIpHover.containsMouse ? DoctorPalette.hover : "transparent"
                border.width: 1
                border.color: DoctorPalette.borderStrong
                Text {
                  id: cpIpTxt
                  textFormat: Text.PlainText
                  anchors.centerIn: parent
                  text: "Copy IP"
                  color: DoctorPalette.text
                  font.family: DoctorPalette.sans
                  font.pixelSize: Style.font.caption
                }
                MouseArea {
                  id: cpIpHover
                  anchors.fill: parent
                  hoverEnabled: true
                  cursorShape: Qt.PointingHandCursor
                  onClicked: root.actionRequested({ kind: "copy", text: rowDelegate.ip, label: rowDelegate.ip })
                }
              }
            }
          }
        }
      }

      Text {
        textFormat: Text.PlainText
        visible: root.filteredHosts.length === 0
        anchors.horizontalCenter: parent.horizontalCenter
        y: 24
        text: "No devices match this view."
        color: DoctorPalette.muted
        font.family: DoctorPalette.sans
        font.pixelSize: Style.font.bodySmall
      }
    }

    SlimScrollBar {
      id: deviceScrollBar
      anchors.top: parent.top
      anchors.bottom: parent.bottom
      anchors.right: parent.right
      activeScroll: deviceList.contentHeight > deviceList.height + 1
      viewportHeight: deviceList.height
      ink: DoctorPalette.text
    }
  }
}
