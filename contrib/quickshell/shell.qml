import QtQuick
import Quickshell
import Quickshell.Wayland
import "."
import "widgets"

// One bar (wlr-layer-shell PanelWindow) per monitor. The panel is inlined as
// the Variants delegate — Quickshell's Variants only injects `modelData` into
// an INLINE delegate, not an external component, so the panel cannot live in
// its own Bar.qml file. Per-widget modularity lives in widgets/ instead.
ShellRoot {
    Variants {
        model: Quickshell.screens
        delegate: PanelWindow {
            id: bar
            required property ShellScreen modelData
            screen: modelData

            anchors { top: true; left: true; right: true }
            implicitHeight: Theme.barHeight
            color: Theme.bg
            exclusiveZone: Theme.barHeight

            Row {
                id: leftRow
                anchors { left: parent.left; leftMargin: Theme.pad; verticalCenter: parent.verticalCenter }
                spacing: Theme.gap
                PlaneIndicator { connector: bar.modelData.name }
                Submap {}
            }

            Row {
                id: rightRow
                anchors { right: parent.right; rightMargin: Theme.pad; verticalCenter: parent.verticalCenter }
                spacing: Theme.gap
                MediaPlayer {}
                AudioControl {}
                BrightnessControl {}
                NetControl {}
                BatteryControl {}
                // One tray only (StatusNotifierItems would duplicate on every
                // monitor): the first screen stands in for "primary" — Wayland
                // has no primary-output concept. (QS-03: was hardcoded eDP-1.)
                Tray { visible: bar.modelData === Quickshell.screens[0] }
                Clock {}
                PowerMenu {}
            }
        }
    }
}

