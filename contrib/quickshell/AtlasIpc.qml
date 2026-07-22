pragma Singleton

// AtlasIpc — a Quickshell singleton exposing atlaswm's live state.
//
// noctalia (and any Quickshell shell) speaks its supported compositors'
// native IPC (niri / Hyprland / sway / …). atlaswm has its OWN protocol
// (`atlasctl subscribe`, see contrib/waybar/), so the workspace/submap
// widgets a Quickshell shell ships won't light up out of the box. This
// singleton is the glue: it tails `atlasctl subscribe` and turns the JSON
// event stream into reactive QML properties you can bind in any widget.
//
// USE IT (from a noctalia widget or your own bar):
//   import "."                 // or wherever you dropped these files
//   Text { text: "PLANE " + AtlasIpc.activePlane }
//   Text { text: AtlasIpc.submap; visible: AtlasIpc.submap !== "" }
//
// It is EVENT-DRIVEN (no polling): atlasctl sends a snapshot first, then
// live events. It reconnects automatically if atlaswm restarts.
//
// Requirements: `atlasctl` reachable (PATH lookup with ~/.local/bin
// prepended — override with the $ATLASCTL env var) and a running atlaswm.
// atlasctl finds
// the compositor via $ATLASWM_SOCKET, which atlaswm exports to everything it
// spawns, so a noctalia started from spawn-at-startup inherits it.

import QtQuick
import Quickshell
import Quickshell.Io

Singleton {
    id: root

    // --- Reactive state, mirrored from the snapshot + live events --------
    property string submap: ""          // active modal submap ("" = none)
    property string mod: ""             // resolved Mod key (e.g. "alt")
    property int focused: -1            // focused window id (-1 = none)
    property int activePlane: 0         // plane the active monitor shows
    property var planes: []             // whole plane pool, ids in pool order
    property var outputs: []            // [{name, plane, active}] per-output
    property string gather: ""          // active gather tag ("" = none)
    property string summon: ""          // active summon tag ("" = none)
    property bool overview: false       // overview view open?
    property bool connected: false      // is the subscribe stream live?

    // Plane shown by a specific connector (e.g. "DP-1"); falls back to the
    // global active plane if that output isn't up yet. Use for a per-monitor
    // bar so each monitor highlights its own plane.
    function planeFor(connector) {
        for (var i = 0; i < outputs.length; i++)
            if (outputs[i].name === connector)
                return outputs[i].plane;
        return activePlane;
    }

    function handleLine(line) {
        if (!line || line.length === 0)
            return;
        var ev;
        try { ev = JSON.parse(line); } catch (e) { return; }
        switch (ev.event) {
        case "snapshot":
            submap = ev.submap || "";
            mod = ev.mod || "";
            focused = (ev.focused === null || ev.focused === undefined) ? -1 : ev.focused;
            activePlane = ev.active_plane;
            planes = ev.planes || [];
            outputs = ev.outputs || [];
            gather = ev.gather || "";
            summon = ev.summon || "";
            overview = ev.overview || false;
            break;
        case "submap":
            submap = ev.state === "enter" ? (ev.name || "") : "";
            break;
        case "focus":
            focused = (ev.id === null || ev.id === undefined) ? -1 : ev.id;
            break;
        case "plane":
            if (ev.change === "created") {
                var p = planes.slice();
                if (p.indexOf(ev.id) < 0) { p.push(ev.id); p.sort(function (a, b) { return a - b; }); }
                planes = p;
            } else if (ev.change === "closed") {
                planes = planes.filter(function (x) { return x !== ev.id; });
            } else if (ev.change === "switch") {
                activePlane = ev.id;
            }
            break;
        case "output-plane":
            // Update the matching output's plane (replace the array so the
            // binding re-evaluates).
            var outs = outputs.slice();
            var found = false;
            for (var i = 0; i < outs.length; i++)
                if (outs[i].name === ev.output) { outs[i] = { name: ev.output, plane: ev.plane, active: outs[i].active }; found = true; }
            if (!found)
                outs.push({ name: ev.output, plane: ev.plane, active: false });
            outputs = outs;
            break;
        case "gather":
            gather = ev.change === "enter" ? ev.tag : "";
            break;
        case "summon":
            summon = ev.change === "enter" ? ev.tag : "";
            break;
        case "overview":
            overview = ev.change === "enter";
            break;
        // window / tag / anchor / mark / config events are available on the
        // same stream — add cases here as you build widgets that need them.
        }
    }

    // The subscribe stream. Like the waybar scripts, prepend ~/.local/bin
    // (where a user-built atlasctl lives; compositor-spawned shells often
    // lack it) and then resolve via PATH — NOT a hardcoded absolute path,
    // which breaks on hosts where atlasctl is elsewhere on PATH (e.g. a
    // NixOS system package). $ATLASCTL still overrides. (QS-02.)
    Process {
        id: proc
        command: ["sh", "-c", "PATH=\"$HOME/.local/bin:$PATH\"; exec \"${ATLASCTL:-atlasctl}\" subscribe"]
        running: true
        stdout: SplitParser {
            onRead: function (line) { root.connected = true; root.handleLine(line); }
        }
        onExited: {
            root.connected = false;
            root.submap = "";        // clear stale modal state on disconnect
            reconnect.start();        // atlaswm restarted? try again shortly
        }
    }

    Timer {
        id: reconnect
        interval: 2000
        repeat: false
        onTriggered: proc.running = true
    }
}
