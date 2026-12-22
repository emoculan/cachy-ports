import QtQuick
import org.kde.kirigami as Kirigami
Kirigami.ApplicationWindow {
    width: 320; height: 180; visible: true
    page: Kirigami.Page {
        title: "Kirigami Probe"
        Rectangle { anchors.fill: parent; color: Kirigami.Theme.backgroundColor; Text { anchors.centerIn: parent; text: "Kirigami window OK"; color: Kirigami.Theme.textColor } }
    }
}
