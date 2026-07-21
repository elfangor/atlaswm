import QtQuick
import ".."

// Minimal horizontal slider: click or drag to set. Emits moved(0..1).
Item {
    id: root
    property real value: 0
    signal moved(real v)
    implicitWidth: 140
    implicitHeight: 18

    Rectangle {
        id: track
        anchors.verticalCenter: parent.verticalCenter
        width: parent.width
        height: 6
        radius: 3
        color: Theme.bg

        Rectangle {
            width: track.width * Math.max(0, Math.min(1, root.value))
            height: parent.height
            radius: 3
            color: Theme.blue
        }
    }

    MouseArea {
        anchors.fill: parent
        onPressed: (m) => root.moved(Math.max(0, Math.min(1, m.x / width)))
        onPositionChanged: (m) => {
            if (pressed) root.moved(Math.max(0, Math.min(1, m.x / width)))
        }
    }
}
