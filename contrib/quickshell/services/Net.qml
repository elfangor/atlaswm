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

    // Connect-attempt feedback (QS-10): which SSID is in flight, and how the
    // last attempt failed ("" = no failure). needsPassword flags the
    // secrets-required nmcli error so the widget can say so explicitly.
    property string connecting: ""
    property string errorSsid: ""
    property string connectError: ""
    property bool needsPassword: false

    // Queued connect target while conProc runs (null = none). `running = true`
    // is a no-op on a live Process, so without the queue a second click while
    // a previous (multi-second) nmcli connect runs is silently dropped.
    property var pendingConnect: null

    function refresh() { statusProc.running = true }
    // Popup-open scan: nmcli's default rescan policy (may hit hardware).
    function scan() { rescan("auto") }
    function rescan(policy) {
        scanProc.command = ["nmcli", "-t", "--rescan", policy,
                            "-f", "ACTIVE,SIGNAL,SSID", "device", "wifi", "list"];
        scanProc.running = true;
    }

    // Split one `nmcli -t` line on unescaped ':' and unescape '\:' / '\\'
    // (terse mode escapes both inside field values — a naive split(":")
    // mangles any SSID containing a colon or backslash). (QS-09.)
    function splitTerse(line) {
        var fields = [];
        var cur = "";
        for (var i = 0; i < line.length; i++) {
            var c = line.charAt(i);
            if (c === "\\" && i + 1 < line.length) cur += line.charAt(++i);
            else if (c === ":") { fields.push(cur); cur = ""; }
            else cur += c;
        }
        fields.push(cur);
        return fields;
    }

    function connectTo(name, password) {
        if (conProc.running) {
            root.pendingConnect = { ssid: name, password: password || "" };
            return;
        }
        root.connecting = name;
        root.errorSsid = "";
        root.connectError = "";
        root.needsPassword = false;
        var cmd = ["nmcli", "device", "wifi", "connect", name];
        if (password) cmd = cmd.concat(["password", password]);
        conProc.command = cmd;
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
                    var p = root.splitTerse(lines[i]);
                    if (p.length < 2 || p[1] !== "connected") continue;
                    if (p[0] === "ethernet") st = "wired";
                    else if (p[0] === "wifi" && st !== "wired") st = "wifi";
                }
                root.state = st;
                // Background refresh: --rescan no — the 10 s poll must not
                // trigger hardware wifi scans (latency spikes + battery); a
                // fresh scan happens when the popup opens (scan()). (QS-15.)
                if (st === "wifi") root.rescan("no");
                else { root.ssid = ""; root.strength = 0; }
            }
        }
    }

    Process {
        id: scanProc
        stdout: StdioCollector {
            onStreamFinished: {
                // one row per BSSID → dedupe by SSID, keeping the strongest
                var bySsid = {};
                var lines = text.trim().split("\n");
                for (var i = 0; i < lines.length; i++) {
                    var p = root.splitTerse(lines[i]);
                    if (p.length < 3 || p[2] === "") continue;
                    var net = {
                        active: p[0] === "yes",
                        strength: parseInt(p[1]) || 0,
                        ssid: p[2]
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
        stderr: StdioCollector { id: conErr }
        onExited: function (code) {
            var attempted = root.connecting;
            root.connecting = "";
            if (code !== 0 && attempted !== "") {
                var msg = conErr.text.trim();
                root.errorSsid = attempted;
                // nmcli's secrets-required wording (two variants across
                // versions); anything else is surfaced verbatim.
                root.needsPassword = msg.indexOf("Secrets were required") >= 0
                    || msg.indexOf("passwords or encryption keys are required") >= 0;
                root.connectError = root.needsPassword
                    ? "password required — connect once via nmcli/nmtui"
                    : (msg !== "" ? msg : "connect failed");
            }
            if (root.pendingConnect) {
                var q = root.pendingConnect;
                root.pendingConnect = null;
                root.connectTo(q.ssid, q.password);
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
