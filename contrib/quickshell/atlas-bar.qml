// atlas-bar.qml — a minimal standalone Quickshell bar that proves the
// AtlasIpc glue works against atlaswm, and doubles as a copy-paste reference
// for embedding the same bindings into a noctalia widget.
//
// RUN IT DIRECTLY (no install, no noctalia needed) to sanity-check the IPC:
//   qs -p contrib/quickshell/atlas-bar.qml
// You should see "PLANE <n>" update as you switch planes, and the submap
// name appear/disappear as you enter/exit a modal submap (resize / pan / …).
//
// It's a wlr-layer-shell client, so atlaswm renders it like any bar. Once
// you're happy, lift the AtlasIpc.* bindings below into your noctalia bar
// widget — the singleton is the reusable part; this window is just a demo.

import QtQuick
import Quickshell
import Quickshell.Wayland
import "."

ShellRoot {
    PanelWindow {
        anchors { top: true; left: true; right: true }
        implicitHeight: 28
        color: "#1e1e2e"

        Row {
            anchors.verticalCenter: parent.verticalCenter
            anchors.left: parent.left
            anchors.leftMargin: 12
            spacing: 16

            // --- Plane indicator: render the pool, highlight the active one
            Row {
                spacing: 6
                Text {
                    text: "PLANE"
                    color: "#cdd6f4"
                    font.pixelSize: 14
                    font.bold: true
                    anchors.verticalCenter: parent.verticalCenter
                }
                Repeater {
                    model: AtlasIpc.planes
                    Text {
                        required property var modelData
                        text: modelData
                        font.pixelSize: 14
                        font.bold: modelData === AtlasIpc.activePlane
                        color: modelData === AtlasIpc.activePlane ? "#a6e3a1" : "#6c7086"
                    }
                }
            }

            // --- Submap indicator: visible only while a submap is active
            Text {
                text: "⌨ " + AtlasIpc.submap   // ⌨ name
                visible: AtlasIpc.submap !== ""
                color: "#fab387"
                font.pixelSize: 14
                font.bold: true
                anchors.verticalCenter: parent.verticalCenter
            }
        }

        // Right side: a couple more bindings, to show what's available.
        Row {
            anchors.verticalCenter: parent.verticalCenter
            anchors.right: parent.right
            anchors.rightMargin: 12
            spacing: 14

            Text {
                text: "gather:" + AtlasIpc.gather
                visible: AtlasIpc.gather !== ""
                color: "#f9e2af"; font.pixelSize: 13
            }
            Text {
                text: AtlasIpc.overview ? "OVERVIEW" : ""
                visible: AtlasIpc.overview
                color: "#89b4fa"; font.pixelSize: 13; font.bold: true
            }
            Text {
                text: AtlasIpc.connected ? "" : "atlasctl ✕"   // ✕ disconnected
                visible: !AtlasIpc.connected
                color: "#f38ba8"; font.pixelSize: 13
            }
        }
    }
}
