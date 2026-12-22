import QtQuick
import qs.Commons

// Left navigation rail: brand, sections (with verified MDI glyphs), scan controls.
// Styled in the unified Ports widget Omarchy language (sharp 0 px frames in
// Omarchy mode, crisp hairline borders, JetBrainsMono typography, Follow Plasma ready).
Rectangle {
  id: root
  color: DoctorPalette.sidebar

  property string fontMono: Style.font.family
  property string page: "topology"
  property string profile: "standard"
  property string lastScanAt: ""
  property int ageTick: 0
  property bool scanning: false
  property bool compact: false
  property bool rail: false
  property string selfName: ""
  property int watchCount: 0

  signal navigate(string page)
  signal profileSelected(string profile)
  signal scanRequested

  readonly property var navModel: [
    { page: "topology", label: "Network Map", glyph: "\u{F0317}", badge: 0 },
    { page: "devices", label: "Devices", glyph: "\u{F0379}", badge: 0 },
    { page: "ports", label: "Open Ports", glyph: "\u{F0200}", badge: 0 },
    { page: "services", label: "Services", glyph: "\u{F003B}", badge: 0 },
    { page: "machine", label: root.selfName !== "" ? root.selfName : "This Machine", glyph: "\u{F0322}", badge: 0 },
    { page: "watch", label: "Vulnerabilities", glyph: "\u{F0499}", badge: root.watchCount },
    { page: "history", label: "History", glyph: "\u{F02DA}", badge: 0 },
    { page: "settings", label: "Settings", glyph: "\u{F0493}", badge: 0 }
  ]

  // Brand (matches Ports widget PanelHero radar + uppercase meta)
  Text {
    x: root.rail ? 0 : 18
    width: root.rail ? parent.width : -1
    horizontalAlignment: root.rail ? Text.AlignHCenter : Text.AlignLeft
    y: 20
    textFormat: Text.PlainText
    text: "\u{F0437}"
    color: root.watchCount > 0 || root.scanning ? DoctorPalette.red : DoctorPalette.accent
    font.family: root.fontMono
    font.pixelSize: root.rail ? 22 : Style.font.display
    Behavior on color { ColorAnimation { duration: Style.duration(240) } }
  }

  Column {
    visible: !root.rail
    x: 52
    y: 19
    width: parent.width - 62
    spacing: 2
    Text {
      textFormat: Text.PlainText
      width: parent.width
      elide: Text.ElideRight
      text: "Port Doctor"
      color: DoctorPalette.text
      font.family: DoctorPalette.sans
      font.pixelSize: Style.font.title
      font.bold: true
    }
    Text {
      textFormat: Text.PlainText
      width: parent.width
      elide: Text.ElideRight
      text: "CachyOS Network Suite"
      color: DoctorPalette.secondary
      font.family: DoctorPalette.sans
      font.pixelSize: Style.font.caption
    }
  }

  Rectangle { x: 12; y: 68; width: parent.width - 24; height: 1; color: DoctorPalette.border }

  // Sections
  Column {
    x: 12
    y: 80
    width: parent.width - 24
    spacing: 3

    Repeater {
      model: root.navModel

      Item {
        id: navRow
        required property var modelData
        readonly property bool selected: root.page === modelData.page
        width: parent.width
        height: 36

        Rectangle {
          anchors.fill: parent
          radius: DoctorPalette.radius
          color: navRow.selected ? DoctorPalette.accentSoft
            : (navHover.containsMouse ? DoctorPalette.hover : "transparent")
          border.width: navRow.selected ? 1 : (navHover.containsMouse ? 1 : 0)
          border.color: navRow.selected ? DoctorPalette.borderStrong : DoctorPalette.border
          Behavior on color { ColorAnimation { duration: Style.duration(80) } }

          Rectangle {
            visible: navRow.selected
            width: 2
            radius: DoctorPalette.radius > 0 ? 1 : 0
            color: DoctorPalette.accent
            anchors.left: parent.left
            anchors.top: parent.top
            anchors.bottom: parent.bottom
            anchors.topMargin: DoctorPalette.radius > 0 ? 5 : 0
            anchors.bottomMargin: DoctorPalette.radius > 0 ? 5 : 0
          }
        }

        Row {
          anchors.verticalCenter: parent.verticalCenter
          anchors.left: parent.left
          anchors.leftMargin: root.rail ? Math.round((parent.width - 20) / 2) : 10
          anchors.right: navBadge.visible ? navBadge.left : parent.right
          anchors.rightMargin: 8
          spacing: 10

          Text {
            textFormat: Text.PlainText
            text: navRow.modelData.glyph
            color: navRow.selected ? DoctorPalette.accent : DoctorPalette.secondary
            font.family: root.fontMono
            font.pixelSize: Style.font.icon
            width: 20
            horizontalAlignment: Text.AlignHCenter
            anchors.verticalCenter: parent.verticalCenter
          }

          Text {
            visible: !root.rail
            textFormat: Text.PlainText
            width: Math.max(0, parent.width - 30)
            elide: Text.ElideRight
            text: navRow.modelData.label
            color: navRow.selected ? DoctorPalette.text : DoctorPalette.secondary
            font.family: DoctorPalette.sans
            font.pixelSize: Style.font.bodySmall
            font.bold: navRow.selected
            anchors.verticalCenter: parent.verticalCenter
          }
        }

        Rectangle {
          id: navBadge
          visible: !root.rail && navRow.modelData.badge > 0
          anchors.right: parent.right
          anchors.rightMargin: 8
          anchors.verticalCenter: parent.verticalCenter
          implicitWidth: Math.max(18, badgeNum.implicitWidth + 8)
          height: 16
          radius: DoctorPalette.radius
          color: DoctorPalette.alpha(DoctorPalette.red, 0.16)
          border.width: 1
          border.color: DoctorPalette.red

          Text {
            id: badgeNum
            textFormat: Text.PlainText
            anchors.centerIn: parent
            text: String(navRow.modelData.badge)
            color: DoctorPalette.red
            font.family: DoctorPalette.sans
            font.pixelSize: 9
            font.bold: true
          }
        }

        MouseArea {
          id: navHover
          anchors.fill: parent
          hoverEnabled: true
          cursorShape: Qt.PointingHandCursor
          onClicked: root.navigate(navRow.modelData.page)
        }
      }
    }
  }

  // Scan controls pinned to the bottom.
  Column {
    x: 12
    width: parent.width - 24
    spacing: 10
    anchors.bottom: parent.bottom
    anchors.bottomMargin: 16

    Rectangle { width: parent.width; height: 1; color: DoctorPalette.border }

    Text {
      visible: !root.rail
      textFormat: Text.PlainText
      text: "SCAN PROFILE"
      color: DoctorPalette.secondary
      font.family: DoctorPalette.sans
      font.pixelSize: Style.font.caption
      font.bold: true
      font.letterSpacing: 1.2
    }

    Rectangle {
      visible: !root.rail
      width: parent.width
      height: 46
      radius: DoctorPalette.radius
      color: profileHover.containsMouse ? DoctorPalette.hover : DoctorPalette.surface
      border.width: 1
      border.color: profileHover.containsMouse ? DoctorPalette.borderStrong : DoctorPalette.border
      Behavior on color { ColorAnimation { duration: Style.duration(80) } }

      Column {
        anchors.left: parent.left
        anchors.leftMargin: 10
        anchors.right: swapGlyph.left
        anchors.rightMargin: 6
        anchors.verticalCenter: parent.verticalCenter
        spacing: 2

        Text {
          textFormat: Text.PlainText
          width: parent.width
          elide: Text.ElideRight
          text: root.profile === "quick" ? "Quick Scan" : "Standard Scan"
          color: DoctorPalette.text
          font.family: DoctorPalette.sans
          font.pixelSize: Style.font.bodySmall
          font.bold: true
        }
        Text {
          textFormat: Text.PlainText
          width: parent.width
          elide: Text.ElideRight
          text: root.profile === "quick"
            ? "Discovery ports only, fastest"
            : "Common ports, fast"
          color: DoctorPalette.secondary
          font.family: DoctorPalette.sans
          font.pixelSize: 9
        }
      }

      Text {
        id: swapGlyph
        textFormat: Text.PlainText
        anchors.right: parent.right
        anchors.rightMargin: 10
        anchors.verticalCenter: parent.verticalCenter
        text: "⇅"
        color: DoctorPalette.secondary
        font.family: root.fontMono
        font.pixelSize: 11
      }

      MouseArea {
        id: profileHover
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        onClicked: root.profileSelected(root.profile === "quick" ? "standard" : "quick")
      }
    }

    Row {
      visible: !root.rail
      width: parent.width
      spacing: 6
      Text {
        id: lastScanLabel
        textFormat: Text.PlainText
        text: "LAST SCAN"
        color: DoctorPalette.secondary
        font.family: DoctorPalette.sans
        font.pixelSize: Style.font.caption
        font.bold: true
        font.letterSpacing: 1.1
        anchors.verticalCenter: parent.verticalCenter
      }
      StatusDot {
        id: lastScanDot
        online: true
        visible: root.lastScanAt !== ""
        anchors.verticalCenter: parent.verticalCenter
      }
      Text {
        textFormat: Text.PlainText
        width: Math.max(0, parent.width - lastScanLabel.implicitWidth
          - (lastScanDot.visible ? (lastScanDot.width + 6) : 0) - 6)
        elide: Text.ElideRight
        text: {
          void root.ageTick
          return root.scanning ? "scanning…" : DoctorPalette.ageText(root.lastScanAt)
        }
        color: DoctorPalette.secondary
        font.family: DoctorPalette.sans
        font.pixelSize: Style.font.caption
        anchors.verticalCenter: parent.verticalCenter
      }
    }

    Rectangle {
      width: parent.width
      height: 34
      radius: DoctorPalette.radius
      color: scanHover.containsMouse
        ? DoctorPalette.alpha(DoctorPalette.accent, 0.22)
        : DoctorPalette.alpha(DoctorPalette.accent, 0.14)
      border.width: 1
      border.color: DoctorPalette.accent
      opacity: root.scanning ? 0.6 : 1.0
      Behavior on color { ColorAnimation { duration: Style.duration(80) } }

      Row {
        anchors.centerIn: parent
        spacing: 8
        Text {
          textFormat: Text.PlainText
          text: "\u{F0437}"
          color: DoctorPalette.text
          font.family: root.fontMono
          font.pixelSize: 13
          anchors.verticalCenter: parent.verticalCenter
        }
        Text {
          visible: !root.rail
          textFormat: Text.PlainText
          text: root.scanning ? "Scanning…" : "Scan Network"
          color: DoctorPalette.text
          font.family: DoctorPalette.sans
          font.pixelSize: Style.font.bodySmall
          font.bold: true
          anchors.verticalCenter: parent.verticalCenter
        }
      }

      MouseArea {
        id: scanHover
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: root.scanning ? Qt.ArrowCursor : Qt.PointingHandCursor
        onClicked: if (!root.scanning) root.scanRequested()
      }
    }
  }
}
