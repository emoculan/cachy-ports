pragma Singleton
import QtQuick

// Border specs, reduced to the flat/uniform subset the two ported frontends
// use. The upstream shell also supports gradients and per-side widths read
// from theme/shell.toml; CachyOS pins the default (flat, uniform) look.
QtObject {
  id: root

  function flat(color, width) {
    var w = Number(width)
    if (!isFinite(w) || w < 0) w = 0
    return {
      color: color || "transparent",
      widths: [w, w, w, w],
      gradient: { colors: [], angle: 0, enabled: false }
    }
  }

  function none() {
    return flat("transparent", 0)
  }

  function widthAt(spec, index) {
    if (!spec || !spec.widths) return 0
    var w = Number(spec.widths[index])
    return isFinite(w) && w > 0 ? w : 0
  }

  function top(spec) { return widthAt(spec, 0) }
  function right(spec) { return widthAt(spec, 1) }
  function bottom(spec) { return widthAt(spec, 2) }
  function left(spec) { return widthAt(spec, 3) }

  function color(spec) {
    return spec && spec.color ? spec.color : "transparent"
  }

  function uniformWidth(spec) {
    var w = top(spec)
    return right(spec) === w && bottom(spec) === w && left(spec) === w ? w : -1
  }

  function canUseNative(spec) {
    return uniformWidth(spec) >= 0
  }

  function needsOverlay(spec) {
    return false
  }

  function controlWidth(state) {
    if (state === "focus") return Style.focusBorderWidth
    if (state === "hover" || state === "hover-cursor" || state === "hot") return Style.hoverBorderWidth
    if (state === "selected") return Style.selectedBorderWidth
    return Style.normalBorderWidth
  }

  function controlSpec(state, foreground, accent, urgent) {
    var fg = foreground || Color.foreground
    var ac = accent || Color.accent
    var ur = urgent || Color.urgent
    var w = controlWidth(state)
    if (w <= 0) return none()
    if (state === "focus") return flat(Style.focusBorderFor(fg, ac, ur), w)
    if (state === "hover" || state === "hover-cursor" || state === "hot")
      return flat(Style.hoverBorderFor(fg, ac, ur), w)
    if (state === "selected") return flat(Style.selectedBorderFor(fg, ac, ur), w)
    return flat(Style.normalBorderFor(fg, ac, ur), w)
  }

  function surfaceSpec(section, token, fallbackColor, fallbackWidth, alphaKey) {
    var w = Number(fallbackWidth)
    if (!isFinite(w) || w < 0) w = 0
    return flat(fallbackColor || "transparent", w)
  }

  function localOrSurfaceSpec(section, token, localColor, defaultColor, fallbackWidth, alphaKey) {
    var w = Number(fallbackWidth)
    if (!isFinite(w) || w < 0) w = 0
    return flat(localColor || defaultColor || "transparent", w)
  }
}
