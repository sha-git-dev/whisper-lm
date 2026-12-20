import QtQuick
import QtQuick.Templates as C

// Scroll bar: thin until the pointer is on it.
C.ScrollBar {
    id: root
    implicitWidth: 12
    minimumSize: 0.08
    padding: 3
    topPadding: T.sheetRadius > 0 ? 10 : 3
    bottomPadding: topPadding
    visible: size < 1
    contentItem: Item {
        implicitWidth: 6
        Rectangle {
            width: root.hovered || root.pressed ? 6 : 4
            height: parent.height
            anchors.right: parent.right
            radius: T.paper ? 0 : 3
            color: T.comic ? T.text : T.muted
            opacity: root.pressed ? 0.9 : root.hovered ? 0.7 : root.active ? 0.5 : 0.28
            Behavior on opacity { NumberAnimation { duration: T.fast } }
            Behavior on width { NumberAnimation { duration: T.fast } }
        }
    }
}
