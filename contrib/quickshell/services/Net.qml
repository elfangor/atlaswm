pragma Singleton

// Network state via nmcli (no Quickshell built-in). Polls at a low rate;
// refreshes immediately after a connect attempt.
import QtQuick
import Quickshell
import Quickshell.Io

Singleton {
    id: root

    property string state: "off"      // wifi | wired | off
    property string ssid: ""
    property int strength: 0          // wifi signal 0..100
    property var networks: []         // [{ssid, strength, active}]

    // Queued connect target while conProc runs ("" = none). `running = true`
    // is a no-op on a live Process, so without the queue a second click while
    // a previous (multi-second) nmcli connect runs is silently dropped.
    property string pendingConnect: ""

    function refresh() { statusProc.running = true }
    function scan() { scanProc.running = true }
    function connectTo(name) {
        if (conProc.running) {
            root.pendingConnect = name;
            return;
        }
        conProc.command = ["nmcli", "device", "wifi", "connect", name];
        conProc.running = true;
    }

    Process {
        id: statusProc
        command: ["nmcli", "-t", "-f", "TYPE,STATE,CONNECTION", "device", "status"]
        stdout: StdioCollector {
            onStreamFinished: {
                var st = "off";
                var lines = text.trim().split("\n");
                for (var i = 0; i < lines.length; i++) {
                    var p = lines[i].split(":");
                    if (p.length < 2 || p[1] !== "connected") continue;
                    if (p[0] === "ethernet") st = "wired";
                    else if (p[0] === "wifi" && st !== "wired") st = "wifi";
                }
                root.state = st;
                if (st === "wifi") root.scan();
                else { root.ssid = ""; root.strength = 0; }
            }
        }
    }

    Process {
        id: scanProc
        command: ["nmcli", "-t", "-f", "ACTIVE,SIGNAL,SSID", "device", "wifi", "list"]
        stdout: StdioCollector {
            onStreamFinished: {
                // one row per BSSID → dedupe by SSID, keeping the strongest
                var bySsid = {};
                var lines = text.trim().split("\n");
                for (var i = 0; i < lines.length; i++) {
                    var p = lines[i].split(":");
                    if (p.length < 3 || p[2] === "") continue;
                    var net = {
                        active: p[0] === "yes",
                        strength: parseInt(p[1]) || 0,
                        ssid: p.slice(2).join(":")
                    };
                    var seen = bySsid[net.ssid];
                    if (!seen || net.active || (!seen.active && net.strength > seen.strength))
                        bySsid[net.ssid] = net;
                    if (net.active) { root.ssid = net.ssid; root.strength = net.strength; }
                }
                var nets = Object.values(bySsid);
                nets.sort(function (a, b) {
                    if (a.active !== b.active) return a.active ? -1 : 1;
                    return b.strength - a.strength;
                });
                root.networks = nets;
            }
        }
    }

    Process {
        id: conProc
        onExited: {
            if (root.pendingConnect !== "") {
                var name = root.pendingConnect;
                root.pendingConnect = "";
                root.connectTo(name);
            } else {
                root.refresh();
            }
        }
    }

    Timer {
        interval: 10000; running: true; repeat: true
        onTriggered: root.refresh()
    }

    Component.onCompleted: refresh()
}
