import QtQuick

// Midnight: a quiet sidebar, icons only when there is no room. The page sits on a raised sheet.
Item {
    id: root
    property var places: []
    readonly property bool rail: width < 780
    readonly property real bar: rail ? 60 : 206
    readonly property rect sheet: Qt.rect(bar, 44, width - bar - 8, height - 52)
    readonly property rect page: sheet
    readonly property real edge: width < 640 ? 18 : 30
    readonly property real padX: Math.max(edge, (sheet.width - 940) / 2)
    readonly property real padTop: 26
    readonly property real padBottom: 28

    Grab { width: parent.width; height: 44 }
    Grab { width: root.bar; height: parent.height }

    Row {
        x: 19
        y: 13
        spacing: 11
        Mark { size: 21; busy: app.setup.active || meetings.status === "recording" }
        Txt {
            visible: !root.rail
            role: "strong"
            text: "WhisperLM"
            font.weight: Font.DemiBold
            anchors.verticalCenter: parent.verticalCenter
        }
    }
    WinButtons { anchors { right: parent.right; rightMargin: 8; top: parent.top; topMargin: 5 } }

    Rectangle {  // slides to the open page
        id: marker
        readonly property Item spot: rep.count ? rep.itemAt(Math.max(0, root.places.findIndex(p => p.id === app.page))) : null
        x: 10
        y: spot ? spot.y : 0
        width: root.bar - 20
        height: 36
        radius: 8
        color: T.raised
        border.width: 1
        border.color: T.line
        Behavior on y { Ease { duration: T.base } }
    }
    Repeater {
        id: rep
        model: root.places
        Item {
            id: cell
            required property var modelData
            required property int index
            readonly property bool here: app.page === modelData.id
            readonly property bool low: index > 2  // Settings and About sit at the bottom
            x: 10
            y: low ? root.height - (root.rail ? 52 : 112) - (root.places.length - 1 - index) * 38 - 8 : 58 + index * 38
            width: root.bar - 20
            height: 36
            Accessible.role: Accessible.PageTab
            Accessible.name: modelData.label
            Accessible.selected: here
            Rectangle {
                anchors.fill: parent
                radius: 8
                color: T.surface
                visible: hover.containsMouse && !cell.here
            }
            Icon {
                x: root.rail ? (parent.width - width) / 2 : 12
                anchors.verticalCenter: parent.verticalCenter
                name: cell.modelData.icon
                size: 17
                color: cell.here || hover.containsMouse ? T.text : T.muted
            }
            Txt {
                x: 40
                visible: !root.rail
                anchors.verticalCenter: parent.verticalCenter
                text: cell.modelData.label
                font.weight: Font.Medium
                color: cell.here || hover.containsMouse ? T.text : T.muted
            }
            Rectangle {  // a recording is running
                visible: cell.modelData.id === "meetings" && meetings.status === "recording"
                width: 7
                height: 7
                radius: 4
                color: T.bad
                anchors { right: parent.right; rightMargin: root.rail ? 7 : 12; verticalCenter: parent.verticalCenter; verticalCenterOffset: root.rail ? -9 : 0 }
            }
            MouseArea {
                id: hover
                anchors.fill: parent
                hoverEnabled: true
                onClicked: app.goTo(cell.modelData.id)
                onContainsMouseChanged: root.rail && containsMouse ? Bus.tipOn(cell, cell.modelData.label) : Bus.tipOff(cell)
            }
        }
    }
    Column {
        visible: !root.rail
        x: 22
        width: root.bar - 34
        anchors { bottom: parent.bottom; bottomMargin: 20 }
        spacing: 9
        Rectangle { width: root.bar - 44; height: 1; color: T.line }
        Row {
            spacing: 8
            Txt { role: "meta"; text: "Hold"; anchors.verticalCenter: parent.verticalCenter }
            KeyCaps { keys: app.holdKeys; size: 11; anchors.verticalCenter: parent.verticalCenter }
        }
        Txt { role: "meta"; text: app.status; width: parent.width; elide: Text.ElideRight; font.pixelSize: 12 }
    }
}
