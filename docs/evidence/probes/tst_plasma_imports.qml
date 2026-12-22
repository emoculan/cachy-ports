import QtQuick
import QtTest
import org.kde.plasma.core as PlasmaCore
import org.kde.plasma.components as PlasmaComponents3
import org.kde.plasma.extras as PlasmaExtras
import org.kde.plasma.plasmoid
import org.kde.kirigami as Kirigami
import org.kde.ksvg as KSvg

TestCase {
    name: "PlasmaImports"
    when: windowShown
    PlasmaComponents3.Button { id: btn; text: "hello" }
    PlasmaExtras.Heading { id: heading; text: "heading"; level: 2 }
    Kirigami.Icon { id: kicon; source: "network-wired" }
    function test_imports() {
        compare(btn.text, "hello")
        compare(heading.text, "heading")
        verify(Kirigami.Theme !== undefined)
        verify(Kirigami.Units !== undefined)
    }
}
