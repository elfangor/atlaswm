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
    // True once `brightnessctl info` has parsed — false on machines with no
    // backlight device (e.g. the desktop), which hides the widget and stops
    // the poll timer instead of respawning a failing process forever (QS-04).
    property bool present: false
    // Queued set() target while setProc runs (-1 = none). `running = true` is
    // a no-op on a live Process, so without the queue every set() during the
    // previous brightnessctl's lifetime is silently dropped (a slider drag
    // would stick at its first sample).
    property real pending: -1
    // What callers should step from: the queued target if one exists, else the
    // last-read value. Stepping from `value` mid-burst compounds staleness
    // (value only refreshes after the process exits).
    readonly property real target: pending >= 0 ? pending : value

    function refresh() { readProc.running = true }

    function set(v) {
        // 1% floor: 0% switches most backlights fully off (recover blind).
        var clamped = Math.max(0.01, Math.min(1, v));
        if (setProc.running) {
            root.pending = clamped;
            return;
        }
        apply(clamped);
    }

    function apply(v) {
        setProc.command = ["brightnessctl", "-m", "set", Math.round(v * 100) + "%"];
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
                    root.present = true;
                }
            }
        }
    }

    Process {
        id: setProc
        onExited: {
            if (root.pending >= 0) {
                var v = root.pending;
                root.pending = -1;
                root.apply(v);
            } else {
                root.refresh();
            }
        }
    }

    Timer {
        interval: 5000; running: root.present; repeat: true
        onTriggered: root.refresh()
    }

    Component.onCompleted: refresh()
}
