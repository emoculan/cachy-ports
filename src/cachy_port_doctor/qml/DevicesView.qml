import QtQuick
import qs.Commons

// Devices page: full-height virtualized device table preserving selection highlight.
Item {
  id: root
  property string fontMono: "monospace"
  property var hosts: []
  property string selfName: ""
  property string selectedIp: ""
  property int ageTick: 0
  signal hostSelected(string ip)
  signal actionRequested(var request)

  DeviceTable {
    anchors.fill: parent
    anchors.margins: 18
    fontMono: root.fontMono
    hosts: root.hosts
    title: "Devices on Your Network"
    compact: false
    selfName: root.selfName
    selectedIp: root.selectedIp
    ageTick: root.ageTick
    onHostSelected: function(ip) { root.hostSelected(ip) }
    onActionRequested: function(req) { root.actionRequested(req) }
  }
}
