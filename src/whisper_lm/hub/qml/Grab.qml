import QtQuick

// Empty parts of the top edge move the window, the way a title bar would.
MouseArea {
    property point from
    acceptedButtons: Qt.LeftButton
    onPressed: mouse => from = Qt.point(mouse.x, mouse.y)
    onPositionChanged: mouse => {
        if (pressed && Math.abs(mouse.x - from.x) + Math.abs(mouse.y - from.y) > 4)
            Window.window.startSystemMove()
    }
    onDoubleClicked: Window.window.visibility === Window.Maximized ? Window.window.showNormal() : Window.window.showMaximized()
}
