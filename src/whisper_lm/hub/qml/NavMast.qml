import QtQuick

// Paper: a newspaper's masthead with the sections as a line of text.
Item {
    id: root
    property var places: []
    readonly property bool tight: width < 700
    readonly property rect sheet: Qt.rect(0, 0, 0, 0)
    readonly property rect page: Qt.rect(0, 112, width, height - 112)
    readonly property real edge: tight ? 22 : 48
    readonly property real padX: Math.max(edge, (width - 980) / 2)
    readonly property real padTop: tight ? 22 : 32
    readonly property real padBottom: 48

    Grab { width: parent.width; height: 70 }
    Txt {
        visible: root.width > 820
        role: "meta"
        x: 24
        y: 26
        text: Qt.formatDate(new Date(), "dddd d MMMM yyyy")
    }
    Txt {
        id: plate
        role: "title"
        text: "WhisperLM"
        font.pixelSize: root.tight ? 30 : 40
        font.weight: Font.Medium
        x: root.width > 620 ? Math.round((parent.width - width) / 2) : root.padX
        y: root.tight ? 17 : 11
    }
    WinButtons { anchors { right: parent.right; rightMargin: 6; top: parent.top; topMargin: 6 } }

    Rectangle { x: root.padX; y: 68; width: parent.width - root.padX * 2; height: 2; color: T.text }
    Rectangle { x: root.padX; y: 110; width: parent.width - root.padX * 2; height: 1; color: T.text }
    Row {
        id: links
        y: 70
        x: root.width > 620 ? Math.round((parent.width - width) / 2) : root.padX - 10
        Repeater {
            model: root.places
            Item {
                id: link
                required property var modelData
                required property int index
                readonly property bool here: app.page === modelData.id
                width: word.implicitWidth + (root.width < 560 ? 18 : root.tight ? 24 : 40)
                height: 40
                Accessible.role: Accessible.PageTab
                Accessible.name: modelData.label
                Accessible.selected: here
                Txt {
                    id: word
                    anchors.centerIn: parent
                    text: link.modelData.label
                    font.family: T.readingFont
                    font.pixelSize: root.width < 560 ? 16 : 17
                    font.weight: link.here ? Font.DemiBold : Font.Normal
                    color: link.here || area.containsMouse ? T.text : T.muted
                }
                Rectangle {
                    visible: link.here || area.containsMouse
                    x: word.x
                    y: parent.height - 2
                    width: word.width
                    height: 3
                    color: link.here ? T.accent : T.controlLine
                }
                Rectangle {
                    visible: link.modelData.id === "meetings" && meetings.status === "recording"
                    x: word.x + word.width + 4
                    y: 13
                    width: 6
                    height: 6
                    radius: 3
                    color: T.accent
                }
                MouseArea { id: area; anchors.fill: parent; hoverEnabled: true; onClicked: app.goTo(link.modelData.id) }
            }
        }
    }
}
