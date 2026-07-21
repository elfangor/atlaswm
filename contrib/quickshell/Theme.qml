pragma Singleton
import QtQuick

QtObject {
    // Tokyo Night palette
    readonly property color bg:          "#1a1b26"
    readonly property color bgHighlight: "#292e42"
    readonly property color fg:          "#c0caf5"
    readonly property color dim:         "#565f89"
    readonly property color blue:        "#7aa2f7"
    readonly property color cyan:        "#7dcfff"
    readonly property color green:       "#9ece6a"
    readonly property color magenta:     "#bb9af7"
    readonly property color red:         "#f7768e"
    readonly property color yellow:      "#e0af68"
    readonly property color orange:      "#ff9e64"

    // Metrics
    readonly property int barHeight:  30
    readonly property int fontSize:   13
    readonly property int iconSize:   15
    readonly property int gap:        14
    readonly property int pad:        10
    readonly property int radius:     6
    readonly property string fontFamily: "JetBrainsMono Nerd Font"
}
