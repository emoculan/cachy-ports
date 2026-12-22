pragma Singleton
import QtQuick
import qs.Commons as Commons

// Pinned Omarchy Shell style tokens for the CachyOS port.
//
// The upstream shell reads these from theme/shell.toml and Hyprland
// (decoration:rounding, general:gaps_out). CachyOS/KDE has no Omarchy theme
// loader, so the defaults shipped by Omarchy are pinned here. Keeping this
// file as the only place the numbers live means a theme file can be added
// later without touching any component.
QtObject {
  id: root

  // Default Omarchy theme uses square corners; "plasma" mode uses rounded Plasma corners.
  property string themeMode: "omarchy"
  readonly property int cornerRadius: themeMode === "plasma" ? 6 : 0
  readonly property int gapsOut: 5

  // Omarchy's default font family. The package depends on the Nerd Font.
  readonly property string fontFamily: "JetBrainsMono Nerd Font"

  // ---------------------------------------------------------- spacing
  readonly property real spacingScale: 1.0
  readonly property real effectiveSpacingScale: spacingScale

  function spaceReal(px) {
    var n = Number(px)
    if (!isFinite(n) || n <= 0) return 0
    return n * effectiveSpacingScale
  }

  function space(px) {
    var n = spaceReal(px)
    if (n <= 0) return 0
    return Math.max(1, Math.round(n))
  }

  readonly property QtObject spacing: QtObject {
    readonly property real scale: root.effectiveSpacingScale

    readonly property int hairline: 1
    readonly property int xxs: 2
    readonly property int xs: 3
    readonly property int sm: 4
    readonly property int md: 6
    readonly property int lg: 8
    readonly property int xl: 10
    readonly property int xxl: 12
    readonly property int xxxl: 14
    readonly property int huge: 18

    readonly property int controlGap: 8
    readonly property int controlPaddingX: 10
    readonly property int controlPaddingY: 6
    readonly property int inputPaddingY: 7
    readonly property int controlHeight: 28
    readonly property int popupRowHeight: 28
    readonly property int dropdownWidth: 240
    readonly property int searchableDropdownWidth: 260
    readonly property int numberFieldWidth: 120
    readonly property int searchablePopupMinHeight: 220
    readonly property int rowGap: 8
    readonly property int rowPaddingX: 12
    readonly property int labelGap: 4
    readonly property int panelGap: 14
    readonly property int panelPadding: 18
    readonly property int popupPadding: 14
  }

  readonly property int heroIconSlot: Math.round(font.display * 7 / 6)
  function heroTitleInset(iconWidth) {
    return space(14) + Math.max(0, heroIconSlot - iconWidth)
  }

  // ---------------------------------------------------------- typography
  readonly property QtObject font: QtObject {
    readonly property string family: root.fontFamily
    readonly property string resolvedFamily: root.fontFamily
    readonly property string menuFamily: root.fontFamily
    readonly property int baseSize: 12

    readonly property int caption: 10
    readonly property int bodySmall: 11
    readonly property int body: 12
    readonly property int subtitle: 13
    readonly property int title: 14
    readonly property int heading: 16
    readonly property int display: 24
    readonly property int displayLarge: 28

    readonly property int iconSmall: 11
    readonly property int icon: 14
    readonly property int iconLarge: 18
  }

  readonly property QtObject bar: QtObject {
    readonly property int sizeHorizontal: 26
    readonly property int sizeVertical: 28
    readonly property int iconSlot: 27
    readonly property int iconCanvas: 16
    readonly property int iconFont: 13
    readonly property int iconSize: 12
    readonly property int statusSlot: 21
  }

  // ---------------------------------------------------------- motion
  readonly property bool reduceMotion: false
  function duration(ms) {
    return reduceMotion ? 0 : ms
  }
  readonly property var easeOut: [0.23, 1.0, 0.32, 1.0, 1.0, 1.0]

  // ---------------------------------------------------------- control states
  readonly property string normalColorToken: "foreground"
  readonly property string hoverColorToken: "foreground"
  readonly property string selectedColorToken: "foreground"
  readonly property string focusColorToken: "foreground"

  readonly property int normalBorderWidth: 1
  readonly property int hoverBorderWidth: 1
  readonly property int selectedBorderWidth: 0
  readonly property int focusBorderWidth: 1

  readonly property real normalFillAlpha: 0.04
  readonly property real hoverFillAlpha: 0.08
  readonly property real selectedFillAlpha: 0.18
  readonly property real pressedFillAlpha: 0.22
  readonly property real focusFillAlpha: 0.08
  readonly property real selectionFillAlpha: 0.35

  readonly property real normalBorderAlpha: 0.4
  readonly property real hoverBorderAlpha: 0.25
  readonly property real selectedBorderAlpha: 1.0
  readonly property real focusBorderAlpha: 0.25

  function normalStateColor(foreground, accent, urgent) {
    return foreground || Commons.Color.foreground
  }
  function hoverStateColor(foreground, accent, urgent) {
    return foreground || Commons.Color.foreground
  }
  function selectedStateColor(foreground, accent, urgent) {
    return foreground || Commons.Color.foreground
  }
  function pressedStateColor(foreground, accent, urgent) {
    return root.hoverStateColor(foreground, accent, urgent)
  }
  function focusStateColor(foreground, accent, urgent) {
    return root.hoverStateColor(foreground, accent, urgent)
  }
  function selectionStateColor(foreground, accent, urgent) {
    return foreground || Commons.Color.foreground
  }

  function normalFillFor(foreground, accent, urgent) {
    return Util.alpha(root.normalStateColor(foreground, accent, urgent), root.normalFillAlpha)
  }
  function hoverFillFor(foreground, accent, urgent) {
    return Util.alpha(root.hoverStateColor(foreground, accent, urgent), root.hoverFillAlpha)
  }
  function selectedFillFor(foreground, accent, urgent) {
    return Util.alpha(root.selectedStateColor(foreground, accent, urgent), root.selectedFillAlpha)
  }
  function pressedFillFor(foreground, accent, urgent) {
    return Util.alpha(root.pressedStateColor(foreground, accent, urgent), root.pressedFillAlpha)
  }
  function focusFillFor(foreground, accent, urgent) {
    return Util.alpha(root.focusStateColor(foreground, accent, urgent), root.focusFillAlpha)
  }
  function selectionFillFor(foreground, accent, urgent) {
    return Util.alpha(root.selectionStateColor(foreground, accent, urgent), root.selectionFillAlpha)
  }

  function normalBorderFor(foreground, accent, urgent) {
    return Util.alpha(root.normalStateColor(foreground, accent, urgent), root.normalBorderAlpha)
  }
  function hoverBorderFor(foreground, accent, urgent) {
    return Util.alpha(root.hoverStateColor(foreground, accent, urgent), root.hoverBorderAlpha)
  }
  function selectedBorderFor(foreground, accent, urgent) {
    return Util.alpha(root.selectedStateColor(foreground, accent, urgent), root.selectedBorderAlpha)
  }
  function focusBorderFor(foreground, accent, urgent) {
    return Util.alpha(root.focusStateColor(foreground, accent, urgent), root.focusBorderAlpha)
  }

  function controlFill(focused, hot, foreground, accent) {
    if (focused) return root.focusFillFor(foreground, accent, Commons.Color.urgent)
    if (hot) return root.hoverFillFor(foreground, accent, Commons.Color.urgent)
    return root.normalFillFor(foreground, accent, Commons.Color.urgent)
  }

  function controlBorder(focused, hot, foreground, accent) {
    if (focused) return root.focusBorderFor(foreground, accent, Commons.Color.urgent)
    if (hot) return root.hoverBorderFor(foreground, accent, Commons.Color.urgent)
    return root.normalBorderFor(foreground, accent, Commons.Color.urgent)
  }

  function controlBorderWidth(focused, hot) {
    if (focused) return root.focusBorderWidth
    if (hot) return root.hoverBorderWidth
    return root.normalBorderWidth
  }
}
