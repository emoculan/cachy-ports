import QtQuick
import QtQuick.Controls
import qs.Commons
import qs.Ui

// Services aggregated across hosts — click any card to jump to Open Ports filtered to it.
Item {
  id: root
  property string fontMono: "monospace"
  property var hosts: []
  signal serviceSelected(string service)

  readonly property var groups: {
    var byService = {}
    var order = []
    for (var i = 0; i < hosts.length; i++) {
      var h = hosts[i]
      var ports = h.ports || []
      for (var j = 0; j < ports.length; j++) {
        var p = ports[j]
        var key = String(p.service)
        if (!byService[key]) {
          byService[key] = { service: key, klass: p["class"], hosts: [], ports: [], apps: [] }
          order.push(key)
        }
        var g = byService[key]
        if (g.hosts.indexOf(h.ip) < 0) g.hosts.push(h.ip)
        if (g.ports.indexOf(p.port) < 0) g.ports.push(p.port)
        var appName = String(p.app || p.container || p.process || "")
        if (appName !== "" && g.apps.indexOf(appName) < 0) g.apps.push(appName)
      }
    }
    order.sort(function(a, b) {
      return byService[b].hosts.length - byService[a].hosts.length
          || a.localeCompare(b)
    })
    return order.map(function(key) { return byService[key] })
  }

  Column {
    anchors.fill: parent
    anchors.margins: 18
    spacing: 10

    Row {
      id: svcHeader
      spacing: 10
      Text {
        textFormat: Text.PlainText
        text: "Services"
        color: DoctorPalette.text
        font.family: DoctorPalette.sans
        font.pixelSize: Style.font.title
        font.bold: true
      }
      Text {
        textFormat: Text.PlainText
        text: root.groups.length + " distinct services · click a card to filter Open Ports"
        color: DoctorPalette.muted
        font.family: DoctorPalette.sans
        font.pixelSize: Style.font.caption
        anchors.verticalCenter: parent.verticalCenter
      }
    }

    Item {
      width: parent.width
      height: Math.max(0, parent.height - svcHeader.implicitHeight - parent.spacing)

      Flickable {
        id: svcFlick
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.rightMargin: svcScrollBar.gutter
        contentWidth: width
        contentHeight: serviceFlow.implicitHeight
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        interactive: svcScrollBar.activeScroll
        ScrollBar.vertical: svcScrollBar

        Flow {
          id: serviceFlow
          width: parent.width
          spacing: 10

          Repeater {
            model: root.groups

            Rectangle {
              id: svcCard
              required property var modelData
              readonly property var group: modelData
              width: Math.min(330, Math.max(240, serviceFlow.width / 3 - 10))
              height: svcCard.group.apps.length > 0 ? 104 : 92
              radius: DoctorPalette.radius
              color: svcHover.containsMouse ? DoctorPalette.hover : DoctorPalette.surface
              border.width: 1
              border.color: svcHover.containsMouse ? DoctorPalette.borderStrong : DoctorPalette.border
              Behavior on color { ColorAnimation { duration: Style.duration(80) } }

              Column {
                x: 12
                y: 10
                width: parent.width - 24
                spacing: 5

                Row {
                  spacing: 8
                  Rectangle {
                    width: 8
                    height: 8
                    radius: DoctorPalette.radius
                    color: DoctorPalette.classColor(svcCard.group.klass)
                    anchors.verticalCenter: parent.verticalCenter
                  }
                  Text {
                    textFormat: Text.PlainText
                    text: svcCard.group.service
                    color: DoctorPalette.text
                    font.family: DoctorPalette.sans
                    font.pixelSize: Style.font.body
                    font.bold: true
                  }
                  Text {
                    textFormat: Text.PlainText
                    text: svcCard.group.klass
                    color: DoctorPalette.muted
                    font.family: DoctorPalette.sans
                    font.pixelSize: Style.font.caption
                    anchors.verticalCenter: parent.verticalCenter
                  }
                }

                Text {
                  textFormat: Text.PlainText
                  width: parent.width
                  elide: Text.ElideRight
                  text: svcCard.group.hosts.length + " host"
                    + (svcCard.group.hosts.length === 1 ? "" : "s")
                    + " · port" + (svcCard.group.ports.length === 1 ? " " : "s ")
                    + svcCard.group.ports.join(", ")
                  color: DoctorPalette.secondary
                  font.family: DoctorPalette.sans
                  font.pixelSize: Style.font.caption
                }

                Text {
                  visible: svcCard.group.apps.length > 0
                  width: parent.width
                  textFormat: Text.PlainText
                  elide: Text.ElideRight
                  text: svcCard.group.apps.slice(0, 3).join(", ")
                    + (svcCard.group.apps.length > 3 ? " +" + (svcCard.group.apps.length - 3) : "")
                  color: DoctorPalette.text
                  font.family: DoctorPalette.sans
                  font.pixelSize: Style.font.caption
                }

                Flow {
                  width: parent.width
                  spacing: 4
                  Repeater {
                    model: svcCard.group.hosts.slice(0, 5)
                    Text {
                      required property var modelData
                      textFormat: Text.PlainText
                      text: String(modelData)
                      color: DoctorPalette.secondary
                      font.family: root.fontMono
                      font.pixelSize: Style.font.caption
                    }
                  }
                  Text {
                    visible: svcCard.group.hosts.length > 5
                    textFormat: Text.PlainText
                    text: "+" + (svcCard.group.hosts.length - 5)
                    color: DoctorPalette.muted
                    font.family: root.fontMono
                    font.pixelSize: Style.font.caption
                  }
                }
              }

              MouseArea {
                id: svcHover
                anchors.fill: parent
                hoverEnabled: true
                cursorShape: Qt.PointingHandCursor
                onClicked: root.serviceSelected(svcCard.group.service)
              }
            }
          }
        }
      }

      SlimScrollBar {
        id: svcScrollBar
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        anchors.right: parent.right
        activeScroll: svcFlick.contentHeight > svcFlick.height + 1
        viewportHeight: svcFlick.height
        ink: DoctorPalette.text
      }
    }
  }
}
