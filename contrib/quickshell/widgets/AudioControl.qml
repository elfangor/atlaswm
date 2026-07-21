import QtQuick
import Quickshell.Services.Pipewire
import ".."

// Volume: text + %, scroll to adjust, middle-click to mute, click for slider.
Item {
    id: root
    readonly property var sink: Pipewire.ready ? Pipewire.defaultAudioSink : null
    readonly property real vol: sink && sink.audio ? sink.audio.volume : 0
    readonly property bool muted: sink && sink.audio ? sink.audio.muted : true

    implicitWidth: label.implicitWidth
    implicitHeight: Theme.barHeight

    // keep the sink node bound so audio properties stay live
    PwObjectTracker { objects: root.sink ? [root.sink] : [] }

    Text {
        id: label
        anchors.centerIn: parent
        color: root.muted ? Theme.dim : Theme.fg
        font.family: Theme.fontFamily
        font.pixelSize: Theme.fontSize
        text: (root.muted ? "󰝟" : root.vol > 0.5 ? "󰕾" : root.vol > 0 ? "󰖀" : "󰕿")
              + " " + Math.round(root.vol * 100) + "%"
    }

    MouseArea {
        anchors.fill: parent
        acceptedButtons: Qt.LeftButton | Qt.MiddleButton
        onClicked: (m) => {
            if (m.button === Qt.MiddleButton) {
                if (root.sink && root.sink.audio)
                    root.sink.audio.muted = !root.muted;
            } else {
                pop.toggle();
            }
        }
        onWheel: (w) => {
            if (!root.sink || !root.sink.audio) return;
            var step = w.angleDelta.y > 0 ? 0.05 : -0.05;
            root.sink.audio.volume = Math.max(0, Math.min(1, root.vol + step));
        }
    }

    Popup {
        id: pop
        anchorItem: root
        Slider {
            value: root.vol
            onMoved: (v) => {
                if (root.sink && root.sink.audio) root.sink.audio.volume = v;
            }
        }
    }
}
