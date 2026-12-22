import QtQuick
import qs.Commons

// Streamlined single-row header: network identity + multi-interface selector,
// topology mode switch, search with clear button, export, and refresh.
Item {
  id: root

  property string fontMono: "monospace"
  property var network: ({})
  property int hostsOnline: 0
  property int hostsTotal: 0
  property int openPorts: 0
  property int networkCount: 1
  property string scannedAt: ""
  property int ageTick: 0
  property bool scanning: false
  property string page: "topology"
  property string topoMode: "map"
  property string searchText: ""

  signal searchEdited(string text)
  signal topoModeSelected(string mode)
  signal navigate(string page)
  signal rescanRequested
  signal exportRequested(string format)
  signal interfaceSelected(string ifname)

  function focusSearch() { searchInput.forceActiveFocus() }
  function clearSearch() { searchInput.text = "" }
  function setSearchText(val) { searchInput.text = String(val || "") }

  readonly property var interfaces: Array.isArray(root.network.availableInterfaces)
    ? root.network.availableInterfaces : []

  height: 62

  // -- identity + interface switcher --------------------------------------
  Column {
    anchors.left: parent.left
    anchors.leftMargin: 20
    anchors.right: rightControls.left
    anchors.rightMargin: 14
    anchors.verticalCenter: parent.verticalCenter
    spacing: 2

    Row {
      spacing: 8
      Text {
        textFormat: Text.PlainText
        text: String(root.network.cidr || "no network")
        color: DoctorPalette.text
        font.family: root.fontMono
        font.pixelSize: Style.font.title
        font.bold: true
        anchors.verticalCenter: parent.verticalCenter
      }

      // Clickable interface chip when private interfaces exist.
      Rectangle {
        visible: root.interfaces.length > 0
        implicitWidth: ifLabel.implicitWidth + 14
        height: 20
        radius: DoctorPalette.radius
        color: ifHover.containsMouse ? DoctorPalette.hover : DoctorPalette.surface
        border.width: 1
        border.color: root.interfaces.length > 1 ? DoctorPalette.borderStrong : DoctorPalette.border
        anchors.verticalCenter: parent.verticalCenter

        Text {
          id: ifLabel
          textFormat: Text.PlainText
          anchors.centerIn: parent
          text: String(root.network.ifname || "auto") + (root.interfaces.length > 1 ? " ⇅" : "")
          color: DoctorPalette.secondary
          font.family: root.fontMono
          font.pixelSize: Style.font.caption
        }

        MouseArea {
          id: ifHover
          anchors.fill: parent
          enabled: root.interfaces.length > 1
          hoverEnabled: true
          cursorShape: root.interfaces.length > 1 ? Qt.PointingHandCursor : Qt.ArrowCursor
          onClicked: {
            var list = root.interfaces
            var cur = String(root.network.ifname || "")
            var idx = 0
            for (var i = 0; i < list.length; i++) {
              if (String(list[i].ifname) === cur) { idx = (i + 1) % list.length; break }
            }
            root.interfaceSelected(String(list[idx].ifname))
          }
        }
      }
    }

    Text {
      textFormat: Text.PlainText
      width: parent.width
      elide: Text.ElideRight
      text: {
        void root.ageTick
        return root.hostsOnline + " hosts · " + root.openPorts + " open ports"
          + (root.networkCount > 1 ? " · " + root.networkCount + " networks" : "")
          + " · " + (root.scanning ? "scanning…" : DoctorPalette.ageText(root.scannedAt))
      }
      color: DoctorPalette.secondary
      font.family: DoctorPalette.sans
      font.pixelSize: Style.font.caption
    }
  }

  // -- right-side controls ------------------------------------------------
  Row {
    id: rightControls
    anchors.right: parent.right
    anchors.rightMargin: 16
    anchors.verticalCenter: parent.verticalCenter
    spacing: 8

    // Map / List / Table control on topology page.
    Row {
      visible: root.page === "topology"
      anchors.verticalCenter: parent.verticalCenter
      spacing: 4

      Repeater {
        model: [
          { mode: "map", label: "Map", glyph: "\u{F034D}" },
          { mode: "list", label: "List", glyph: "\u{F0279}" },
          { mode: "table", label: "Table", glyph: "\u{F04F1}" }
        ]

        Rectangle {
          id: modeChip
          required property var modelData
          readonly property bool selected: root.topoMode === modelData.mode
          width: modeLabel.implicitWidth + 30
          height: 30
          radius: DoctorPalette.radius
          color: selected ? DoctorPalette.accentSoft
            : (modeHover.containsMouse ? DoctorPalette.hover : "transparent")
          border.width: 1
          border.color: selected ? DoctorPalette.accent : DoctorPalette.border
          Behavior on color { ColorAnimation { duration: Style.duration(80) } }

          Row {
            anchors.centerIn: parent
            spacing: 5
            Text {
              textFormat: Text.PlainText
              text: modelData.glyph
              color: modeChip.selected ? DoctorPalette.accent : DoctorPalette.secondary
              font.family: root.fontMono
              font.pixelSize: 12
            }
            Text {
              id: modeLabel
              textFormat: Text.PlainText
              text: modelData.label
              color: modeChip.selected ? DoctorPalette.text : DoctorPalette.secondary
              font.family: DoctorPalette.sans
              font.pixelSize: Style.font.caption
              font.bold: modeChip.selected
            }
          }

          MouseArea {
            id: modeHover
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: root.topoModeSelected(modelData.mode)
          }
        }
      }
    }

    // Search input matching Ports widget TextField styling.
    Rectangle {
      id: searchBox
      width: Math.min(280, Math.max(180, root.width * 0.25))
      height: 32
      radius: DoctorPalette.radius
      color: Style.controlFill(searchInput.activeFocus, searchBoxHover.containsMouse, DoctorPalette.text, DoctorPalette.accent)
      border.width: 1
      border.color: searchInput.activeFocus ? DoctorPalette.accent : DoctorPalette.borderStrong

      MouseArea {
        id: searchBoxHover
        anchors.fill: parent
        hoverEnabled: true
        acceptedButtons: Qt.LeftButton
        cursorShape: Qt.IBeamCursor
        onClicked: searchInput.forceActiveFocus()
      }

      Text {
        x: 10
        anchors.verticalCenter: parent.verticalCenter
        textFormat: Text.PlainText
        text: "\u{F0349}"
        color: DoctorPalette.muted
        font.family: root.fontMono
        font.pixelSize: 13
      }

      TextInput {
        id: searchInput
        x: 30
        width: parent.width - (searchInput.text !== "" ? 56 : 38)
        anchors.verticalCenter: parent.verticalCenter
        color: DoctorPalette.text
        selectionColor: Style.selectionFillFor(DoctorPalette.text, DoctorPalette.accent)
        selectedTextColor: DoctorPalette.text
        font.family: DoctorPalette.sans
        font.pixelSize: Style.font.bodySmall
        clip: true
        onTextChanged: root.searchEdited(text)
        Text {
          textFormat: Text.PlainText
          anchors.fill: parent
          verticalAlignment: Text.AlignVCenter
          visible: searchInput.text === "" && !searchInput.activeFocus
          text: "Search devices, IPs, ports…"
          color: DoctorPalette.muted
          font.family: DoctorPalette.sans
          font.pixelSize: Style.font.bodySmall
          elide: Text.ElideRight
        }
      }

      Rectangle {
        visible: searchInput.text !== ""
        anchors.right: parent.right
        anchors.rightMargin: 6
        anchors.verticalCenter: parent.verticalCenter
        width: 18
        height: 18
        radius: DoctorPalette.radius
        color: clearHover.containsMouse ? DoctorPalette.hover : "transparent"

        Text {
          textFormat: Text.PlainText
          anchors.centerIn: parent
          text: "\u{F0156}"
          color: DoctorPalette.secondary
          font.family: root.fontMono
          font.pixelSize: 11
        }
        MouseArea {
          id: clearHover
          anchors.fill: parent
          hoverEnabled: true
          cursorShape: Qt.PointingHandCursor
          onClicked: searchInput.text = ""
        }
      }
    }

    // Export JSON / CSV button (left-click JSON, right-click CSV).
    Rectangle {
      visible: root.page !== "settings"
      width: 32
      height: 32
      radius: DoctorPalette.radius
      color: exportHover.containsMouse ? DoctorPalette.hover : "transparent"
      border.width: 1
      border.color: exportHover.containsMouse ? DoctorPalette.borderStrong : DoctorPalette.border
      Behavior on color { ColorAnimation { duration: Style.duration(80) } }

      Text {
        textFormat: Text.PlainText
        anchors.centerIn: parent
        text: "\u{F01DA}"
        color: exportHover.containsMouse ? DoctorPalette.text : DoctorPalette.secondary
        font.family: root.fontMono
        font.pixelSize: Style.font.icon
      }

      MouseArea {
        id: exportHover
        anchors.fill: parent
        acceptedButtons: Qt.LeftButton | Qt.RightButton
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        onClicked: function(ev) {
          root.exportRequested(ev.button === Qt.RightButton ? "csv" : "json")
        }
      }
    }

    // Refresh button
    Rectangle {
      width: 32
      height: 32
      radius: DoctorPalette.radius
      color: refreshHover.containsMouse ? DoctorPalette.hover : "transparent"
      border.width: 1
      border.color: refreshHover.containsMouse ? DoctorPalette.borderStrong : DoctorPalette.border
      Behavior on color { ColorAnimation { duration: Style.duration(80) } }

      Text {
        id: refreshGlyph
        textFormat: Text.PlainText
        anchors.centerIn: parent
        text: "\u{F0450}"
        color: root.scanning ? DoctorPalette.accent : (refreshHover.containsMouse ? DoctorPalette.text : DoctorPalette.secondary)
        font.family: root.fontMono
        font.pixelSize: Style.font.icon
        RotationAnimation on rotation {
          from: 0
          to: 360
          duration: Style.duration(1000)
          loops: Animation.Infinite
          running: root.scanning
          onStopped: refreshGlyph.rotation = 0
        }
      }

      MouseArea {
        id: refreshHover
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: root.scanning ? Qt.ArrowCursor : Qt.PointingHandCursor
        onClicked: if (!root.scanning) root.rescanRequested()
      }
    }
  }
}
