pragma Singleton

// Backlight state via brightnessctl (no Quickshell built-in for this).
// -m output: "device,class,current,percent%,max"
import QtQuick
import Quickshell
import Quickshell.Io

Singleton {
    id: root

    property int cur: 0
    property int max: 1
    readonly property real value: max > 0 ? cur / max : 0

    function refresh() { readProc.running = true }

    function set(v) {
        var pct = Math.round(Math.max(0, Math.min(1, v)) * 100);
        setProc.command = ["brightnessctl", "-m", "set", pct + "%"];
        setProc.running = true;
    }

    Process {
        id: readProc
        command: ["brightnessctl", "-m", "info"]
        stdout: StdioCollector {
            onStreamFinished: {
                var f = text.trim().split(",");
                if (f.length >= 5) {
                    root.cur = parseInt(f[2]) || 0;
                    root.max = parseInt(f[4]) || 1;
                }
            }
        }
    }

    Process {
        id: setProc
        onExited: root.refresh()
    }

    Timer {
        interval: 5000; running: true; repeat: true
        onTriggered: root.refresh()
    }

    Component.onCompleted: refresh()
}
