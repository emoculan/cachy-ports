import QtQuick
import QtQuick.Controls
import qs.Commons
import qs.Ui

// Settings page: live scanIntervalSec, profile, theme mode, desktop alerts,
// optional firewall check, multi-provider Network Sources + Test, and rules.json.
Item {
  id: root
  property string fontMono: "monospace"
  property string profile: "standard"
  property var network: ({})
  property var controller: ({})
  property var sources: []
  property bool testingSources: false
  signal profileSelected(string profile)
  signal testSourcesRequested

  readonly property int currentInterval: (typeof hostConfig !== "undefined" && hostConfig) ? hostConfig.scanIntervalSec : 300
  readonly property string currentTheme: (typeof hostConfig !== "undefined" && hostConfig) ? hostConfig.themeMode : "omarchy"
  readonly property bool currentNotif: (typeof hostConfig !== "undefined" && hostConfig) ? hostConfig.notificationsEnabled : false
  readonly property bool currentFirewall: (typeof hostConfig !== "undefined" && hostConfig) ? hostConfig.firewallCheck : false

  function formatInterval(sec) {
    if (sec < 60) return sec + "s"
    if (sec % 60 === 0) return (sec / 60) + " min"
    return Math.floor(sec / 60) + "m " + (sec % 60) + "s"
  }

  Flickable {
    id: settingsFlick
    anchors.top: parent.top
    anchors.bottom: parent.bottom
    anchors.left: parent.left
    anchors.right: parent.right
    anchors.rightMargin: settingsScrollBar.gutter
    contentWidth: width
    contentHeight: settingsCol.implicitHeight + 44
    clip: true
    boundsBehavior: Flickable.StopAtBounds
    interactive: settingsScrollBar.activeScroll
    ScrollBar.vertical: settingsScrollBar

    Column {
      id: settingsCol
      x: 22
      y: 20
      width: parent.width - 44
      spacing: 16

      Text {
        textFormat: Text.PlainText
        text: "Settings"
        color: DoctorPalette.text
        font.family: DoctorPalette.sans
        font.pixelSize: Style.font.heading
        font.bold: true
      }

      // ---- Scan profile
      Text {
        textFormat: Text.PlainText
        text: "Scan profile"
        color: DoctorPalette.text
        font.family: DoctorPalette.sans
        font.pixelSize: Style.font.body
        font.bold: true
      }

      Flow {
        width: parent.width
        spacing: 8
        Repeater {
          model: [
            { id: "standard", label: "Standard Scan", detail: "Common ports, fast" },
            { id: "quick", label: "Quick Scan", detail: "Discovery ports only, fastest" }
          ]
          Rectangle {
            id: profCard
            required property var modelData
            readonly property bool selected: root.profile === modelData.id
            width: 268
            height: 54
            radius: DoctorPalette.radius
            color: selected ? DoctorPalette.accentSoft : (profHover.containsMouse ? DoctorPalette.hover : DoctorPalette.surface)
            border.width: 1
            border.color: selected ? DoctorPalette.accent : DoctorPalette.border
            Behavior on color { ColorAnimation { duration: Style.duration(80) } }

            Column {
              x: 12
              width: parent.width - 24
              anchors.verticalCenter: parent.verticalCenter
              spacing: 2
              Text {
                textFormat: Text.PlainText
                width: parent.width
                elide: Text.ElideRight
                text: profCard.modelData.label
                color: profCard.selected ? DoctorPalette.text : DoctorPalette.text
                font.family: DoctorPalette.sans
                font.pixelSize: Style.font.bodySmall
                font.bold: true
              }
              Text {
                textFormat: Text.PlainText
                width: parent.width
                elide: Text.ElideRight
                text: profCard.modelData.detail
                color: DoctorPalette.secondary
                font.family: DoctorPalette.sans
                font.pixelSize: Style.font.caption
              }
            }

            MouseArea {
              id: profHover
              anchors.fill: parent
              hoverEnabled: true
              cursorShape: Qt.PointingHandCursor
              onClicked: root.profileSelected(profCard.modelData.id)
            }
          }
        }
      }

      Rectangle { width: parent.width; height: 1; color: DoctorPalette.border }

      // ---- Live Rescan Interval
      Row {
        spacing: 10
        Text {
          textFormat: Text.PlainText
          text: "Automatic rescan interval"
          color: DoctorPalette.text
          font.family: DoctorPalette.sans
          font.pixelSize: Style.font.body
          font.bold: true
          anchors.verticalCenter: parent.verticalCenter
        }
        Text {
          textFormat: Text.PlainText
          text: "currently " + root.formatInterval(root.currentInterval) + " (" + root.currentInterval + "s)"
          color: DoctorPalette.secondary
          font.family: root.fontMono
          font.pixelSize: Style.font.caption
          anchors.verticalCenter: parent.verticalCenter
        }
      }

      Flow {
        width: parent.width
        spacing: 6

        Repeater {
          model: [
            { sec: 30, label: "30s" },
            { sec: 60, label: "1 min" },
            { sec: 120, label: "2 min" },
            { sec: 300, label: "5 min" },
            { sec: 600, label: "10 min" },
            { sec: 1800, label: "30 min" },
            { sec: 3600, label: "1 hour" }
          ]

          Rectangle {
            id: intChip
            required property var modelData
            readonly property bool selected: root.currentInterval === modelData.sec
            implicitWidth: intLbl.implicitWidth + 18
            height: 28
            radius: DoctorPalette.radius
            color: selected ? DoctorPalette.accentSoft : (intHover.containsMouse ? DoctorPalette.hover : DoctorPalette.surface)
            border.width: 1
            border.color: selected ? DoctorPalette.accent : DoctorPalette.border
            Behavior on color { ColorAnimation { duration: Style.duration(80) } }

            Text {
              id: intLbl
              textFormat: Text.PlainText
              anchors.centerIn: parent
              text: intChip.modelData.label
              color: intChip.selected ? DoctorPalette.text : DoctorPalette.secondary
              font.family: DoctorPalette.sans
              font.pixelSize: Style.font.caption
              font.bold: intChip.selected
            }
            MouseArea {
              id: intHover
              anchors.fill: parent
              hoverEnabled: true
              cursorShape: Qt.PointingHandCursor
              onClicked: if (typeof hostConfig !== "undefined" && hostConfig) hostConfig.setScanInterval(intChip.modelData.sec)
            }
          }
        }
      }

      Text {
        textFormat: Text.PlainText
        width: parent.width
        text: "Saved live to " + ((typeof hostConfig !== "undefined" && hostConfig) ? hostConfig.path : "~/.config/cachy-ports/config.json")
          + ". Also configurable via `cachy-ports set scanIntervalSec <30..3600>`."
        color: DoctorPalette.muted
        font.family: root.fontMono
        font.pixelSize: Style.font.caption
        wrapMode: Text.WordWrap
      }

      Rectangle { width: parent.width; height: 1; color: DoctorPalette.border }

      // ---- Appearance & Alerts
      Text {
        textFormat: Text.PlainText
        text: "Appearance, alerts & exposure checks"
        color: DoctorPalette.text
        font.family: DoctorPalette.sans
        font.pixelSize: Style.font.body
        font.bold: true
      }

      Flow {
        width: parent.width
        spacing: 8

        SettingsToggle {
          label: "Theme: " + (root.currentTheme === "plasma" ? "Follow Plasma" : "Omarchy Dark")
          detail: "Switch between pinned dark charcoal and your KDE Plasma scheme"
          active: root.currentTheme === "plasma"
          onToggled: if (typeof hostConfig !== "undefined" && hostConfig)
            hostConfig.setThemeMode(root.currentTheme === "plasma" ? "omarchy" : "plasma")
        }

        SettingsToggle {
          label: "Desktop notifications: " + (root.currentNotif ? "On" : "Off")
          detail: "Notify via org.freedesktop.Notifications when new LAN hosts or ports appear"
          active: root.currentNotif
          onToggled: if (typeof hostConfig !== "undefined" && hostConfig)
            hostConfig.setNotificationsEnabled(!root.currentNotif)
        }

        SettingsToggle {
          label: "Firewall check (read-only): " + (root.currentFirewall ? "On" : "Off")
          detail: "Inspect readable ufw / firewalld rules for LAN-exposed local ports"
          active: root.currentFirewall
          onToggled: if (typeof hostConfig !== "undefined" && hostConfig)
            hostConfig.setFirewallCheck(!root.currentFirewall)
        }
      }

      Rectangle { width: parent.width; height: 1; color: DoctorPalette.border }

      // ---- Network Sources (UniFi, Tailscale, Pi-hole, AdGuard, Router)
      Row {
        spacing: 12
        Text {
          textFormat: Text.PlainText
          text: "Network sources"
          color: DoctorPalette.text
          font.family: DoctorPalette.sans
          font.pixelSize: Style.font.body
          font.bold: true
          anchors.verticalCenter: parent.verticalCenter
        }
        Rectangle {
          implicitWidth: testBtnLbl.implicitWidth + 18
          height: 26
          radius: DoctorPalette.radius
          color: testBtnHover.containsMouse ? DoctorPalette.hover : DoctorPalette.surface
          border.width: 1
          border.color: DoctorPalette.borderStrong
          opacity: root.testingSources ? 0.6 : 1.0
          anchors.verticalCenter: parent.verticalCenter
          Behavior on color { ColorAnimation { duration: Style.duration(80) } }

          Text {
            id: testBtnLbl
            textFormat: Text.PlainText
            anchors.centerIn: parent
            text: root.testingSources ? "Testing…" : "Test Connections"
            color: DoctorPalette.text
            font.family: DoctorPalette.sans
            font.pixelSize: Style.font.caption
          }
          MouseArea {
            id: testBtnHover
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: root.testingSources ? Qt.ArrowCursor : Qt.PointingHandCursor
            onClicked: if (!root.testingSources) root.testSourcesRequested()
          }
        }
      }

      Flow {
        width: parent.width
        spacing: 8

        Repeater {
          model: root.sources

          Rectangle {
            id: srcCard
            required property var modelData
            readonly property bool ok: modelData.configured && !modelData.error
            readonly property bool hasErr: !!modelData.error
            width: 248
            height: 62
            radius: DoctorPalette.radius
            color: DoctorPalette.surface
            border.width: 1
            border.color: hasErr ? DoctorPalette.alpha(DoctorPalette.red, 0.5) : (ok ? DoctorPalette.alpha(DoctorPalette.green, 0.45) : DoctorPalette.border)

            Column {
              x: 12
              anchors.verticalCenter: parent.verticalCenter
              width: parent.width - 24
              spacing: 3
              Row {
                spacing: 6
                StatusDot {
                  online: srcCard.ok
                  anchors.verticalCenter: parent.verticalCenter
                }
                Text {
                  textFormat: Text.PlainText
                  text: String(srcCard.modelData.name || srcCard.modelData.id)
                  color: DoctorPalette.text
                  font.family: DoctorPalette.sans
                  font.pixelSize: Style.font.bodySmall
                  font.bold: true
                }
              }
              Text {
                textFormat: Text.PlainText
                width: parent.width
                elide: Text.ElideRight
                text: srcCard.hasErr
                  ? String(srcCard.modelData.error)
                  : (srcCard.modelData.configured
                    ? (Number(srcCard.modelData.clients || 0) + " clients · " + String(srcCard.modelData.endpoint || "local"))
                    : "Not configured")
                color: srcCard.hasErr ? DoctorPalette.red : DoctorPalette.secondary
                font.family: DoctorPalette.sans
                font.pixelSize: Style.font.caption
              }
            }
          }
        }
      }

      Text {
        textFormat: Text.PlainText
        width: parent.width
        text: "Tailscale is detected automatically via /run/tailscale/tailscaled.sock. UniFi reads ~/.config/port-doctor/unifi.env (mode 0600); Pi-hole, AdGuard Home, OpenWrt, OPNsense, and MikroTik read ~/.config/port-doctor/sources.json (mode 0600)."
        color: DoctorPalette.secondary
        font.family: DoctorPalette.sans
        font.pixelSize: Style.font.caption
        wrapMode: Text.WordWrap
      }

      Rectangle { width: parent.width; height: 1; color: DoctorPalette.border }

      // ---- User Rules & Privacy
      Text {
        textFormat: Text.PlainText
        text: "User rules & privacy"
        color: DoctorPalette.text
        font.family: DoctorPalette.sans
        font.pixelSize: Style.font.body
        font.bold: true
      }
      Text {
        textFormat: Text.PlainText
        width: parent.width
        text: "Custom service definitions, Watch rules/suppressions, and optional device aliases live in "
          + ((typeof appHost !== "undefined" && appHost) ? appHost.rulesPath() : "~/.config/cachy-ports/rules.json")
          + " (never created unless you save a rule). Scan history stays in memory only; scans probe private LAN addresses only and never upload telemetry."
        color: DoctorPalette.secondary
        font.family: DoctorPalette.sans
        font.pixelSize: Style.font.caption
        wrapMode: Text.WordWrap
      }

      Text {
        textFormat: Text.PlainText
        text: "Port Doctor 0.5.0 · CachyOS KDE Suite (cachy-ports)"
        color: DoctorPalette.muted
        font.family: DoctorPalette.sans
        font.pixelSize: Style.font.caption
      }
    }
  }

  SlimScrollBar {
    id: settingsScrollBar
    anchors.top: parent.top
    anchors.bottom: parent.bottom
    anchors.right: parent.right
    anchors.rightMargin: 4
    activeScroll: settingsFlick.contentHeight > settingsFlick.height + 1
    viewportHeight: settingsFlick.height
    ink: DoctorPalette.text
  }

  component SettingsToggle: Rectangle {
    id: st
    property string label: ""
    property string detail: ""
    property bool active: false
    signal toggled()

    width: Math.min(340, Math.max(280, Math.floor((settingsCol.width - 16) / 3)))
    height: Math.max(60, stCol.implicitHeight + 18)
    radius: DoctorPalette.radius
    color: active ? DoctorPalette.accentSoft : (stHover.containsMouse ? DoctorPalette.hover : DoctorPalette.surface)
    border.width: 1
    border.color: active ? DoctorPalette.accent : DoctorPalette.border
    Behavior on color { ColorAnimation { duration: Style.duration(80) } }

    Column {
      id: stCol
      x: 12
      anchors.verticalCenter: parent.verticalCenter
      width: parent.width - 24
      spacing: 3
      Text {
        textFormat: Text.PlainText
        width: parent.width
        elide: Text.ElideRight
        text: st.label
        color: DoctorPalette.text
        font.family: DoctorPalette.sans
        font.pixelSize: Style.font.bodySmall
        font.bold: true
      }
      Text {
        textFormat: Text.PlainText
        width: parent.width
        wrapMode: Text.WordWrap
        text: st.detail
        color: DoctorPalette.secondary
        font.family: DoctorPalette.sans
        font.pixelSize: Style.font.caption
      }
    }

    MouseArea {
      id: stHover
      anchors.fill: parent
      hoverEnabled: true
      cursorShape: Qt.PointingHandCursor
      onClicked: st.toggled()
    }
  }
}
