import QtQuick
import QtQuick.Controls
import qs.Commons
import qs.Commons as Commons

// Slim, themed vertical ScrollBar matching the Ports widget language.
// Pair with a sibling Flickable/ListView whose `anchors.rightMargin` reserves
// `gutter` while `activeScroll` is true so Breeze never overlaps row content
// (and Qt LayoutMirroring mirrors both sides cleanly under RTL).
ScrollBar {
  id: root

  property bool activeScroll: false
  property real viewportHeight: 1
  property color ink: Commons.Color.foreground
  readonly property real gutter: activeScroll ? Math.max(Style.space(10), implicitWidth + Style.space(6)) : 0

  policy: activeScroll ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff
  minimumSize: Math.min(1.0, Style.space(24) / Math.max(1, viewportHeight))
  implicitWidth: Style.space(6)
  padding: 0
  topPadding: 0
  bottomPadding: 0
  leftPadding: 0
  rightPadding: 0
  background: Item {}

  contentItem: Rectangle {
    implicitWidth: Style.space(4)
    implicitHeight: Style.space(24)
    radius: Style.themeMode === "plasma" ? width / 2 : 0
    visible: root.activeScroll && root.size < 1.0
    color: root.pressed
      ? Util.alpha(root.ink, 0.55)
      : (root.hovered
        ? Util.alpha(root.ink, 0.38)
        : Util.alpha(root.ink, 0.24))
  }
}
