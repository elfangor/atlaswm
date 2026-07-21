import QtQuick
import ".."

// Network: signal-strength wifi glyph (or wired/off), click for wifi list.
Item {
    id: root
    implicitWidth: label.implicitWidth
    implicitHeight: Theme.barHeight

    function glyph() {
        if (Net.state === "wired") return "󰈀";
        if (Net.state === "off") return "󰤭";
        if (Net.strength > 75) return "󰤨";
        if (Net.strength > 50) return "󰤥";
        if (Net.strength > 25) return "󰤢";
        return "󰤟";
    }

    Text {
        id: label
        anchors.centerIn: parent
        color: Net.state === "off" ? Theme.dim : Theme.fg
        font.family: Theme.fontFamily
        font.pixelSize: Theme.fontSize
        text: root.glyph() + (Net.state === "wifi" ? " " + Net.strength + "%" : "")
    }

    MouseArea {
        anchors.fill: parent
        onClicked: { Net.scan(); pop.toggle(); }
    }

    Popup {
        id: pop
        anchorItem: root

        Column {
            spacing: 4
            Text {
                color: Theme.blue
                font.bold: true
                font.family: Theme.fontFamily
                font.pixelSize: Theme.fontSize
                text: "󰤨  Wi-Fi" + (Net.ssid !== "" ? "  —  " + Net.ssid : "")
            }
            ListView {
                id: list
                model: Net.networks
                width: 260
                // cap so a crowded scan can't push the popup off-screen;
                // scroll (wheel/drag) for the rest
                height: Math.min(contentHeight, 12 * 22)
                clip: true

                delegate: Text {
                    required property var modelData
                    height: 22
                    verticalAlignment: Text.AlignVCenter
                    color: modelData.active ? Theme.green : Theme.fg
                    font.family: Theme.fontFamily
                    font.pixelSize: Theme.fontSize
                    elide: Text.ElideRight
                    width: list.width
                    text: (modelData.active ? "● " : "  ") + modelData.ssid
                          + "  " + modelData.strength + "%"
                    MouseArea {
                        anchors.fill: parent
                        onClicked: { Net.connectTo(modelData.ssid); pop.toggle(); }
                    }
                }
            }
        }
    }
}
