pragma Singleton

// Popup coordinator: at most ONE bar popup open at a time. atlaswm doesn't
// grab/auto-dismiss layer-parented popups, so without this two widgets'
// popups can sit open on top of each other (QS-12). Click-outside/Escape
// dismissal needs compositor-side popup-grab support (repo issue #40) and
// stays open in the tracker.
import QtQuick

QtObject {
    property var current: null

    // Called by a Popup before it shows itself.
    function opening(p) {
        if (current && current !== p)
            current.visible = false;
        current = p;
    }

    // Called by a Popup when it hides.
    function closed(p) {
        if (current === p)
            current = null;
    }
}
