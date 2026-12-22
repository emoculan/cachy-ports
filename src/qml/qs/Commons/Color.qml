pragma Singleton
import QtQuick
import org.kde.kirigami as Kirigami

// Theme palette supporting pinned Omarchy defaults ("omarchy") and native
// KDE Plasma colors ("plasma") via Kirigami.Theme.
QtObject {
  id: root

  property string themeMode: "omarchy"
  readonly property bool usePlasma: themeMode === "plasma"

  readonly property color foreground: usePlasma ? Kirigami.Theme.textColor : "#cacccc"
  readonly property color background: usePlasma ? Kirigami.Theme.backgroundColor : "#101315"
  readonly property color accent: usePlasma ? Kirigami.Theme.highlightColor : "#cacccc"
  readonly property color urgent: usePlasma ? Kirigami.Theme.negativeTextColor : "#a55555"
  readonly property color warning: usePlasma ? Kirigami.Theme.neutralTextColor : "#c4a35a"
  readonly property color muted: usePlasma ? Kirigami.Theme.disabledTextColor : "#707880"

  readonly property QtObject bar: QtObject {
    readonly property color background: root.background
    readonly property color text: root.foreground
    readonly property color active: root.urgent
  }
  readonly property QtObject popups: QtObject {
    readonly property color background: root.background
    readonly property color text: root.foreground
    readonly property color border: root.usePlasma
      ? Util.alpha(root.foreground, 0.22)
      : root.accent
  }
  readonly property QtObject tooltip: QtObject {
    readonly property color background: root.background
    readonly property color text: root.foreground
    readonly property color border: root.usePlasma
      ? Util.alpha(root.foreground, 0.28)
      : root.foreground
  }
  readonly property QtObject menu: QtObject {
    readonly property color background: root.background
    readonly property color text: root.foreground
    readonly property color border: root.foreground
    readonly property color selectedBackground: Util.alpha(root.foreground, 0.08)
    readonly property color selectedText: root.accent
    readonly property color selectedBorder: "transparent"
  }
  readonly property QtObject notifications: QtObject {
    readonly property color background: root.background
    readonly property color text: root.foreground
    readonly property color border: root.accent
  }
}
