import QtQuick
import Quickshell.Services.UPower
import ".."

// Battery % + charge state, click for detail. UPower.displayDevice.percentage
// is 0..1 on this build (noctalia-confirmed), hence the *100.
Item {
    id: root
    readonly property var dev: UPower.displayDevice
    readonly property bool present: dev && dev.ready && dev.isPresent
    readonly property int pct: present ? Math.round(dev.percentage * 100) : 0
    readonly property bool charging: present && dev.state === UPowerDeviceState.Charging
    readonly property bool full: present
        && (dev.state === UPowerDeviceState.FullyCharged
            || dev.state === UPowerDeviceState.PendingCharge)

    visible: present
    implicitWidth: row.implicitWidth
    implicitHeight: Theme.barHeight

    Row {
        id: row
        anchors.verticalCenter: parent.verticalCenter
        spacing: 5

        Text {
            // nf-md battery gauge: pick the glyph matching the charge decile
            text: {
                if (root.charging || root.full) return "󰂄";
                var gauge = ["󰁺", "󰁻", "󰁼", "󰁽", "󰁾", "󰁿", "󰂀", "󰂁", "󰂂", "󰁹"];
                return gauge[Math.max(0, Math.min(9, Math.floor(root.pct / 10) - (root.pct === 100 ? 1 : 0)))];
            }
            color: root.pct <= 15 && !root.charging && !root.full
                   ? Theme.red
                   : (root.charging || root.full ? Theme.green : Theme.yellow)
            font.family: Theme.fontFamily
            font.pixelSize: Theme.iconSize
        }
        Text {
            text: root.pct + "%"
            color: Theme.fg
            font.family: Theme.fontFamily
            font.pixelSize: Theme.fontSize
        }
    }

    MouseArea { anchors.fill: parent; onClicked: pop.toggle() }

    Popup {
        id: pop
        anchorItem: root

        Column {
            spacing: 4
            Text {
                color: Theme.fg
                font.family: Theme.fontFamily
                font.pixelSize: Theme.fontSize
                text: (root.charging ? "Charging — " : root.full ? "Plugged — " : "Discharging — ")
                      + root.pct + "%"
            }
            Text {
                visible: root.present && !root.charging && !root.full && root.dev.timeToEmpty > 0
                color: Theme.dim
                font.family: Theme.fontFamily
                font.pixelSize: Theme.fontSize
                text: {
                    var s = root.present ? root.dev.timeToEmpty : 0;
                    var h = Math.floor(s / 3600), m = Math.round((s % 3600) / 60);
                    return "≈ " + h + "h" + (m < 10 ? "0" : "") + m + " remaining";
                }
            }
        }
    }
}
