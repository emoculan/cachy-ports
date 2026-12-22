import QtQuick
import QtTest

TestCase {
    name: "ProbeTests"
    when: windowShown
    Rectangle { id: box; width: 80; height: 40; color: "red" }
    function test_basic() {
        compare(1 + 1, 2)
        compare(box.width, 80)
    }
}
