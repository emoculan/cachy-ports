import QtQuick
import QtQuick.Controls
import qs.Commons
import qs.Ui

// Vulnerabilities page: built-in connect-scan exposure rules merged with user
// rules.json custom rules and suppressions, virtualized and searchable.
Item {
  id: root
  property string fontMono: "monospace"
  property var hosts: []
  property var network: ({})
  property var rulesData: ({})
  property string searchText: ""
  signal inspectRequested(string ip, int port)
  signal suppressRequested(string ip, int port)

  function hostLabel(h) {
    if (String(h.alias || "") !== "") return String(h.alias)
    var nm = String(h.hostname || "")
    if (nm !== "") return nm.replace(/\.local$/, "")
    return String(h.ip)
  }

  function isSuppressed(ip, port) {
    var w = (root.rulesData && root.rulesData.watch) ? root.rulesData.watch : null
    var sup = (w && Array.isArray(w.suppress)) ? w.suppress : []
    for (var i = 0; i < sup.length; i++) {
      var s = sup[i]
      if (Number(s.port) !== Number(port)) continue
      if (String(s.ip || "") === "" || String(s.ip) === String(ip)) return true
    }
    return false
  }

  readonly property var findings: {
    var out = []
    var q = String(root.searchText || "").trim().toLowerCase()
    var customRules = (root.rulesData && root.rulesData.watch && Array.isArray(root.rulesData.watch.rules))
      ? root.rulesData.watch.rules : []

    function add(host, port, service, severity, title, detail) {
      if (root.isSuppressed(host.ip, port)) return
      var label = hostLabel(host)
      if (q !== "") {
        var hay = (String(host.ip) + " " + label + " " + port + " " + service + " " + title + " " + detail).toLowerCase()
        if (hay.indexOf(q) < 0) return
      }
      out.push({ ip: host.ip, hostLabel: label, port: port,
                 service: service, severity: severity, title: title,
                 detail: detail })
    }

    for (var i = 0; i < hosts.length; i++) {
      var h = hosts[i]
      var ports = h.ports || []
      for (var j = 0; j < ports.length; j++) {
        var p = ports[j].port
        if (p === 23 || p === 2323)
          add(h, p, "telnet", "review", "Telnet is plaintext",
              "Credentials and traffic cross the LAN unencrypted. SSH is the safe replacement.")
        else if (p === 21)
          add(h, p, "ftp", "review", "FTP is plaintext",
              "FTP sends credentials unencrypted. Prefer SFTP or a share instead.")
        else if (p === 3306 || p === 5432 || p === 6379 || p === 27017)
          add(h, p, ports[j].service, "review", "Database reachable from the LAN",
              "Any device on the network can attempt a login. Bind to loopback unless the LAN needs it.")
        else if (p === 5900 || p === 5901)
          add(h, p, "vnc", "review", "VNC remote desktop reachable",
              "VNC auth is weak by design. Keep it loopback-only or tunnel it over SSH.")
        else if (p === 3389)
          add(h, p, "rdp", "note", "Remote Desktop reachable from the LAN",
              "Expected on Windows hosts; worth knowing it answers here.")
        else if (p === 9100)
          add(h, p, "jetdirect", "note", "Raw printer port open",
              "Port 9100 prints whatever it receives. Fine on a trusted LAN.")
        else if (p === 1883)
          add(h, p, "mqtt", "note", "MQTT broker reachable",
              "Home-automation brokers often allow anonymous reads. Check its ACL.")
        else if (p === 8080 || p === 8000 || p === 3000 || p === 5000
                 || p === 8888 || p === 8081)
          add(h, p, ports[j].service, "note", "Web admin or dev server",
              "Alternate web ports often hold admin panels. Confirm it asks for a login.")
        else if (p === 53 && !h.isGateway)
          add(h, p, "dns", "note", "DNS resolver on a non-gateway host",
              "Pi-hole or a resolver appliance is fine; just know it is answering.")

        for (var c = 0; c < customRules.length; c++) {
          var cr = customRules[c]
          if (Array.isArray(cr.ports) && cr.ports.indexOf(p) >= 0) {
            add(h, p, ports[j].service, String(cr.severity || "note"),
                String(cr.title || ("Port " + p + " rule")),
                String(cr.detail || "Matched custom rule from rules.json."))
          }
        }
      }
    }
    var rank = { review: 0, note: 1 }
    out.sort(function(a, b) { return (rank[a.severity] || 1) - (rank[b.severity] || 1) })
    return out
  }

  Column {
    anchors.fill: parent
    anchors.margins: 18
    spacing: 12

    Row {
      id: watchHeader
      spacing: 10
      Text {
        textFormat: Text.PlainText
        text: "Vulnerabilities"
        color: DoctorPalette.text
        font.family: DoctorPalette.sans
        font.pixelSize: Style.font.title
        font.bold: true
      }
      Text {
        textFormat: Text.PlainText
        text: root.findings.length + " observations"
        color: DoctorPalette.muted
        font.family: DoctorPalette.sans
        font.pixelSize: Style.font.caption
        anchors.verticalCenter: parent.verticalCenter
      }
    }

    Rectangle {
      id: watchNotice
      width: parent.width
      height: 30
      radius: DoctorPalette.radius
      color: DoctorPalette.surface
      border.width: 1
      border.color: DoctorPalette.border
      Text {
        textFormat: Text.PlainText
        x: 10
        anchors.verticalCenter: parent.verticalCenter
        width: parent.width - 20
        elide: Text.ElideRight
        text: "Connect-scan observations + custom rules.json rules. Click a card to inspect or Suppress to silence."
        color: DoctorPalette.secondary
        font.family: DoctorPalette.sans
        font.pixelSize: Style.font.caption
      }
    }

    Item {
      width: parent.width
      height: Math.max(0, parent.height - watchHeader.implicitHeight - watchNotice.height - parent.spacing * 2)

      ListView {
        id: watchList
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.rightMargin: watchScrollBar.gutter
        clip: true
        spacing: 8
        reuseItems: true
        boundsBehavior: Flickable.StopAtBounds
        interactive: watchScrollBar.activeScroll
        ScrollBar.vertical: watchScrollBar

        model: root.findings

        delegate: Rectangle {
          id: findingCard
          required property var modelData
          readonly property bool review: modelData.severity === "review"
          width: ListView.view ? ListView.view.width : 0
          height: 56
          radius: DoctorPalette.radius
          color: cardHover.containsMouse ? DoctorPalette.hover : DoctorPalette.surface
          border.width: 1
          border.color: review ? DoctorPalette.alpha(DoctorPalette.red, 0.55) : DoctorPalette.border
          Behavior on color { ColorAnimation { duration: Style.duration(80) } }

          MouseArea {
            id: cardHover
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: root.inspectRequested(findingCard.modelData.ip, findingCard.modelData.port)
          }

          Row {
            x: 12
            anchors.verticalCenter: parent.verticalCenter
            width: Math.max(0, parent.width - 104)
            spacing: 12

            Rectangle {
              width: 8
              height: 8
              radius: DoctorPalette.radius
              color: findingCard.review ? DoctorPalette.red : DoctorPalette.blue
              anchors.verticalCenter: parent.verticalCenter
            }

            Column {
              width: parent.width * 0.40
              spacing: 2
              anchors.verticalCenter: parent.verticalCenter
              Text {
                textFormat: Text.PlainText
                text: findingCard.modelData.title
                color: DoctorPalette.text
                font.family: DoctorPalette.sans
                font.pixelSize: Style.font.bodySmall
                font.bold: true
                elide: Text.ElideRight
                width: parent.width
              }
              Text {
                textFormat: Text.PlainText
                text: findingCard.modelData.hostLabel
                  + "  ·  " + findingCard.modelData.ip
                  + "  ·  port " + findingCard.modelData.port
                color: DoctorPalette.muted
                font.family: DoctorPalette.sans
                font.pixelSize: Style.font.caption
                elide: Text.ElideRight
                width: parent.width
              }
            }

            Text {
              textFormat: Text.PlainText
              width: parent.width * 0.52
              anchors.verticalCenter: parent.verticalCenter
              text: findingCard.modelData.detail
              color: DoctorPalette.secondary
              font.family: DoctorPalette.sans
              font.pixelSize: Style.font.caption
              elide: Text.ElideRight
            }
          }

          Rectangle {
            anchors.right: parent.right
            anchors.rightMargin: 12
            anchors.verticalCenter: parent.verticalCenter
            width: 72
            height: 24
            radius: DoctorPalette.radius
            color: supHover.containsMouse ? DoctorPalette.raised : "transparent"
            border.width: 1
            border.color: DoctorPalette.borderStrong

            Text {
              textFormat: Text.PlainText
              anchors.centerIn: parent
              text: "Suppress"
              color: DoctorPalette.secondary
              font.family: DoctorPalette.sans
              font.pixelSize: Style.font.caption
            }
            MouseArea {
              id: supHover
              anchors.fill: parent
              hoverEnabled: true
              cursorShape: Qt.PointingHandCursor
              onClicked: root.suppressRequested(findingCard.modelData.ip, findingCard.modelData.port)
            }
          }
        }

        Text {
          textFormat: Text.PlainText
          visible: root.findings.length === 0
          anchors.horizontalCenter: parent.horizontalCenter
          y: 30
          text: "Nothing stands out in the latest scan.\nOpen ports exist, but none match the active watch rules."
          color: DoctorPalette.muted
          font.family: DoctorPalette.sans
          font.pixelSize: Style.font.bodySmall
          horizontalAlignment: Text.AlignHCenter
        }
      }

      SlimScrollBar {
        id: watchScrollBar
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        anchors.right: parent.right
        activeScroll: watchList.contentHeight > watchList.height + 1
        viewportHeight: watchList.height
        ink: DoctorPalette.text
      }
    }
  }
}
