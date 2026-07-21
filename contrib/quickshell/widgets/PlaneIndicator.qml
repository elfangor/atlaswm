import QtQuick
import ".."

// Per-monitor plane pool: renders every plane id, highlights the one this
// monitor currently shows (AtlasIpc.planeFor(connector)).
Row {
    id: root
    property string connector: ""
    spacing: 6

    Text {
        text: "▦"
        color: Theme.blue
        font.pixelSize: Theme.iconSize
    }
    Repeater {
        model: AtlasIpc.planes
        Text {
            required property var modelData
            readonly property int active: AtlasIpc.planeFor(root.connector)
            text: modelData
            font.family: Theme.fontFamily
            font.pixelSize: Theme.fontSize
            font.bold: modelData === active
            color: modelData === active ? Theme.green : Theme.dim
        }
    }
}
