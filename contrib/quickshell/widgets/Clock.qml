import QtQuick
import ".."

// Clock with a click-to-open month calendar. Timer + new Date() (the
// pattern proven on this Quickshell build) rather than SystemClock.
Item {
    id: root
    property var now: new Date()
    implicitWidth: label.implicitWidth
    implicitHeight: Theme.barHeight

    Timer {
        interval: 10000; running: true; repeat: true
        onTriggered: root.now = new Date()
    }

    Text {
        id: label
        anchors.centerIn: parent
        color: Theme.fg
        font.family: Theme.fontFamily
        font.pixelSize: Theme.fontSize
        text: Qt.formatDateTime(root.now, "ddd dd MMM  HH:mm")
    }

    MouseArea { anchors.fill: parent; onClicked: cal.toggle() }

    Popup {
        id: cal
        anchorItem: root

        Column {
            spacing: 6

            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                color: Theme.blue
                font.bold: true
                font.family: Theme.fontFamily
                font.pixelSize: Theme.fontSize
                text: Qt.formatDate(root.now, "MMMM yyyy")
            }

            // Mon-first weekday header + day grid aligned to the weekday
            // of the 1st of the month.
            Grid {
                columns: 7
                spacing: 4

                Repeater {
                    model: ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"]
                    Text {
                        required property string modelData
                        width: 24
                        horizontalAlignment: Text.AlignHCenter
                        color: Theme.dim
                        font.family: Theme.fontFamily
                        font.pixelSize: Theme.fontSize
                        text: modelData
                    }
                }

                Repeater {
                    // leading blanks: JS getDay() is 0=Sun; shift to Mon-first
                    model: {
                        var first = new Date(root.now.getFullYear(), root.now.getMonth(), 1);
                        return (first.getDay() + 6) % 7;
                    }
                    Item { width: 24; height: 18 }
                }

                Repeater {
                    model: new Date(root.now.getFullYear(), root.now.getMonth() + 1, 0).getDate()
                    Text {
                        required property int index
                        readonly property int day: index + 1
                        readonly property bool today: day === root.now.getDate()
                        width: 24
                        horizontalAlignment: Text.AlignHCenter
                        color: today ? Theme.green : Theme.fg
                        font.bold: today
                        font.family: Theme.fontFamily
                        font.pixelSize: Theme.fontSize
                        text: day
                    }
                }
            }
        }
    }
}
