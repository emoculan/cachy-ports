.pragma library

// Reference palette mirroring DoctorPalette.qml (unified Ports widget charcoal
// design language: #101315 ground, #cacccc crisp silver ink, #a55555 urgent,
// 0 px sharp Omarchy corners, JetBrainsMono Nerd Font).
var background = "#101315"
var sidebar = "#0c0e10"
var surface = "#15191c"
var raised = "#1c2125"
var hover = "#1f2326"
var border = "#2d3032"
var borderStrong = "#545759"
var text = "#cacccc"
var secondary = "#8b8d8d"
var muted = "#707880"
var accent = "#cacccc"
var accentSoft = "#2a2d2f"
var teal = "#6da89b"
var blue = "#789cc0"
var green = "#6aa37e"
var red = "#a55555"

var sans = "JetBrainsMono Nerd Font"
var radius = 0
var gap = 12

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

function classColor(klass) {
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
