import QtQuick
import Quickshell
import Quickshell.Wayland
import "."

PanelWindow {
    id: bar
    required property var modelData
    screen: modelData

    anchors { top: true; left: true; right: true }
    implicitHeight: Theme.barHeight
    color: Theme.bg
    // reserve the space so tiled windows don't sit under the bar
    exclusiveZone: Theme.barHeight

    // left group
    Row {
        id: leftRow
        anchors { left: parent.left; leftMargin: Theme.pad; verticalCenter: parent.verticalCenter }
        spacing: Theme.gap
    }

    // right group
    Row {
        id: rightRow
        anchors { right: parent.right; rightMargin: Theme.pad; verticalCenter: parent.verticalCenter }
        spacing: Theme.gap
    }
}
