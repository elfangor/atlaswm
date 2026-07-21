import QtQuick
import Quickshell.Services.SystemTray
import Quickshell.Widgets
import ".."

// StatusNotifierItem tray. Left-click activates the app. (Right-click
// context menus need a QsMenu tree walker — deferred; activate covers
// the common click-to-open case.)
Row {
    id: root
    spacing: 8

    Repeater {
        model: SystemTray.items && SystemTray.items.values ? SystemTray.items.values : []

        IconImage {
            required property var modelData
            implicitSize: Theme.iconSize
            anchors.verticalCenter: parent.verticalCenter
            source: modelData.icon

            MouseArea {
                anchors.fill: parent
                acceptedButtons: Qt.LeftButton | Qt.MiddleButton
                onClicked: (m) => {
                    if (m.button === Qt.LeftButton) modelData.activate();
                    else modelData.secondaryActivate();
                }
            }
        }
    }
}
