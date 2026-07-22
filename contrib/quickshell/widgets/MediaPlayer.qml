import QtQuick
import Quickshell.Services.Mpris
import ".."

// Now-playing (Mpris): click glyph = play/pause, scroll = next/prev track.
// Hidden when no player is present.
Item {
    id: root

    // Sticky selection, recomputed on player-list / playback changes — NOT a
    // preference binding: "prefer whichever isPlaying, else ps[0]" re-bound
    // the widget to a DIFFERENT player the moment the user paused the active
    // one (pause Firefox → widget flips to Spotify → next click plays
    // Spotify). Keep the just-paused player while it exists and nothing else
    // is playing. (QS-13.)
    property var player: null

    function pick() {
        var ps = (Mpris.players && Mpris.players.values) ? Mpris.players.values : [];
        for (var i = 0; i < ps.length; i++)
            if (ps[i].isPlaying) { player = ps[i]; return; }
        if (player && ps.indexOf(player) >= 0)
            return;
        player = ps.length > 0 ? ps[0] : null;
    }

    Connections {
        target: Mpris.players
        function onValuesChanged() { root.pick() }
    }

    // One Connections per player: valuesChanged only fires on add/remove,
    // so playback-state flips need their own signal to re-pick.
    Instantiator {
        model: Mpris.players
        delegate: Connections {
            required property var modelData
            target: modelData
            function onIsPlayingChanged() { root.pick() }
        }
    }

    Component.onCompleted: pick()

    visible: player !== null
    implicitWidth: visible ? row.implicitWidth : 0
    implicitHeight: Theme.barHeight

    Row {
        id: row
        anchors.verticalCenter: parent.verticalCenter
        spacing: 6

        Text {
            text: root.player && root.player.isPlaying ? "󰏤" : "󰐊"
            color: Theme.magenta
            font.family: Theme.fontFamily
            font.pixelSize: Theme.iconSize
            MouseArea {
                anchors.fill: parent
                onClicked: {
                    if (!root.player) return;
                    root.player.isPlaying ? root.player.pause() : root.player.play();
                }
            }
        }
        Text {
            color: Theme.fg
            font.family: Theme.fontFamily
            font.pixelSize: Theme.fontSize
            elide: Text.ElideRight
            width: Math.min(implicitWidth, 260)
            text: root.player
                  ? (String(root.player.trackTitle || "")
                     + (root.player.trackArtist ? " — " + root.player.trackArtist : ""))
                  : ""
        }
    }

    MouseArea {
        anchors.fill: parent
        acceptedButtons: Qt.NoButton
        onWheel: (w) => {
            if (!root.player) return;
            if (w.angleDelta.y > 0 && root.player.canGoNext) root.player.next();
            else if (w.angleDelta.y < 0 && root.player.canGoPrevious) root.player.previous();
        }
    }
}
