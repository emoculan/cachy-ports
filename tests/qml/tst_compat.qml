import QtQuick
import QtTest
import qs.Commons
import qs.Commons as Commons
import qs.Ui

TestCase {
    name: "CompatTokens"
    width: 600
    height: 400

    function test_pinned_tokens() {
        compare(Style.font.family, "JetBrainsMono Nerd Font")
        compare(Style.cornerRadius, 0)
        compare(Style.gapsOut, 5)
        compare(Style.font.caption, 10)
        compare(Style.font.bodySmall, 11)
        compare(Style.font.body, 12)
        compare(Style.font.subtitle, 13)
        compare(Style.font.title, 14)
        compare(Style.font.heading, 16)
        compare(Style.font.display, 24)
        compare(Style.font.displayLarge, 28)
        compare(Style.spacing.popupPadding, 14)
        compare(Style.spacing.xl, 10)
        compare(Style.space(440), 440)
        compare(Style.space(680), 680)
        compare(Style.space(430), 430)
        compare(Style.space(98), 98)
        compare(Style.bar.iconFont, 13)
        compare(Style.duration(240), 240)
    }

    function test_palette() {
        compare(Commons.Color.foreground, Qt.color("#cacccc"))
        compare(Commons.Color.background, Qt.color("#101315"))
        compare(Commons.Color.accent, Qt.color("#cacccc"))
        compare(Commons.Color.urgent, Qt.color("#a55555"))
        compare(Commons.Color.warning, Qt.color("#c4a35a"))
        compare(Commons.Color.muted, Qt.color("#707880"))
        compare(Commons.Color.popups.background, Qt.color("#101315"))
        compare(Commons.Color.tooltip.background, Qt.color("#101315"))

        // Theme mode switching to "plasma" updates cornerRadius & DoctorPalette reactively and restores cleanly.
        compare(DoctorPalette.background, Qt.color("#101315"))
        compare(DoctorPalette.surface, Qt.color("#15191c"))
        compare(DoctorPalette.accent, Qt.color("#cacccc"))
        compare(DoctorPalette.red, Qt.color("#a55555"))
        compare(DoctorPalette.radius, 0)
        compare(DoctorPalette.sans, "JetBrainsMono Nerd Font")
        Style.themeMode = "plasma"
        Commons.Color.themeMode = "plasma"
        compare(Style.cornerRadius, 6)
        compare(DoctorPalette.radius, 6)
        compare(Commons.Color.usePlasma, true)
        compare(DoctorPalette.usePlasma, true)
        Style.themeMode = "omarchy"
        Commons.Color.themeMode = "omarchy"
        compare(Style.cornerRadius, 0)
        compare(DoctorPalette.radius, 0)
        compare(Commons.Color.usePlasma, false)
        compare(DoctorPalette.usePlasma, false)
        compare(DoctorPalette.background, Qt.color("#101315"))
    }

    function test_border_and_fills() {
        var spec = Border.controlSpec("normal", Commons.Color.foreground, Commons.Color.accent)
        compare(Border.canUseNative(spec), true)
        compare(Border.uniformWidth(spec), 1)
        compare(Border.top(spec), 1)
        compare(Border.left(Border.flat("#ff0000", 2)), 2)
        var fill = Style.hoverFillFor(Commons.Color.foreground, Commons.Color.accent)
        fuzzyCompare(fill.a, 0.08, 0.001)
        var sel = Style.selectionFillFor(Commons.Color.foreground, Commons.Color.accent)
        fuzzyCompare(sel.a, 0.35, 0.001)
    }

    function test_components_load() {
        var hero = createTemporaryObject(heroComponent, null, {
            width: 440, title: "Ports", meta: "1 on the network"
        })
        verify(hero !== null)
        verify(hero.implicitHeight > 0)

        var field = createTemporaryObject(fieldComponent, null, {
            width: 300, placeholderText: "Filter"
        })
        verify(field !== null)
        field.text = "8080"
        compare(field.text, "8080")

        var dialog = createTemporaryObject(dialogComponent, null, {
            width: 360, height: 180, opened: true,
            message: "Terminate very-long-process-name-without-spaces-01234567890123456789 (PID 99999) on :5432?"
        })
        verify(dialog !== null)
        verify(dialog.visible)

        var tip = createTemporaryObject(tipComponent, null, {
            text: "/usr/bin/python3 --very-long-unbroken-argument=0123456789abcdef0123456789abcdef0123456789abcdef",
            maxWidth: 260
        })
        verify(tip !== null)
        verify(tip.width <= 260 + 0.5, "PanelToolTip exceeded maxWidth: " + tip.width)

        var sb = createTemporaryObject(scrollBarComponent, null, {
            activeScroll: false, viewportHeight: 200
        })
        verify(sb !== null)
        compare(sb.gutter, 0)
        compare(sb.topPadding, 0)
        compare(sb.bottomPadding, 0)
        compare(sb.leftPadding, 0)
        compare(sb.rightPadding, 0)
        sb.activeScroll = true
        verify(sb.gutter >= 10)
    }

    Component {
        id: heroComponent
        PanelHero {
            trailingControl: Component { Text { text: "3" } }
        }
    }
    Component { id: fieldComponent; TextField {} }
    Component { id: dialogComponent; ConfirmDialog {} }
    Component { id: tipComponent; PanelToolTip {} }
    Component { id: scrollBarComponent; SlimScrollBar {} }
}
