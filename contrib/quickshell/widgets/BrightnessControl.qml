import QtQuick
import ".."

// Backlight: text + %, scroll to adjust, click for slider.
// Hidden on machines with no backlight device (Brightness.present).
Item {
    id: root
    visible: Brightness.present
    implicitWidth: label.implicitWidth
    implicitHeight: Theme.barHeight

    Text {
        id: label
        anchors.centerIn: parent
        color: Theme.fg
        font.family: Theme.fontFamily
        font.pixelSize: Theme.fontSize
        text: "󰃠 " + Math.round(Brightness.value * 100) + "%"
    }

    MouseArea {
        anchors.fill: parent
        onClicked: pop.toggle()
        onWheel: (w) => Brightness.set(Brightness.target + (w.angleDelta.y > 0 ? 0.05 : -0.05))
    }

    Popup {
        id: pop
        anchorItem: root
        Slider {
            value: Brightness.value
            onMoved: (v) => Brightness.set(v)
        }
    }
}
