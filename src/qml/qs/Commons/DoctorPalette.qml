pragma Singleton
import QtQuick
import org.kde.kirigami as Kirigami
import "." as Commons

// Reactive Port Doctor palette unified with the Ports widget design language:
//   * "omarchy": #101315 charcoal ground, #cacccc crisp silver ink & borders,
//     #a55555 urgent/LAN accent, 0 px sharp corners, JetBrainsMono Nerd Font.
//   * "plasma": native KDE Plasma color scheme via Kirigami.Theme (dark & light)
//     with 6 px Plasma rounding.
QtObject {
    id: root

    readonly property bool usePlasma: Commons.Color.usePlasma

    readonly property color _bg: Kirigami.Theme.backgroundColor
    readonly property color _altBg: Kirigami.Theme.alternateBackgroundColor
    readonly property color _fg: Kirigami.Theme.textColor
    readonly property bool _darkPlasma: (_bg.r * 0.299 + _bg.g * 0.587 + _bg.b * 0.114) < 0.5

    readonly property color background: usePlasma ? _bg : Commons.Color.background
    readonly property color sidebar: usePlasma
        ? (_darkPlasma ? Qt.darker(_bg, 1.15) : Qt.darker(_bg, 1.04))
        : "#0c0e10"
    readonly property color surface: usePlasma ? _altBg : "#15191c"
    readonly property color raised: usePlasma
        ? (_darkPlasma ? Qt.lighter(_altBg, 1.18) : Qt.darker(_altBg, 1.05))
        : "#1c2125"
    readonly property color hover: usePlasma
        ? Commons.Util.alpha(_fg, _darkPlasma ? 0.08 : 0.06)
        : Commons.Util.alpha(Commons.Color.foreground, 0.08)
    readonly property color border: usePlasma
        ? Commons.Util.alpha(_fg, 0.16)
        : Commons.Util.alpha(Commons.Color.foreground, 0.16)
    readonly property color borderStrong: usePlasma
        ? Commons.Util.alpha(_fg, 0.34)
        : Commons.Util.alpha(Commons.Color.foreground, 0.36)
    readonly property color text: usePlasma ? _fg : Commons.Color.foreground
    readonly property color secondary: usePlasma
        ? Commons.Util.alpha(_fg, 0.72)
        : Qt.darker(Commons.Color.foreground, 1.45)
    readonly property color muted: usePlasma
        ? Kirigami.Theme.disabledTextColor
        : Commons.Color.muted
    readonly property color accent: usePlasma ? Kirigami.Theme.highlightColor : Commons.Color.accent
    readonly property color accentSoft: usePlasma
        ? Commons.Util.alpha(Kirigami.Theme.highlightColor, _darkPlasma ? 0.22 : 0.16)
        : Commons.Util.alpha(Commons.Color.foreground, 0.14)
    readonly property color accentText: usePlasma ? Kirigami.Theme.highlightedTextColor : Commons.Color.background
    readonly property color teal: usePlasma ? Kirigami.Theme.positiveTextColor : "#6da89b"
    readonly property color blue: usePlasma ? Kirigami.Theme.linkColor : "#789cc0"
    readonly property color green: usePlasma ? Kirigami.Theme.positiveTextColor : "#6aa37e"
    readonly property color red: usePlasma ? Kirigami.Theme.negativeTextColor : Commons.Color.urgent
    readonly property color linkIdle: usePlasma
        ? Commons.Util.alpha(_fg, 0.28)
        : Commons.Util.alpha(Commons.Color.foreground, 0.20)

    readonly property string sans: Commons.Style.font.family
    readonly property int radius: Commons.Style.cornerRadius
    readonly property int gap: 12

    function alpha(hex, a) {
        var c = hex
        if (typeof c === "string") {
            var h = c.replace("#", "")
            var r = parseInt(h.substr(0, 2), 16) / 255
            var g = parseInt(h.substr(2, 2), 16) / 255
            var b = parseInt(h.substr(4, 2), 16) / 255
            return Qt.rgba(r, g, b, a)
        }
        return Qt.rgba(c.r, c.g, c.b, a)
    }

    // Service-class hues harmonized with the muted charcoal & silver Omarchy palette,
    // darkening for WCAG contrast (>= 5.5:1) on light KDE Plasma color schemes.
    function classColor(klass) {
        if (root.usePlasma && !root._darkPlasma) {
            switch (String(klass)) {
            case "remote": return Qt.rgba(0.118, 0.310, 0.639, 1)
            case "web": return Qt.rgba(0.086, 0.408, 0.290, 1)
            case "media": return Qt.rgba(0.322, 0.231, 0.651, 1)
            case "file": return Qt.rgba(0.490, 0.337, 0.031, 1)
            case "print": return Qt.rgba(0.275, 0.314, 0.349, 1)
            case "iot": return Qt.rgba(0.612, 0.169, 0.337, 1)
            case "db": return Qt.rgba(0.580, 0.290, 0.043, 1)
            case "mail": return Qt.rgba(0.059, 0.396, 0.451, 1)
            case "infra": return Qt.rgba(0.204, 0.278, 0.600, 1)
            default: return Qt.rgba(0.294, 0.325, 0.361, 1)
            }
        }
        switch (String(klass)) {
        case "remote": return Qt.rgba(0.51, 0.65, 0.85, 1)
        case "web": return Qt.rgba(0.45, 0.71, 0.60, 1)
        case "media": return Qt.rgba(0.67, 0.62, 0.88, 1)
        case "file": return Qt.rgba(0.82, 0.73, 0.52, 1)
        case "print": return Qt.rgba(0.64, 0.67, 0.70, 1)
        case "iot": return Qt.rgba(0.82, 0.55, 0.63, 1)
        case "db": return Qt.rgba(0.82, 0.63, 0.45, 1)
        case "mail": return Qt.rgba(0.50, 0.73, 0.77, 1)
        case "infra": return Qt.rgba(0.65, 0.70, 0.86, 1)
        default: return Qt.rgba(0.62, 0.65, 0.67, 1)
        }
    }

    function ageText(iso) {
        if (!iso) return "never"
        var then = new Date(iso)
        if (isNaN(then.getTime())) return "never"
        var s = Math.max(0, Math.round((Date.now() - then.getTime()) / 1000))
        if (s < 5) return "just now"
        if (s < 60) return s + "s ago"
        var m = Math.floor(s / 60)
        if (m === 1) return "1 minute ago"
        if (m < 60) return m + " minutes ago"
        var h = Math.floor(m / 60)
        if (h === 1) return "1 hour ago"
        return h + " hours ago"
    }
}
