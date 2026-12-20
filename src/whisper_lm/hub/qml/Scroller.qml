import QtQuick
import QtQuick.Templates as C

// A page that scrolls. Put one Column inside.
Flickable {
    id: root
    boundsBehavior: Flickable.StopAtBounds
    acceptedButtons: Qt.NoButton  // dragging with the mouse selects text instead
    contentWidth: width
    flickableDirection: Flickable.VerticalFlick
    pixelAligned: true
    Wheel { view: root }
    C.ScrollBar.vertical: Slim { }
}
