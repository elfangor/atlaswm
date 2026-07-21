import QtQuick
import Quickshell.Services.Mpris
import ".."

// Now-playing (Mpris): click glyph = play/pause, scroll = next/prev track.
// Hidden when no player is present.
Item {
    id: root

    readonly property var player: {
        var ps = (Mpris.players && Mpris.players.values) ? Mpris.players.values : [];
        for (var i = 0; i < ps.length; i++)
            if (ps[i].isPlaying) return ps[i];
        return ps.length > 0 ? ps[0] : null;
    }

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
