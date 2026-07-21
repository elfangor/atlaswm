import QtQuick
import Quickshell
import ".."

// Shared popup chrome: a small Tokyo Night panel that drops below the bar,
// anchored to the widget that owns it. Toggle with toggle().
PopupWindow {
    id: pop
    property Item anchorItem: null
    default property alias contentData: inner.data

    implicitWidth: inner.childrenRect.width + 2 * Theme.pad
    implicitHeight: inner.childrenRect.height + 2 * Theme.pad
    visible: false
    color: "transparent"

    anchor.item: anchorItem
    anchor.rect.y: Theme.barHeight
    // Clamp to the screen's right edge: rect.x is relative to the anchor
    // item, so shift left when the popup would overflow the bar window.
    // (atlaswm doesn't unconstrain layer-parented popups, so the client
    // must keep itself on-screen. anchor.window is set from anchor.item.)
    anchor.rect.x: {
        var win = pop.anchor.window;
        if (!anchorItem || !win) return 0;
        var gx = anchorItem.mapToItem(win.contentItem, 0, 0).x;
        return Math.min(0, win.width - gx - pop.implicitWidth - Theme.pad);
    }

    function toggle() { pop.visible = !pop.visible }

    Rectangle {
        anchors.fill: parent
        color: Theme.bgHighlight
        radius: Theme.radius
        border.color: Theme.dim
        border.width: 1

        Item {
            id: inner
            anchors.fill: parent
            anchors.margins: Theme.pad
        }
    }
}
