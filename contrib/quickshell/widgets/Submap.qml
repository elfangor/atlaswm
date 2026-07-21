import QtQuick
import ".."

// Visible only while a modal submap (resize / pan / …) is active.
Text {
    visible: AtlasIpc.submap !== ""
    text: "󰌌 " + AtlasIpc.submap
    color: Theme.orange
    font.family: Theme.fontFamily
    font.pixelSize: Theme.fontSize
    font.bold: true
}
