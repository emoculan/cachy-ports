import QtQuick
import QtQuick.Controls
import qs.Commons
import qs.Ui

// Virtualized Open Ports view with sortable columns, systemd unit / firewall
// badges, Localhost toggle, and inline actions (Open, Copy, Terminate, Kill, Stop).
Item {
  id: root
  property string fontMono: "monospace"
  property var hosts: []
  property var localListeners: []
  property string machineHostname: ""
  property string selfIp: ""
  property string searchText: ""
  property bool includeLocalhost: false
  property string expandedKey: ""
  property string sortKey: "port"
  property bool sortAsc: true

  signal actionRequested(var request)

  function toggleSort(key) {
    if (root.sortKey === key) root.sortAsc = !root.sortAsc
    else { root.sortKey = key; root.sortAsc = true }
  }

  function rowUrl(r) {
    if (String(r.proto || "tcp").indexOf("udp") === 0) return ""
    var scheme = (r.port === 443 || r.port === 8443 || r.port === 8920 || r.port === 9443) ? "https" : "http"
    var host = (r.isLocalOnly || r.isSelf) ? "localhost" : String(r.ip || "localhost")
    return scheme + "://" + host + ":" + r.port
  }

  readonly property var localhostListeners: {
    var out = []
    var seen = {}
    for (var i = 0; i < localListeners.length; i++) {
      var l = localListeners[i]
      if (String(l.scope || "") !== "loopback only") continue
      var proto = String(l.proto || "tcp").indexOf("udp") === 0 ? "udp" : "tcp"
      var k = proto + ":" + l.port + ":" + String(l.bind || "")
      if (seen[k]) continue
      seen[k] = true
      out.push(l)
    }
    return out
  }

  function matchesQuery(row, q) {
    if (q === "") return true
    var hay = (String(row.port) + " " + String(row.proto || "") + " "
      + String(row.service || "") + " " + String(row.klass || "") + " "
      + String(row.app || "") + " " + String(row.process || "") + " "
      + String(row.unit || "") + " " + String(row.runtime || "") + " "
      + String(row.container || "") + " " + String(row.image || "") + " "
      + String(row.command || "") + " " + String(row.ip || "") + " "
      + String(row.name || "") + " " + String(row.pid || "")).toLowerCase()
    return hay.indexOf(q) >= 0
  }

  function appLabel(r) {
    var c = String(r.container || "")
    var img = String(r.image || "")
    if (c !== "") return img !== "" ? c + " (" + img + ")" : c
    var app = String(r.app || "")
    var proc = String(r.process || "")
    var unit = String(r.unit || "")
    var pid = (r.pid !== undefined && r.pid !== null) ? " [" + r.pid + "]" : ""
    var head = (app !== "" && proc !== "" && app.toLowerCase() !== proc.toLowerCase())
      ? (app + " · " + proc)
      : (app !== "" ? app : proc)
    if (head !== "") return head + (unit !== "" ? " · " + unit : "") + pid
    if (r.isSelf || r.isLocalOnly) return "system"
    return "—"
  }

  function detailText(r) {
    var parts = []
    parts.push(String(r.proto || "tcp").toUpperCase())
    if (String(r.bind || "") !== "") parts.push("bind " + String(r.bind))
    if (r.pid !== undefined && r.pid !== null) parts.push("PID " + r.pid)
    if (String(r.process || "") !== "") parts.push("proc " + String(r.process))
    if (String(r.unit || "") !== "")
      parts.push("unit " + String(r.unit) + (r.unitScope ? " (" + r.unitScope + ")" : ""))
    if (String(r.firewall || "") !== "") parts.push("firewall " + String(r.firewall))
    if (String(r.container || "") !== "") {
      var ct = String(r.container)
      if (String(r.runtime || "") !== "") ct += " [" + String(r.runtime) + "]"
      if (String(r.image || "") !== "") ct += " (" + String(r.image) + ")"
      parts.push("container " + ct)
    }
    var lines = [parts.join("  ·  ")]
    if (String(r.command || "") !== "") {
      lines.push(String(r.command))
    } else if (!r.isSelf && !r.isLocalOnly) {
      lines.push("Remote host — passive port match only (no banner probing).")
    } else {
      lines.push("Owned by another user or kernel; process command is hidden.")
    }
    return lines.join("\n")
  }

  readonly property var rows: {
    var out = []
    var q = String(searchText || "").trim().toLowerCase()
    for (var i = 0; i < hosts.length; i++) {
      var h = hosts[i]
      var ports = h.ports || []
      for (var j = 0; j < ports.length; j++) {
        var p = ports[j]
        var proto = String(p.proto || "tcp")
        var row = {
          key: h.ip + ":" + proto + ":" + p.port,
          port: p.port,
          service: String(p.service || proto),
          klass: String(p["class"] || "unknown"),
          proto: proto,
          ip: String(h.ip || ""),
          name: String(h.alias || h.hostname || h.vendor || ""),
          online: !!h.online,
          isSelf: !!h.isSelf,
          isLocalOnly: false,
          app: String(p.app || ""),
          process: String(p.process || ""),
          pid: p.pid !== undefined ? p.pid : null,
          start: p.start !== undefined ? p.start : null,
          owned: !!p.owned,
          command: String(p.command || ""),
          unit: String(p.unit || ""),
          unitScope: String(p.unitScope || ""),
          bind: String(p.bind || ""),
          container: String(p.container || ""),
          containerId: String(p.containerId || ""),
          runtime: String(p.runtime || ""),
          image: String(p.image || ""),
          firewall: String(p.firewall || "")
        }
        if (matchesQuery(row, q)) out.push(row)
      }
    }
    if (includeLocalhost) {
      for (var k = 0; k < localhostListeners.length; k++) {
        var l = localhostListeners[k]
        var lp = String(l.proto || "tcp")
        var lrow = {
          key: "local:" + lp + ":" + l.port + ":" + String(l.bind || ""),
          port: l.port,
          service: String(l.service || lp),
          klass: String(l["class"] || "unknown"),
          proto: lp,
          ip: String(l.bind || "127.0.0.1"),
          name: machineHostname !== "" ? machineHostname + " (local)" : "localhost",
          online: true,
          isSelf: true,
          isLocalOnly: true,
          app: String(l.app || ""),
          process: String(l.process || ""),
          pid: l.pid !== undefined ? l.pid : null,
          start: l.start !== undefined ? l.start : null,
          owned: !!l.owned,
          command: String(l.command || ""),
          unit: String(l.unit || ""),
          unitScope: String(l.unitScope || ""),
          bind: String(l.bind || ""),
          container: String(l.container || ""),
          containerId: String(l.containerId || ""),
          runtime: String(l.runtime || ""),
          image: String(l.image || ""),
          firewall: String(l.firewall || "")
        }
        if (matchesQuery(lrow, q)) out.push(lrow)
      }
    }
    var sk = root.sortKey
    var dir = root.sortAsc ? 1 : -1
    out.sort(function(a, b) {
      var cmp = 0
      if (sk === "port") cmp = a.port - b.port
      else if (sk === "service") cmp = a.service.localeCompare(b.service)
      else if (sk === "app") cmp = root.appLabel(a).localeCompare(root.appLabel(b))
      else if (sk === "class") cmp = a.klass.localeCompare(b.klass)
      else if (sk === "host") cmp = a.ip.localeCompare(b.ip)
      else if (sk === "device") cmp = a.name.localeCompare(b.name)
      if (cmp !== 0) return cmp * dir
      if (a.port !== b.port) return a.port - b.port
      return String(a.ip).localeCompare(String(b.ip))
    })
    return out
  }

  Column {
    anchors.fill: parent
    anchors.margins: 18
    spacing: 10

    Row {
      id: portsHeaderRow
      spacing: 10
      Text {
        textFormat: Text.PlainText
        text: "Open Ports"
        color: DoctorPalette.text
        font.family: DoctorPalette.sans
        font.pixelSize: Style.font.title
        font.bold: true
        anchors.verticalCenter: parent.verticalCenter
      }
      Text {
        textFormat: Text.PlainText
        text: root.rows.length + " listening services found"
        color: DoctorPalette.muted
        font.family: DoctorPalette.sans
        font.pixelSize: Style.font.caption
        anchors.verticalCenter: parent.verticalCenter
      }
      Rectangle {
        visible: root.localhostListeners.length > 0
        implicitWidth: localChipText.implicitWidth + 16
        implicitHeight: 24
        radius: DoctorPalette.radius
        color: root.includeLocalhost ? DoctorPalette.accentSoft
          : (localChipHover.containsMouse ? DoctorPalette.hover : "transparent")
        border.width: 1
        border.color: root.includeLocalhost ? DoctorPalette.accent : DoctorPalette.border
        anchors.verticalCenter: parent.verticalCenter
        Behavior on color { ColorAnimation { duration: Style.duration(80) } }

        Text {
          id: localChipText
          textFormat: Text.PlainText
          anchors.centerIn: parent
          text: "Localhost  " + root.localhostListeners.length
          color: root.includeLocalhost ? DoctorPalette.text : DoctorPalette.secondary
          font.family: DoctorPalette.sans
          font.pixelSize: Style.font.caption
          font.bold: root.includeLocalhost
        }

        MouseArea {
          id: localChipHover
          anchors.fill: parent
          hoverEnabled: true
          cursorShape: Qt.PointingHandCursor
          onClicked: root.includeLocalhost = !root.includeLocalhost
        }
      }
    }

    Item {
      id: portsColBar
      width: parent.width
      height: 32

      Rectangle {
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.rightMargin: portsScrollBar.gutter
        color: DoctorPalette.surface
        border.width: 1
        border.color: DoctorPalette.border
        radius: DoctorPalette.radius
        Row {
          anchors.fill: parent
          anchors.leftMargin: 10
          anchors.rightMargin: 10
          Repeater {
            model: [
              { key: "port", label: "PORT", w: 0.10 },
              { key: "service", label: "SERVICE", w: 0.15 },
              { key: "app", label: "APPLICATION", w: 0.27 },
              { key: "class", label: "CLASS", w: 0.10 },
              { key: "host", label: "HOST", w: 0.18 },
              { key: "device", label: "DEVICE", w: 0.20 }
            ]
            Item {
              id: pHdr
              required property var modelData
              width: parent.width * modelData.w
              height: parent.height
              Text {
                textFormat: Text.PlainText
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                text: pHdr.modelData.label + (root.sortKey === pHdr.modelData.key ? (root.sortAsc ? " ▲" : " ▼") : "")
                color: root.sortKey === pHdr.modelData.key ? DoctorPalette.text : DoctorPalette.secondary
                font.family: DoctorPalette.sans
                font.pixelSize: Style.font.caption
                font.bold: true
                font.letterSpacing: 1.0
                elide: Text.ElideRight
              }
              MouseArea {
                anchors.fill: parent
                cursorShape: Qt.PointingHandCursor
                onClicked: root.toggleSort(pHdr.modelData.key)
              }
            }
          }
        }
      }
    }

    Item {
      width: parent.width
      height: Math.max(0, parent.height - portsHeaderRow.implicitHeight - portsColBar.height - parent.spacing * 2)

      ListView {
        id: portsList
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.rightMargin: portsScrollBar.gutter
        clip: true
        spacing: 2
        reuseItems: true
        cacheBuffer: 240
        boundsBehavior: Flickable.StopAtBounds
        interactive: portsScrollBar.activeScroll
        ScrollBar.vertical: portsScrollBar

        model: root.rows

        delegate: Column {
          id: portEntry
          required property var modelData
          readonly property bool expanded: root.expandedKey === modelData.key
          width: ListView.view ? ListView.view.width : 0

          Rectangle {
            width: portEntry.width
            height: 36
            radius: DoctorPalette.radius
            color: portEntry.expanded ? DoctorPalette.raised
              : (rowHover.containsMouse ? DoctorPalette.hover : "transparent")
            border.width: portEntry.expanded || rowHover.containsMouse ? 1 : 0
            border.color: portEntry.expanded ? DoctorPalette.borderStrong : DoctorPalette.border
            Behavior on color { ColorAnimation { duration: Style.duration(80) } }

            Row {
              anchors.fill: parent
              anchors.leftMargin: 10
              anchors.rightMargin: 10

              Item {
                width: parent.width * 0.10
                height: parent.height
                PortBadge {
                  port: portEntry.modelData.port
                  service: portEntry.modelData.service
                  klass: portEntry.modelData.klass
                  fontFamily: DoctorPalette.sans
                  anchors.verticalCenter: parent.verticalCenter
                }
              }
              Text {
                textFormat: Text.PlainText
                width: parent.width * 0.15
                anchors.verticalCenter: parent.verticalCenter
                text: String(portEntry.modelData.service)
                color: DoctorPalette.classColor(portEntry.modelData.klass)
                font.family: DoctorPalette.sans
                font.pixelSize: Style.font.bodySmall
                font.bold: true
                elide: Text.ElideRight
              }
              Text {
                textFormat: Text.PlainText
                width: parent.width * 0.27
                anchors.verticalCenter: parent.verticalCenter
                text: root.appLabel(portEntry.modelData)
                color: (portEntry.modelData.app !== "" || portEntry.modelData.process !== ""
                  || portEntry.modelData.container !== "") ? DoctorPalette.text : DoctorPalette.muted
                font.family: DoctorPalette.sans
                font.pixelSize: Style.font.bodySmall
                elide: Text.ElideRight
              }
              Text {
                textFormat: Text.PlainText
                width: parent.width * 0.10
                anchors.verticalCenter: parent.verticalCenter
                text: String(portEntry.modelData.klass)
                color: DoctorPalette.secondary
                font.family: DoctorPalette.sans
                font.pixelSize: Style.font.caption
                elide: Text.ElideRight
              }
              Text {
                textFormat: Text.PlainText
                width: parent.width * 0.18
                anchors.verticalCenter: parent.verticalCenter
                text: String(portEntry.modelData.ip)
                color: DoctorPalette.text
                font.family: root.fontMono
                font.pixelSize: Style.font.bodySmall
                elide: Text.ElideRight
              }
              Text {
                textFormat: Text.PlainText
                width: parent.width * 0.20
                anchors.verticalCenter: parent.verticalCenter
                text: String(portEntry.modelData.name).replace(/\.local$/, "")
                color: DoctorPalette.secondary
                font.family: DoctorPalette.sans
                font.pixelSize: Style.font.bodySmall
                elide: Text.ElideRight
              }
            }

            MouseArea {
              id: rowHover
              anchors.fill: parent
              hoverEnabled: true
              cursorShape: Qt.PointingHandCursor
              onClicked: root.expandedKey = portEntry.expanded ? "" : portEntry.modelData.key
            }
          }

          Rectangle {
            visible: portEntry.expanded
            width: portEntry.width
            height: portEntry.expanded ? detailBox.implicitHeight + 16 : 0
            radius: DoctorPalette.radius
            color: DoctorPalette.alpha(DoctorPalette.text, 0.05)
            border.width: 1
            border.color: DoctorPalette.border

            Column {
              id: detailBox
              x: 14
              y: 8
              width: parent.width - 28
              spacing: 8

              Text {
                textFormat: Text.PlainText
                width: parent.width
                wrapMode: Text.WrapAnywhere
                text: root.detailText(portEntry.modelData)
                color: DoctorPalette.secondary
                font.family: root.fontMono
                font.pixelSize: Style.font.caption
              }

              Flow {
                width: parent.width
                spacing: 6

                PortActBtn {
                  visible: root.rowUrl(portEntry.modelData) !== ""
                  label: "Open URL"
                  onClicked: root.actionRequested({ kind: "open", url: root.rowUrl(portEntry.modelData) })
                }
                PortActBtn {
                  visible: root.rowUrl(portEntry.modelData) !== ""
                  label: "Copy URL"
                  onClicked: root.actionRequested({ kind: "copy", text: root.rowUrl(portEntry.modelData), label: root.rowUrl(portEntry.modelData) })
                }
                PortActBtn {
                  visible: portEntry.modelData.command !== ""
                  label: "Copy Command"
                  onClicked: root.actionRequested({ kind: "copy", text: portEntry.modelData.command, label: "command" })
                }
                PortActBtn {
                  visible: portEntry.modelData.owned && portEntry.modelData.pid > 1 && portEntry.modelData.start > 0
                  label: "Terminate"
                  destructive: true
                  onClicked: root.actionRequested({
                    kind: "signal",
                    signal: "term",
                    pid: portEntry.modelData.pid,
                    start: portEntry.modelData.start,
                    label: portEntry.modelData.app || portEntry.modelData.process,
                    confirmText: "Terminate",
                    confirmMessage: "Terminate " + (portEntry.modelData.app || portEntry.modelData.process) + " (PID " + portEntry.modelData.pid + ") on :" + portEntry.modelData.port + "?"
                  })
                }
                PortActBtn {
                  visible: portEntry.modelData.owned && portEntry.modelData.pid > 1 && portEntry.modelData.start > 0
                  label: "Kill (SIGKILL)"
                  destructive: true
                  onClicked: root.actionRequested({
                    kind: "signal",
                    signal: "kill",
                    pid: portEntry.modelData.pid,
                    start: portEntry.modelData.start,
                    label: portEntry.modelData.app || portEntry.modelData.process,
                    confirmText: "Kill",
                    confirmMessage: "Force kill " + (portEntry.modelData.app || portEntry.modelData.process) + " (PID " + portEntry.modelData.pid + ")?"
                  })
                }
                PortActBtn {
                  visible: portEntry.modelData.containerId !== ""
                  label: "Stop Container"
                  destructive: true
                  onClicked: root.actionRequested({
                    kind: "stop",
                    containerId: portEntry.modelData.containerId,
                    label: portEntry.modelData.container,
                    confirmText: "Stop",
                    confirmMessage: "Stop container " + portEntry.modelData.container + " serving :" + portEntry.modelData.port + "?"
                  })
                }
                PortActBtn {
                  visible: portEntry.modelData.unit !== "" && portEntry.modelData.unitScope === "user"
                  label: "Stop " + portEntry.modelData.unit
                  destructive: true
                  onClicked: root.actionRequested({
                    kind: "unit",
                    action: "stop",
                    unit: portEntry.modelData.unit,
                    confirmText: "Stop unit",
                    confirmMessage: "Stop user systemd service " + portEntry.modelData.unit + "?"
                  })
                }
              }
            }
          }
        }

        Text {
          textFormat: Text.PlainText
          visible: root.rows.length === 0
          anchors.horizontalCenter: parent.horizontalCenter
          y: 24
          text: root.searchText.trim() !== ""
            ? "No open ports match this filter."
            : "No open ports found yet. Run a scan."
          color: DoctorPalette.muted
          font.family: DoctorPalette.sans
          font.pixelSize: Style.font.bodySmall
        }
      }

      SlimScrollBar {
        id: portsScrollBar
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        anchors.right: parent.right
        activeScroll: portsList.contentHeight > portsList.height + 1
        viewportHeight: portsList.height
        ink: DoctorPalette.text
      }
    }
  }

  component PortActBtn: Rectangle {
    id: pab
    property string label: ""
    property bool destructive: false
    signal clicked()

    implicitWidth: pabTxt.implicitWidth + 14
    height: 22
    radius: DoctorPalette.radius
    color: pabHover.containsMouse
      ? DoctorPalette.alpha(destructive ? DoctorPalette.red : DoctorPalette.text, 0.16)
      : "transparent"
    border.width: 1
    border.color: DoctorPalette.alpha(destructive ? DoctorPalette.red : DoctorPalette.text, 0.35)

    Text {
      id: pabTxt
      textFormat: Text.PlainText
      anchors.centerIn: parent
      text: pab.label
      color: pab.destructive ? DoctorPalette.red : DoctorPalette.text
      font.family: DoctorPalette.sans
      font.pixelSize: Style.font.caption
      font.bold: pab.destructive
    }
    MouseArea {
      id: pabHover
      anchors.fill: parent
      hoverEnabled: true
      cursorShape: Qt.PointingHandCursor
      onClicked: pab.clicked()
    }
  }
}
