import QtQuick

// A shortcut drawn as keys.
Row {
    id: root
    property var keys: []
    property real size: 13
    spacing: size * 0.4
    Accessible.role: Accessible.StaticText
    Accessible.name: keys.join(" + ")

    Repeater {
        model: root.keys
        Item {
            id: cap
            required property string modelData
            width: Math.max(height, label.implicitWidth + root.size * 1.1)
            height: root.size * 1.9
            Rectangle {  // the side of the key
                anchors.fill: parent
                anchors.topMargin: T.comic ? 3 : 2
                anchors.bottomMargin: T.comic ? -3 : -1.5
                radius: face.radius
                color: T.comic ? T.text : T.paper ? T.text : T.controlLine
            }
            Rectangle {
                id: face
                anchors.fill: parent
                radius: T.paper ? 2 : Math.min(root.size * 0.5, T.controlRadius)
                color: T.midnight ? T.raised : T.paper ? T.surface : "#FFFFFF"
                border.width: T.stroke
                border.color: T.controlLine
            }
            Txt {
                id: label
                anchors.centerIn: parent
                role: "strong"
                text: cap.modelData
                font.family: T.uiFont
                font.pixelSize: root.size
            }
        }
    }
}
