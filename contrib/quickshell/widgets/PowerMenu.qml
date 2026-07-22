import QtQuick
import Quickshell
import ".."

// Session/power actions behind a popup. Lock uses swaylock (the Mod+Shift+x
// bind); logout ends this login session via $XDG_SESSION_ID.
Item {
    id: root
    implicitWidth: label.implicitWidth
    implicitHeight: Theme.barHeight

    // Detached, not an attached Process: swaylock must survive a qs
    // crash/restart, or the compositor's dead-locker handling would cancel
    // the lock and leave the session silently unlocked.
    function run(cmd) {
        pop.visible = false;
        Quickshell.execDetached(cmd);
    }

    Text {
        id: label
        anchors.centerIn: parent
        text: "⏻"
        color: Theme.red
        font.family: Theme.fontFamily
        font.pixelSize: Theme.iconSize
    }

    MouseArea { anchors.fill: parent; onClicked: pop.toggle() }

    Popup {
        id: pop
        anchorItem: root

        Column {
            spacing: 2

            Repeater {
                model: [
                    { label: "󰌾  Lock", cmd: ["swaylock"] },
                    { label: "󰍃  Logout", cmd: ["sh", "-c", "loginctl terminate-session \"$XDG_SESSION_ID\""] },
                    { label: "󰒲  Suspend", cmd: ["systemctl", "suspend"] },
                    { label: "󰜉  Reboot", cmd: ["systemctl", "reboot"] },
                    { label: "⏻  Power off", cmd: ["systemctl", "poweroff"] }
                ]

                Rectangle {
                    required property var modelData
                    width: 150
                    height: 26
                    radius: Theme.radius
                    color: hover.hovered ? Theme.bg : "transparent"

                    Text {
                        anchors { left: parent.left; leftMargin: 8; verticalCenter: parent.verticalCenter }
                        text: parent.modelData.label
                        color: Theme.fg
                        font.family: Theme.fontFamily
                        font.pixelSize: Theme.fontSize
                    }
                    HoverHandler { id: hover }
                    MouseArea {
                        anchors.fill: parent
                        onClicked: root.run(parent.modelData.cmd)
                    }
                }
            }
        }
    }
}
