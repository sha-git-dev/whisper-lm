import QtQuick

// One dictation. Click it, or its copy button, to copy the text.
Item {
    id: root
    required property string key
    required property string text
    required property string when
    required property string app
    required property int index
    property bool first: false
    property bool last: false
    property bool chosen: false
    property bool open: false
    readonly property bool over: area.containsMouse || copyBtn.hovered || more.hovered || chosen
    signal copied()

    // Layout: where the text, the time and the copy button go in each design.
    readonly property real side: T.paper ? (Room.narrow ? 0 : 118) : 0            // left column for the time
    readonly property real inX: T.glass ? 20 : T.comic ? 20 : 0
    readonly property real tail: T.comic ? 14 : 0
    readonly property real boxW: T.comic ? Math.min(Room.inner - 6, body.implicitWidth + inX * 2 + 46) : Room.inner
    readonly property real textW: T.comic ? Room.inner - 6 - inX * 2 - 40 : Room.inner - side - inX * 2 - (T.midnight && !Room.narrow ? 128 : 44)

    height: box.height + (T.comic ? 26 + tail : 0)
    Accessible.role: Accessible.ListItem
    Accessible.name: text + ", " + when + ", " + app

    Item {
        id: box
        x: Room.padX
        y: T.comic ? 10 : 0
        width: root.boxW
        height: Math.max(T.paper && !Room.narrow ? 72 : T.midnight && !Room.narrow ? 60 : 0, content.height + (T.midnight ? 26 : T.glass ? 26 : T.comic ? 30 : 34))

        Rectangle {  // Midnight: hover wash and hairline
            visible: T.midnight
            anchors { fill: parent; leftMargin: -12; rightMargin: -12 }
            radius: 10
            color: T.raised
            opacity: root.over ? 1 : 0
            Behavior on opacity { NumberAnimation { duration: T.fast } }
        }
        Rectangle { visible: (T.midnight || T.paper) && !root.first && !(T.midnight && root.over); width: parent.width; height: 1; color: T.line }
        Rectangle {  // Glass: rows joined into one card per day
            visible: T.glass
            anchors.fill: parent
            color: root.over ? T.hover : T.surface
            topLeftRadius: root.first ? 20 : 0
            topRightRadius: topLeftRadius
            bottomLeftRadius: root.last ? 20 : 0
            bottomRightRadius: bottomLeftRadius
            Rectangle { visible: !root.first; x: 20; width: parent.width - 20; height: 1; color: T.line }
        }
        Item {  // Comic: a speech bubble with its tail joined on
            id: bubble
            visible: T.comic
            anchors.fill: parent
            readonly property color tint: T.tint([...root.app].reduce((sum, c) => sum + c.charCodeAt(0), 0))
            Rectangle { x: 4; y: 4; width: parent.width; height: parent.height; radius: 18; color: T.line }
            Rectangle { x: 33; y: parent.height - 6; width: 18; height: 18; rotation: 45; color: T.line }
            Rectangle { id: shape; anchors.fill: parent; radius: 18; color: bubble.tint; border.width: T.stroke; border.color: T.line }
            Rectangle { x: 29; y: parent.height - 10; width: 18; height: 18; rotation: 45; color: bubble.tint; border.width: T.stroke; border.color: T.line }
            Rectangle { x: 22; y: parent.height - 16; width: 32; height: 16 - T.stroke; color: bubble.tint }
        }
        MouseArea {
            id: area
            anchors.fill: parent
            hoverEnabled: true
            onClicked: root.copied()
        }

        Column {
            id: content
            x: root.inX + root.side
            y: T.midnight || T.glass ? 13 : T.comic ? 17 : 16
            width: root.textW
            spacing: 5
            Txt {
                id: body
                role: "read"
                width: parent.width
                text: root.text
                wrapMode: Text.Wrap
                maximumLineCount: root.open ? 10000 : 5
                elide: Text.ElideRight
            }
            Btn {
                id: more
                visible: body.truncated || root.open
                small: true
                kind: "quiet"
                leftPadding: T.comic ? 10 : 0
                text: root.open ? "Show less" : "Show all"
                onClicked: root.open = !root.open
            }
            Txt {
                visible: T.glass || (T.midnight && Room.narrow) || (T.paper && Room.narrow)
                role: "meta"
                text: root.when + " \u00b7 " + root.app
            }
        }
        Column {  // Midnight: time on the right. Paper: time on the left.
            visible: (T.midnight || T.paper) && !Room.narrow
            x: T.paper ? 0 : parent.width - width
            y: T.paper ? 20 : 14
            width: T.paper ? 108 : 112
            opacity: T.midnight && root.over ? 0 : 1
            spacing: 1
            Txt { role: "meta"; text: root.when; width: parent.width; elide: Text.ElideRight; horizontalAlignment: T.paper ? Text.AlignLeft : Text.AlignRight }
            Txt { role: "meta"; text: root.app; width: parent.width; elide: Text.ElideRight; horizontalAlignment: T.paper ? Text.AlignLeft : Text.AlignRight }
        }
        Rectangle {  // Comic: which app it went to, stuck over the bubble's corner
            visible: T.comic
            x: parent.width > 260 ? parent.width - width - 22 : 18
            y: -11
            width: tag.implicitWidth + 18
            height: 23
            radius: 7
            rotation: root.index % 2 ? 1.5 : -1.5
            color: "#FFFFFF"
            border.width: 2
            border.color: T.line
            antialiasing: true
            Txt { id: tag; anchors.centerIn: parent; anchors.verticalCenterOffset: 1; text: root.app + ", " + root.when; font.pixelSize: 13; font.weight: Font.Bold }
        }
        Btn {
            id: copyBtn
            bare: true
            small: true
            text: "Copy"
            glyph: "copy"
            kind: T.comic ? "plain" : "quiet"
            anchors { right: parent.right; rightMargin: T.glass ? 12 : T.comic ? 12 : 0; verticalCenter: parent.verticalCenter }
            opacity: root.over ? 1 : 0
            visible: opacity > 0
            activeFocusOnTab: false
            onClicked: root.copied()
        }
    }
}
