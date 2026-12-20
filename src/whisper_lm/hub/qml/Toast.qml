import QtQuick

// One line at the bottom that says what just happened, with Undo when there is something to undo.
Item {
    id: root
    property string text
    property bool undo: false
    property bool shown: false

    function say(message, canUndo) {
        text = message
        undo = canUndo
        shown = true
        hide.interval = canUndo ? 7000 : 2200
        hide.restart()
    }

    width: Math.min(body.implicitWidth, parent.width - 32)
    height: body.implicitHeight
    x: Math.round((parent.width - width) / 2)
    y: parent.height - height - Room.toastLift + (shown ? 0 : 14)
    opacity: shown ? 1 : 0
    visible: opacity > 0
    Accessible.role: Accessible.AlertMessage
    Accessible.name: text
    Behavior on y { Ease { pop: true; duration: T.base } }
    Behavior on opacity { NumberAnimation { duration: T.fast } }
    Timer { id: hide; onTriggered: over.hovered ? restart() : root.shown = false }
    HoverHandler { id: over }

    Plate {
        anchors.fill: parent
        radius: T.paper ? 0 : T.comic ? 14 : height / 2
        fill: T.comic ? "#FFFFFF" : T.paper ? T.text : T.midnight ? "#F3F3F7" : "#12203C"
        line: T.comic ? T.stroke : 0
        RectLift { visible: !T.comic && !T.paper; radius: parent.radius }
    }
    Row {
        id: body
        readonly property color ink: T.comic ? T.text : T.midnight ? "#0B0B0F" : "#FFFFFF"
        anchors.centerIn: parent
        leftPadding: 18
        rightPadding: root.undo ? 7 : 18
        topPadding: root.undo ? 6 : 10
        bottomPadding: topPadding
        spacing: 12
        Txt {
            role: "strong"
            text: root.text
            color: body.ink
            width: Math.min(implicitWidth, root.parent.width - (root.undo ? 160 : 80))
            elide: Text.ElideMiddle
            anchors.verticalCenter: parent.verticalCenter
        }
        Item {
            visible: root.undo
            width: undoText.implicitWidth + 26
            height: 30
            Accessible.role: Accessible.Button
            Accessible.name: "Undo"
            Rectangle { anchors.fill: parent; radius: T.paper ? 0 : 15; color: body.ink; opacity: undoArea.containsMouse ? 0.22 : 0.12 }
            Txt { id: undoText; anchors.centerIn: parent; role: "strong"; text: "Undo"; color: body.ink; font.weight: Font.DemiBold }
            MouseArea { id: undoArea; anchors.fill: parent; hoverEnabled: true; onClicked: { root.shown = false; words.undo() } }
        }
    }
}
