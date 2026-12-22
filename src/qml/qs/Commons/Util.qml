pragma Singleton
import QtQuick

QtObject {
  function clampAlpha(opacity) {
    var n = Number(opacity)
    if (!isFinite(n)) return 1
    return Math.max(0, Math.min(1, n))
  }

  function alpha(c, opacity) {
    var a = clampAlpha(opacity)
    if (!c) return Qt.rgba(0, 0, 0, a)
    if (typeof c === "string") c = Qt.color(c)
    return Qt.rgba(c.r, c.g, c.b, a)
  }

  function luminance(color) {
    if (!color) return 0
    function channel(value) {
      var c = Number(value)
      if (!isFinite(c)) return 0
      return c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4)
    }
    return 0.2126 * channel(color.r) + 0.7152 * channel(color.g) + 0.0722 * channel(color.b)
  }

  // Whether an item's rectangle contains a point given in another item's
  // coordinate system. Used by the keyboard panel's click-through logic.
  function itemContainsPoint(item, relativeTo, x, y) {
    if (!item || !relativeTo) return false
    var p = item.mapFromItem(relativeTo, x, y)
    return p.x >= 0 && p.y >= 0 && p.x <= item.width && p.y <= item.height
  }
}
