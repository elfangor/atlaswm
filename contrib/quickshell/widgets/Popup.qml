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
    // (atlaswm doesn't unconstrain layer-parented popups, so the client must
    // keep itself on-screen.) Computed imperatively at each open — NOT a
    // binding: mapToItem() is a plain function call QML's dependency tracker
    // doesn't observe, so a binding kept the x captured at first evaluation
    // and reopened the popup at a stale offset after the bar row reflowed
    // (e.g. the media title changed length). (QS-11.)
    function reposition() {
        var win = pop.anchor.window;
        if (!anchorItem || !win) return;
        var gx = anchorItem.mapToItem(win.contentItem, 0, 0).x;
        pop.anchor.rect.x = Math.min(0, win.width - gx - pop.implicitWidth - Theme.pad);
    }

    function toggle() {
        if (!pop.visible) {
            reposition();
            Popups.opening(pop);   // close any other open popup first (QS-12)
        }
        pop.visible = !pop.visible;
    }

    onVisibleChanged: if (!visible) Popups.closed(pop)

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
