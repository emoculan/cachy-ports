pragma Singleton
import QtQuick

QtObject {
  readonly property bool rightToLeft: Qt.application.layoutDirection === Qt.RightToLeft

  function t(key, ...args) {
    switch (String(key)) {
    case "common.cancel": return "Cancel"
    case "common.confirm": return "Confirm"
    case "common.ok": return "OK"
    default: return String(key)
    }
  }
}
