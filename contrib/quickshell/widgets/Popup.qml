import QtQuick
import Quickshell
import ".."

// Shared popup chrome: a small Tokyo Night panel that drops below the bar,
// anchored to the widget that owns it. Toggle with toggle().
PopupWindow {
    id: pop
    property Item anchorItem: null
    default property alias contentData: inner.data

    implicitWidth: inner.childrenRect.width + 2 * Theme.pad
    implicitHeight: inner.childrenRect.height + 2 * Theme.pad
    visible: false
    color: "transparent"

    anchor.item: anchorItem
    anchor.rect.y: Theme.barHeight

    function toggle() { pop.visible = !pop.visible }

    Rectangle {
        anchors.fill: parent
        color: Theme.bgHighlight
        radius: Theme.radius
        border.color: Theme.dim
        border.width: 1

        Item {
            id: inner
            anchors.fill: parent
            anchors.margins: Theme.pad
        }
    }
}
