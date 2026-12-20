import QtQuick
import QtQuick.Templates as C

// A long list that only builds the rows on screen.
ListView {
    id: root
    boundsBehavior: Flickable.StopAtBounds
    acceptedButtons: Qt.NoButton
    pixelAligned: true
    cacheBuffer: 500
    reuseItems: false
    Wheel { view: root }

    // A header that grows or shrinks (another design, a progress bar) pushes the list up or down. Stay at
    // the top if that is where the reader was.
    property bool atTop: true
    onContentYChanged: atTop = contentY - originY < 2
    onOriginYChanged: Qt.callLater(settle)
    function settle() { if (atTop) positionViewAtBeginning() }
    Connections {
        target: T
        function onNameChanged() { root.atTop = true; Qt.callLater(root.settle) }
    }
    C.ScrollBar.vertical: Slim { }
}
