import QtQuick
import QtQuick.Controls
import qs.Commons
import qs.Ui

// This machine: virtualized listening sockets and live connections with
// systemd unit badges, firewall exposure, and direct process/container/unit actions.
Item {
  id: root
  property string fontMono: "monospace"
  property string hostname: ""
  property var identity: ({})
  property var listeners: []
  property var connections: []
  property string scannedAt: ""
  property int ageTick: 0
  property bool failed: false
  property string searchText: ""
  property string expandedListenKey: ""
  signal refreshRequested
  signal actionRequested(var request)

  function listenKey(l) {
    return String(l.proto || "") + ":" + l.port + ":" + String(l.bind || "") + ":" + String(l.pid || "")
  }

  function listenerUrl(l) {
    if (String(l.proto || "tcp").indexOf("udp") === 0) return ""
    var scheme = (l.port === 443 || l.port === 8443 || l.port === 8920 || l.port === 9443) ? "https" : "http"
    return scheme + "://localhost:" + l.port
  }

  function listenerAppLabel(l) {
    var c = String(l.container || "")
    if (c !== "") return String(l.image || "") !== "" ? c + " (" + String(l.image) + ")" : c
    var app = String(l.app || "")
    var proc = String(l.process || "")
    var unit = String(l.unit || "")
    var pid = (l.pid !== undefined && l.pid !== null) ? " · " + l.pid : ""
    var head = (app !== "" && proc !== "" && app.toLowerCase() !== proc.toLowerCase())
      ? (app + " (" + proc + ")")
      : (app !== "" ? app : proc)
    if (head !== "") return head + (unit !== "" ? " · " + unit : "") + pid
    return "system"
  }

  function listenerDetail(l) {
    var parts = [String(l.proto || "tcp").toUpperCase(), "bind " + String(l.bind || "")]
    if (l.pid !== undefined && l.pid !== null) parts.push("PID " + l.pid)
    if (String(l.process || "") !== "") parts.push("proc " + String(l.process))
    if (String(l.unit || "") !== "")
      parts.push("unit " + String(l.unit) + (l.unitScope ? " (" + l.unitScope + ")" : ""))
    if (String(l.firewall || "") !== "") parts.push("fw " + String(l.firewall))
    if (String(l.container || "") !== "") {
      var ct = String(l.container)
      if (String(l.runtime || "") !== "") ct += " [" + String(l.runtime) + "]"
      if (String(l.image || "") !== "") ct += " (" + String(l.image) + ")"
      parts.push("container " + ct)
    }
    var lines = [parts.join("  ·  ")]
    if (String(l.command || "") !== "") lines.push(String(l.command))
    return lines.join("\n")
  }

  readonly property var filteredListeners: {
    var q = String(searchText || "").trim().toLowerCase()
    if (q === "") return listeners
    var out = []
    for (var i = 0; i < listeners.length; i++) {
      var l = listeners[i]
      var hay = (String(l.port) + " " + String(l.proto || "") + " "
        + String(l.service || "") + " " + String(l["class"] || "") + " "
        + String(l.app || "") + " " + String(l.process || "") + " "
        + String(l.unit || "") + " " + String(l.runtime || "") + " "
        + String(l.pid || "") + " " + String(l.command || "") + " "
        + String(l.container || "") + " " + String(l.image || "") + " "
        + String(l.bind || "")).toLowerCase()
      if (hay.indexOf(q) >= 0) out.push(l)
    }
    return out
  }

  readonly property var filteredConnections: {
    var q = String(searchText || "").trim().toLowerCase()
    if (q === "") return connections
    var out = []
    for (var i = 0; i < connections.length; i++) {
      var c = connections[i]
      var hay = (String(c.app || "") + " " + String(c.process || "") + " "
        + String(c.pid || "") + " " + String(c.remoteIp || "") + " "
        + String(c.remoteName || "") + " " + String(c.remotePort || "") + " "
        + String(c.remoteKind || "")).toLowerCase()
      if (hay.indexOf(q) >= 0) out.push(c)
    }
    return out
  }

  readonly property int lanPeers: {
    var seen = {}
    var n = 0
    for (var i = 0; i < connections.length; i++) {
      var c = connections[i]
      if (c.remoteKind === "lan" && !seen[c.remoteIp]) { seen[c.remoteIp] = true; n++ }
    }
    return n
  }

  readonly property var kindBreakdown: {
    var counts = {}
    var total = 0
    for (var i = 0; i < connections.length; i++) {
      var k = String(connections[i].remoteKind || "unknown")
      counts[k] = (counts[k] || 0) + 1
      total++
    }
    var order = [["lan", DoctorPalette.teal], ["private", DoctorPalette.blue],
                 ["internet", DoctorPalette.secondary], ["loopback", DoctorPalette.muted],
                 ["unknown", DoctorPalette.muted]]
    var out = []
    for (var j = 0; j < order.length; j++)
      if (counts[order[j][0]])
        out.push({ kind: order[j][0], count: counts[order[j][0]],
                   color: order[j][1],
                   fraction: counts[order[j][0]] / Math.max(1, total) })
    return out
  }

  Column {
    anchors.fill: parent
    anchors.margins: 18
    spacing: 14

    Row {
      id: headerRow
      spacing: 10
      Text {
        textFormat: Text.PlainText
        text: {
          var label = root.hostname !== "" ? root.hostname
            : String(root.identity.label || "")
          return label !== "" ? label : "This machine"
        }
        color: DoctorPalette.text
        font.family: DoctorPalette.sans
        font.pixelSize: Style.font.title
        font.bold: true
      }
      Text {
        textFormat: Text.PlainText
        visible: text !== ""
        text: {
          var parts = []
          if (String(root.identity.manufacturer || "") !== "")
            parts.push(String(root.identity.manufacturer))
          if (String(root.identity.model || "") !== "")
            parts.push(String(root.identity.model))
          return parts.join(" · ")
        }
        color: DoctorPalette.muted
        font.family: DoctorPalette.sans
        font.pixelSize: Style.font.caption
        anchors.verticalCenter: parent.verticalCenter
      }
      Text {
        textFormat: Text.PlainText
        text: {
          void root.ageTick
          return root.failed ? "socket read failed" : "live · " + DoctorPalette.ageText(root.scannedAt)
        }
        color: root.failed ? DoctorPalette.red : DoctorPalette.muted
        font.family: DoctorPalette.sans
        font.pixelSize: Style.font.caption
        anchors.verticalCenter: parent.verticalCenter
      }
      Item { width: 4; height: 1 }
      Rectangle {
        width: 26
        height: 26
        radius: DoctorPalette.radius
        color: refreshHover.containsMouse ? DoctorPalette.hover : "transparent"
        border.width: 1
        border.color: refreshHover.containsMouse ? DoctorPalette.borderStrong : DoctorPalette.border
        Behavior on color { ColorAnimation { duration: Style.duration(80) } }
        Text {
          textFormat: Text.PlainText
          anchors.centerIn: parent
          text: "\u{F0450}"
          color: refreshHover.containsMouse ? DoctorPalette.text : DoctorPalette.secondary
          font.family: root.fontMono
          font.pixelSize: 12
        }
        MouseArea {
          id: refreshHover
          anchors.fill: parent
          hoverEnabled: true
          cursorShape: Qt.PointingHandCursor
          onClicked: root.refreshRequested()
        }
      }
    }

    // Stat tiles
    Row {
      id: tilesRow
      width: parent.width
      spacing: 10

      Repeater {
        model: [
          { label: "LISTENING", value: root.listeners.length, tint: DoctorPalette.text },
          { label: "TALKING", value: root.connections.length, tint: DoctorPalette.text },
          { label: "LAN PEERS", value: root.lanPeers, tint: DoctorPalette.teal }
        ]

        Rectangle {
          required property var modelData
          width: (parent.width - 20) / 3
          height: 64
          radius: DoctorPalette.radius
          color: DoctorPalette.surface
          border.width: 1
          border.color: DoctorPalette.border

          Column {
            x: 14
            anchors.verticalCenter: parent.verticalCenter
            spacing: 2
            Text {
              textFormat: Text.PlainText
              text: String(modelData.value)
              color: modelData.tint
              font.family: DoctorPalette.sans
              font.pixelSize: Style.font.display
              font.bold: true
            }
            Text {
              textFormat: Text.PlainText
              text: modelData.label
              color: DoctorPalette.secondary
              font.family: DoctorPalette.sans
              font.pixelSize: Style.font.caption
              font.bold: true
              font.letterSpacing: 1.2
            }
          }
        }
      }
    }

    // Traffic mix bar
    Column {
      id: mixBlock
      visible: root.kindBreakdown.length > 0
      width: parent.width
      spacing: 6

      Rectangle {
        width: parent.width
        height: 5
        radius: DoctorPalette.radius
        color: DoctorPalette.alpha(DoctorPalette.text, 0.08)
        clip: true
        Row {
          anchors.fill: parent
          Repeater {
            model: root.kindBreakdown
            Rectangle {
              required property var modelData
              width: Math.max(1, modelData.fraction * parent.width)
              height: parent.height
              color: modelData.color
            }
          }
        }
      }
      Flow {
        width: parent.width
        spacing: 14
        Repeater {
          model: root.kindBreakdown
          Row {
            required property var modelData
            spacing: 6
            Rectangle {
              width: 7
              height: 7
              radius: DoctorPalette.radius
              color: modelData.color
              anchors.verticalCenter: parent.verticalCenter
            }
            Text {
              textFormat: Text.PlainText
              text: modelData.count + " " + modelData.kind
              color: DoctorPalette.secondary
              font.family: DoctorPalette.sans
              font.pixelSize: Style.font.caption
              anchors.verticalCenter: parent.verticalCenter
            }
          }
        }
      }
    }

    // Two virtualized tables side by side
    Row {
      width: parent.width
      height: Math.max(0, parent.height - headerRow.implicitHeight - tilesRow.implicitHeight
        - (mixBlock.visible ? mixBlock.implicitHeight + 3 * 14 : 2 * 14))
      spacing: 14

      // Listeners
      Rectangle {
        width: (parent.width - 14) / 2
        height: parent.height
        radius: DoctorPalette.radius
        color: DoctorPalette.surface
        border.width: 1
        border.color: DoctorPalette.border

        Column {
          anchors.fill: parent
          anchors.margins: 12
          spacing: 8

          Text {
            id: listenHeading
            textFormat: Text.PlainText
            text: root.searchText.trim() !== ""
              ? "LISTENING · " + root.filteredListeners.length + " / " + root.listeners.length
              : "LISTENING · " + root.listeners.length
            color: DoctorPalette.secondary
            font.family: DoctorPalette.sans
            font.pixelSize: Style.font.caption
            font.bold: true
            font.letterSpacing: 1.2
          }

          Rectangle { width: parent.width; height: 1; color: DoctorPalette.border }

          Item {
            width: parent.width
            height: Math.max(0, parent.height - listenHeading.implicitHeight - 1 - 16)

            ListView {
              id: listenList
              anchors.top: parent.top
              anchors.bottom: parent.bottom
              anchors.left: parent.left
              anchors.right: parent.right
              anchors.rightMargin: listenScrollBar.gutter
              clip: true
              spacing: 2
              reuseItems: true
              cacheBuffer: 200
              boundsBehavior: Flickable.StopAtBounds
              interactive: listenScrollBar.activeScroll
              ScrollBar.vertical: listenScrollBar

              model: root.filteredListeners

              delegate: Column {
                id: listenItem
                required property var modelData
                readonly property string rowKey: root.listenKey(modelData)
                readonly property bool expanded: root.expandedListenKey === rowKey
                readonly property bool lanOpen: String(modelData.scope) === "all interfaces"
                readonly property bool isUdp: String(modelData.proto || "").indexOf("udp") === 0
                width: ListView.view ? ListView.view.width : 0

                Rectangle {
                  width: listenItem.width
                  height: 34
                  radius: DoctorPalette.radius
                  color: listenItem.expanded ? DoctorPalette.raised
                    : (listenHover.containsMouse ? DoctorPalette.hover : "transparent")
                  border.width: listenItem.expanded || listenHover.containsMouse ? 1 : 0
                  border.color: listenItem.expanded ? DoctorPalette.borderStrong : DoctorPalette.border
                  Behavior on color { ColorAnimation { duration: Style.duration(80) } }

                  Row {
                    x: 8
                    width: parent.width - 16
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: 8

                    Rectangle {
                      width: 6
                      height: 6
                      radius: 3
                      color: listenItem.lanOpen ? DoctorPalette.red : "transparent"
                      anchors.verticalCenter: parent.verticalCenter
                    }
                    Text {
                      textFormat: Text.PlainText
                      width: 48
                      text: String(listenItem.modelData.port)
                      color: DoctorPalette.text
                      font.family: root.fontMono
                      font.pixelSize: Style.font.body
                      font.bold: true
                      anchors.verticalCenter: parent.verticalCenter
                    }
                    Text {
                      textFormat: Text.PlainText
                      width: 80
                      text: String(listenItem.modelData.service)
                      color: DoctorPalette.classColor(listenItem.modelData["class"])
                      font.family: DoctorPalette.sans
                      font.pixelSize: Style.font.bodySmall
                      elide: Text.ElideRight
                      anchors.verticalCenter: parent.verticalCenter
                    }
                    Text {
                      textFormat: Text.PlainText
                      width: Math.max(0, parent.width - 6 - 48 - 80 - (listenItem.isUdp ? 68 : 40) - 32)
                      text: root.listenerAppLabel(listenItem.modelData)
                      color: (String(listenItem.modelData.app || "") !== ""
                        || String(listenItem.modelData.process || "") !== ""
                        || String(listenItem.modelData.container || "") !== "") ? DoctorPalette.text : DoctorPalette.secondary
                      font.family: DoctorPalette.sans
                      font.pixelSize: Style.font.caption
                      elide: Text.ElideRight
                      anchors.verticalCenter: parent.verticalCenter
                    }
                    Text {
                      visible: listenItem.isUdp
                      textFormat: Text.PlainText
                      text: "UDP"
                      color: DoctorPalette.muted
                      font.family: DoctorPalette.sans
                      font.pixelSize: 9
                      font.bold: true
                      anchors.verticalCenter: parent.verticalCenter
                    }
                    Text {
                      textFormat: Text.PlainText
                      text: listenItem.lanOpen ? "LAN" : "local"
                      color: listenItem.lanOpen ? DoctorPalette.red : DoctorPalette.muted
                      font.family: DoctorPalette.sans
                      font.pixelSize: Style.font.caption
                      font.bold: listenItem.lanOpen
                      font.letterSpacing: listenItem.lanOpen ? 1.2 : 0
                      anchors.verticalCenter: parent.verticalCenter
                    }
                  }

                  MouseArea {
                    id: listenHover
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: root.expandedListenKey = listenItem.expanded ? "" : listenItem.rowKey
                  }
                }

                Rectangle {
                  visible: listenItem.expanded
                  width: listenItem.width
                  height: listenItem.expanded ? listenDetailCol.implicitHeight + 14 : 0
                  radius: DoctorPalette.radius
                  color: DoctorPalette.alpha(DoctorPalette.text, 0.05)
                  border.width: 1
                  border.color: DoctorPalette.border

                  Column {
                    id: listenDetailCol
                    x: 10
                    y: 7
                    width: parent.width - 20
                    spacing: 6

                    Text {
                      textFormat: Text.PlainText
                      width: parent.width
                      wrapMode: Text.WrapAnywhere
                      text: root.listenerDetail(listenItem.modelData)
                      color: DoctorPalette.secondary
                      font.family: root.fontMono
                      font.pixelSize: Style.font.caption
                    }

                    Flow {
                      width: parent.width
                      spacing: 6

                      MachBtn {
                        visible: root.listenerUrl(listenItem.modelData) !== ""
                        label: "Open"
                        onClicked: root.actionRequested({ kind: "open", url: root.listenerUrl(listenItem.modelData) })
                      }
                      MachBtn {
                        visible: root.listenerUrl(listenItem.modelData) !== ""
                        label: "Copy URL"
                        onClicked: root.actionRequested({ kind: "copy", text: root.listenerUrl(listenItem.modelData), label: root.listenerUrl(listenItem.modelData) })
                      }
                      MachBtn {
                        visible: String(listenItem.modelData.command || "") !== ""
                        label: "Copy Cmd"
                        onClicked: root.actionRequested({ kind: "copy", text: listenItem.modelData.command, label: "command" })
                      }
                      MachBtn {
                        visible: !!listenItem.modelData.owned && listenItem.modelData.pid > 1 && listenItem.modelData.start > 0
                        label: "Terminate"
                        destructive: true
                        onClicked: root.actionRequested({
                          kind: "signal",
                          signal: "term",
                          pid: listenItem.modelData.pid,
                          start: listenItem.modelData.start,
                          label: listenItem.modelData.app || listenItem.modelData.process,
                          confirmText: "Terminate",
                          confirmMessage: "Terminate " + (listenItem.modelData.app || listenItem.modelData.process) + " (PID " + listenItem.modelData.pid + ") on :" + listenItem.modelData.port + "?"
                        })
                      }
                      MachBtn {
                        visible: !!listenItem.modelData.owned && listenItem.modelData.pid > 1 && listenItem.modelData.start > 0
                        label: "Kill"
                        destructive: true
                        onClicked: root.actionRequested({
                          kind: "signal",
                          signal: "kill",
                          pid: listenItem.modelData.pid,
                          start: listenItem.modelData.start,
                          label: listenItem.modelData.app || listenItem.modelData.process,
                          confirmText: "Kill",
                          confirmMessage: "Force kill " + (listenItem.modelData.app || listenItem.modelData.process) + " (PID " + listenItem.modelData.pid + ")?"
                        })
                      }
                      MachBtn {
                        visible: String(listenItem.modelData.containerId || "") !== ""
                        label: "Stop Container"
                        destructive: true
                        onClicked: root.actionRequested({
                          kind: "stop",
                          containerId: listenItem.modelData.containerId,
                          label: listenItem.modelData.container,
                          confirmText: "Stop",
                          confirmMessage: "Stop container " + listenItem.modelData.container + "?"
                        })
                      }
                      MachBtn {
                        visible: String(listenItem.modelData.unit || "") !== "" && listenItem.modelData.unitScope === "user"
                        label: "Stop Unit"
                        destructive: true
                        onClicked: root.actionRequested({
                          kind: "unit",
                          action: "stop",
                          unit: listenItem.modelData.unit,
                          confirmText: "Stop",
                          confirmMessage: "Stop user systemd unit " + listenItem.modelData.unit + "?"
                        })
                      }
                      MachBtn {
                        visible: String(listenItem.modelData.unit || "") !== "" && listenItem.modelData.unitScope === "user"
                        label: "Restart Unit"
                        onClicked: root.actionRequested({
                          kind: "unit",
                          action: "restart",
                          unit: listenItem.modelData.unit,
                          confirmText: "Restart",
                          confirmMessage: "Restart user systemd unit " + listenItem.modelData.unit + "?"
                        })
                      }
                    }
                  }
                }
              }
            }

            SlimScrollBar {
              id: listenScrollBar
              anchors.top: parent.top
              anchors.bottom: parent.bottom
              anchors.right: parent.right
              activeScroll: listenList.contentHeight > listenList.height + 1
              viewportHeight: listenList.height
              ink: DoctorPalette.text
            }
          }
        }
      }

      // Connections
      Rectangle {
        width: (parent.width - 14) / 2
        height: parent.height
        radius: DoctorPalette.radius
        color: DoctorPalette.surface
        border.width: 1
        border.color: DoctorPalette.border

        Column {
          anchors.fill: parent
          anchors.margins: 12
          spacing: 8

          Text {
            id: connHeading
            textFormat: Text.PlainText
            text: root.searchText.trim() !== ""
              ? "TALKING TO · " + root.filteredConnections.length + " / " + root.connections.length
              : "TALKING TO · " + root.connections.length
            color: DoctorPalette.secondary
            font.family: DoctorPalette.sans
            font.pixelSize: Style.font.caption
            font.bold: true
            font.letterSpacing: 1.2
          }

          Rectangle { width: parent.width; height: 1; color: DoctorPalette.border }

          Item {
            width: parent.width
            height: Math.max(0, parent.height - connHeading.implicitHeight - 1 - 16)

            ListView {
              id: connList
              anchors.top: parent.top
              anchors.bottom: parent.bottom
              anchors.left: parent.left
              anchors.right: parent.right
              anchors.rightMargin: connScrollBar.gutter
              clip: true
              spacing: 2
              reuseItems: true
              cacheBuffer: 200
              boundsBehavior: Flickable.StopAtBounds
              interactive: connScrollBar.activeScroll
              ScrollBar.vertical: connScrollBar

              model: root.filteredConnections

              delegate: Rectangle {
                id: connRowCard
                required property var modelData
                readonly property color kindColor: {
                  switch (String(modelData.remoteKind)) {
                    case "lan": return DoctorPalette.teal
                    case "private": return DoctorPalette.blue
                    case "internet": return DoctorPalette.secondary
                    default: return DoctorPalette.muted
                  }
                }
                width: ListView.view ? ListView.view.width : 0
                height: 34
                radius: DoctorPalette.radius
                color: connHover.containsMouse ? DoctorPalette.hover : "transparent"
                border.width: connHover.containsMouse ? 1 : 0
                border.color: DoctorPalette.border
                Behavior on color { ColorAnimation { duration: Style.duration(80) } }

                Row {
                  x: 8
                  width: parent.width - 16
                  anchors.verticalCenter: parent.verticalCenter
                  spacing: 10

                  Rectangle {
                    width: 6
                    height: 6
                    radius: DoctorPalette.radius
                    color: connRowCard.kindColor
                    anchors.verticalCenter: parent.verticalCenter
                  }
                  Text {
                    textFormat: Text.PlainText
                    width: 112
                    text: String(connRowCard.modelData.app || connRowCard.modelData.process || "system")
                    color: DoctorPalette.text
                    font.family: DoctorPalette.sans
                    font.pixelSize: Style.font.caption
                    elide: Text.ElideRight
                    anchors.verticalCenter: parent.verticalCenter
                  }
                  Text {
                    textFormat: Text.PlainText
                    width: Math.max(0, parent.width - 112 - 74 - 30 - 36)
                    text: {
                      var c = connRowCard.modelData
                      var nm = String(c.remoteName || "")
                      return (nm !== "" ? nm.replace(/\.local$/, "") : String(c.remoteIp))
                        + ":" + c.remotePort
                    }
                    color: connRowCard.kindColor
                    font.family: root.fontMono
                    font.pixelSize: Style.font.bodySmall
                    elide: Text.ElideRight
                    anchors.verticalCenter: parent.verticalCenter
                  }
                  Text {
                    textFormat: Text.PlainText
                    width: 30
                    text: String(connRowCard.modelData.state).slice(0, 4)
                    color: DoctorPalette.muted
                    font.family: DoctorPalette.sans
                    font.pixelSize: Style.font.caption
                    anchors.verticalCenter: parent.verticalCenter
                  }
                  Text {
                    textFormat: Text.PlainText
                    text: String(connRowCard.modelData.remoteKind).toUpperCase()
                    color: connRowCard.kindColor
                    font.family: DoctorPalette.sans
                    font.pixelSize: Style.font.caption
                    font.bold: true
                    anchors.verticalCenter: parent.verticalCenter
                  }
                }

                MouseArea {
                  id: connHover
                  anchors.fill: parent
                  hoverEnabled: true
                }
              }
            }

            SlimScrollBar {
              id: connScrollBar
              anchors.top: parent.top
              anchors.bottom: parent.bottom
              anchors.right: parent.right
              activeScroll: connList.contentHeight > connList.height + 1
              viewportHeight: connList.height
              ink: DoctorPalette.text
            }
          }
        }
      }
    }
  }

  component MachBtn: Rectangle {
    id: mb
    property string label: ""
    property bool destructive: false
    signal clicked()

    implicitWidth: mbTxt.implicitWidth + 12
    height: 22
    radius: DoctorPalette.radius
    color: mbHover.containsMouse
      ? DoctorPalette.alpha(destructive ? DoctorPalette.red : DoctorPalette.text, 0.16)
      : "transparent"
    border.width: 1
    border.color: DoctorPalette.alpha(destructive ? DoctorPalette.red : DoctorPalette.text, 0.35)

    Text {
      id: mbTxt
      textFormat: Text.PlainText
      anchors.centerIn: parent
      text: mb.label
      color: mb.destructive ? DoctorPalette.red : DoctorPalette.text
      font.family: DoctorPalette.sans
      font.pixelSize: Style.font.caption
      font.bold: mb.destructive
    }
    MouseArea {
      id: mbHover
      anchors.fill: parent
      hoverEnabled: true
      cursorShape: Qt.PointingHandCursor
      onClicked: mb.clicked()
    }
  }
}
