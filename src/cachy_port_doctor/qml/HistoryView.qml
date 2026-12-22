import QtQuick
import QtQuick.Controls
import qs.Commons
import qs.Ui

// Session scan history with per-scan host/port diffs (+added / -removed).
Item {
  id: root
  property string fontMono: "monospace"
  property var history: []
  property int expandedIndex: -1

  function diffSummary(entry) {
    var ah = (entry.addedHosts || []).length
    var rh = (entry.removedHosts || []).length
    var ap = (entry.addedPorts || []).length
    var rp = (entry.removedPorts || []).length
    var parts = []
    if (ah > 0) parts.push("+" + ah + " host" + (ah === 1 ? "" : "s"))
    if (rh > 0) parts.push("-" + rh + " host" + (rh === 1 ? "" : "s"))
    if (ap > 0) parts.push("+" + ap + " port" + (ap === 1 ? "" : "s"))
    if (rp > 0) parts.push("-" + rp + " port" + (rp === 1 ? "" : "s"))
    return parts.length > 0 ? parts.join(" · ") : "no change"
  }

  function hasDiff(entry) {
    return ((entry.addedHosts || []).length + (entry.removedHosts || []).length
      + (entry.addedPorts || []).length + (entry.removedPorts || []).length) > 0
  }

  Column {
    anchors.fill: parent
    anchors.margins: 18
    spacing: 10

    Row {
      id: histHeader
      spacing: 10
      Text {
        textFormat: Text.PlainText
        text: "History"
        color: DoctorPalette.text
        font.family: DoctorPalette.sans
        font.pixelSize: Style.font.title
        font.bold: true
      }
      Text {
        textFormat: Text.PlainText
        text: "kept in memory for this session · click a scan with changes to see diff"
        color: DoctorPalette.muted
        font.family: DoctorPalette.sans
        font.pixelSize: Style.font.caption
        anchors.verticalCenter: parent.verticalCenter
      }
    }

    Item {
      id: histColBar
      width: parent.width
      height: 32

      Rectangle {
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.rightMargin: histScrollBar.gutter
        color: DoctorPalette.surface
        border.width: 1
        border.color: DoctorPalette.border
        radius: DoctorPalette.radius
        Row {
          anchors.fill: parent
          anchors.leftMargin: 10
          anchors.rightMargin: 10
          Repeater {
            model: [["TIME", 0.24], ["PROFILE", 0.13], ["HOSTS", 0.10],
                    ["OPEN PORTS", 0.13], ["CHANGES", 0.26], ["DURATION", 0.14]]
            Text {
              required property var modelData
              textFormat: Text.PlainText
              width: parent.width * modelData[1]
              anchors.verticalCenter: parent.verticalCenter
              text: modelData[0]
              color: DoctorPalette.secondary
              font.family: DoctorPalette.sans
              font.pixelSize: Style.font.caption
              font.bold: true
              font.letterSpacing: 1.0
            }
          }
        }
      }
    }

    Item {
      width: parent.width
      height: Math.max(0, parent.height - histHeader.implicitHeight - histColBar.height - parent.spacing * 2)

      ListView {
        id: histList
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.rightMargin: histScrollBar.gutter
        clip: true
        spacing: 2
        reuseItems: true
        boundsBehavior: Flickable.StopAtBounds
        interactive: histScrollBar.activeScroll
        ScrollBar.vertical: histScrollBar

        model: root.history

        delegate: Column {
          id: histRow
          required property var modelData
          required property int index
          readonly property bool expanded: root.expandedIndex === index
          readonly property bool changed: root.hasDiff(modelData)
          width: ListView.view ? ListView.view.width : 0

          Rectangle {
            width: histRow.width
            height: 34
            radius: DoctorPalette.radius
            color: histRow.expanded ? DoctorPalette.raised : (histHover.containsMouse ? DoctorPalette.hover : "transparent")
            border.width: histRow.expanded || histHover.containsMouse ? 1 : 0
            border.color: histRow.expanded ? DoctorPalette.borderStrong : DoctorPalette.border
            Behavior on color { ColorAnimation { duration: Style.duration(80) } }

            Row {
              anchors.fill: parent
              anchors.leftMargin: 10
              anchors.rightMargin: 10
              Text {
                textFormat: Text.PlainText
                width: parent.width * 0.24
                anchors.verticalCenter: parent.verticalCenter
                text: String(histRow.modelData.at).replace("T", " ").slice(0, 19)
                color: DoctorPalette.text
                font.family: root.fontMono
                font.pixelSize: Style.font.bodySmall
              }
              Text {
                textFormat: Text.PlainText
                width: parent.width * 0.13
                anchors.verticalCenter: parent.verticalCenter
                text: histRow.modelData.profile === "quick" ? "Quick" : "Standard"
                color: DoctorPalette.secondary
                font.family: DoctorPalette.sans
                font.pixelSize: Style.font.bodySmall
              }
              Text {
                textFormat: Text.PlainText
                width: parent.width * 0.10
                anchors.verticalCenter: parent.verticalCenter
                text: String(histRow.modelData.hostsUp)
                color: DoctorPalette.text
                font.family: root.fontMono
                font.pixelSize: Style.font.bodySmall
              }
              Text {
                textFormat: Text.PlainText
                width: parent.width * 0.13
                anchors.verticalCenter: parent.verticalCenter
                text: String(histRow.modelData.openPorts)
                color: DoctorPalette.text
                font.family: root.fontMono
                font.pixelSize: Style.font.bodySmall
                font.bold: true
              }
              Text {
                textFormat: Text.PlainText
                width: parent.width * 0.26
                anchors.verticalCenter: parent.verticalCenter
                text: root.diffSummary(histRow.modelData)
                color: histRow.changed ? DoctorPalette.teal : DoctorPalette.muted
                font.family: root.fontMono
                font.pixelSize: Style.font.caption
                elide: Text.ElideRight
              }
              Text {
                textFormat: Text.PlainText
                width: parent.width * 0.14
                anchors.verticalCenter: parent.verticalCenter
                text: (histRow.modelData.scanMs / 1000).toFixed(1) + " s"
                color: DoctorPalette.secondary
                font.family: root.fontMono
                font.pixelSize: Style.font.bodySmall
              }
            }

            MouseArea {
              id: histHover
              anchors.fill: parent
              hoverEnabled: true
              cursorShape: histRow.changed ? Qt.PointingHandCursor : Qt.ArrowCursor
              onClicked: if (histRow.changed) root.expandedIndex = histRow.expanded ? -1 : histRow.index
            }
          }

          Rectangle {
            visible: histRow.expanded && histRow.changed
            width: histRow.width
            height: visible ? diffDetailText.implicitHeight + 14 : 0
            radius: DoctorPalette.radius
            color: DoctorPalette.alpha(DoctorPalette.text, 0.05)
            border.width: 1
            border.color: DoctorPalette.border

            Text {
              id: diffDetailText
              textFormat: Text.PlainText
              x: 14
              y: 7
              width: parent.width - 28
              wrapMode: Text.WordWrap
              color: DoctorPalette.secondary
              font.family: root.fontMono
              font.pixelSize: Style.font.caption
              text: {
                var e = histRow.modelData
                var lines = []
                if ((e.addedHosts || []).length > 0) lines.push("+ hosts: " + e.addedHosts.join(", "))
                if ((e.removedHosts || []).length > 0) lines.push("- hosts: " + e.removedHosts.join(", "))
                if ((e.addedPorts || []).length > 0) lines.push("+ ports: " + e.addedPorts.join(", "))
                if ((e.removedPorts || []).length > 0) lines.push("- ports: " + e.removedPorts.join(", "))
                return lines.join("\n")
              }
            }
          }
        }

        Text {
          textFormat: Text.PlainText
          visible: root.history.length === 0
          anchors.horizontalCenter: parent.horizontalCenter
          y: 24
          text: "No scans recorded yet this session."
          color: DoctorPalette.muted
          font.family: DoctorPalette.sans
          font.pixelSize: Style.font.bodySmall
        }
      }

      SlimScrollBar {
        id: histScrollBar
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        anchors.right: parent.right
        activeScroll: histList.contentHeight > histList.height + 1
        viewportHeight: histList.height
        ink: DoctorPalette.text
      }
    }
  }
}
