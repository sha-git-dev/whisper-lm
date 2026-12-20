import QtQuick

// A few choices side by side; the mark slides to the chosen one.
Item {
    id: root
    property var options: []  // [{value, label}]
    property string value
    signal picked(string value)

    readonly property int at: Math.max(0, options.findIndex(o => o.value === value))
    readonly property Item spot: rep.count > at ? rep.itemAt(at) : null
    property bool settled: false

    implicitWidth: row.implicitWidth + (T.midnight || T.glass ? 6 : 0)
    implicitHeight: T.comic ? 40 : T.glass ? 38 : 34
    Accessible.role: Accessible.PageTabList
    Component.onCompleted: Qt.callLater(() => settled = true)

    Rectangle {  // track
        anchors.fill: parent
        visible: T.midnight || T.glass
        radius: T.glass ? height / 2 : T.controlRadius + 1
        color: T.midnight ? T.ground : "#1F365F99"
        border.width: T.midnight ? 1 : 0
        border.color: T.line
    }
    Rectangle {  // the chosen one
        visible: !T.comic
        x: row.x + (root.spot ? root.spot.x : 0)
        y: T.paper ? parent.height - 4 : 3
        width: root.spot ? root.spot.width : 0
        height: T.paper ? 3 : parent.height - 6
        radius: T.paper ? 0 : T.glass ? height / 2 : T.controlRadius - 2
        color: T.paper ? T.accent : T.glass ? "#FFFFFF" : T.hover
        Behavior on x { enabled: root.settled; Ease { pop: true; duration: T.base } }
        Behavior on width { enabled: root.settled; Ease { duration: T.base } }
    }
    Row {
        id: row
        x: T.midnight || T.glass ? 3 : 0
        anchors.verticalCenter: parent.verticalCenter
        spacing: T.comic ? 7 : T.paper ? 6 : 0
        Repeater {
            id: rep
            model: root.options
            Item {
                id: cell
                required property var modelData
                required property int index
                readonly property bool here: index === root.at
                width: label.implicitWidth + (T.paper ? 14 : T.comic ? 24 : 26)
                height: root.height - (T.midnight || T.glass ? 6 : T.comic ? 3 : 0)
                activeFocusOnTab: true
                Accessible.role: Accessible.PageTab
                Accessible.name: modelData.label
                Accessible.selected: here
                Keys.onSpacePressed: root.picked(modelData.value)
                Keys.onReturnPressed: root.picked(modelData.value)
                Keys.onLeftPressed: if (index > 0) { root.picked(root.options[index - 1].value); rep.itemAt(index - 1).forceActiveFocus(Qt.TabFocusReason) }
                Keys.onRightPressed: if (index < root.options.length - 1) { root.picked(root.options[index + 1].value); rep.itemAt(index + 1).forceActiveFocus(Qt.TabFocusReason) }
                Plate {
                    anchors.fill: parent
                    visible: T.comic
                    radius: 11
                    lift: cell.here || area.pressed ? 0 : 0.6
                    fill: cell.here ? T.text : area.containsMouse ? T.hover : "#FFFFFF"
                    transform: Translate { x: cell.here || area.pressed ? 2.4 : 0; y: x }
                }
                Txt {
                    id: label
                    anchors.centerIn: parent
                    anchors.verticalCenterOffset: T.comic ? (cell.here || area.pressed ? 3.4 : 1) : 0
                    anchors.horizontalCenterOffset: T.comic && (cell.here || area.pressed) ? 2.4 : 0
                    text: cell.modelData.label
                    font.family: T.paper ? T.readingFont : T.uiFont
                    font.pixelSize: T.paper ? 16 : T.m.bodyPx - (T.comic ? 1 : 1)
                    font.weight: T.comic ? Font.Bold : T.glass ? Font.DemiBold : cell.here && T.paper ? Font.DemiBold : Font.Medium
                    color: T.comic && cell.here ? "#FFFFFF" : cell.here || area.containsMouse ? T.text : T.muted
                }
                Ring { shown: cell.activeFocus; anchors.margins: 0; radius: T.paper ? 0 : T.controlRadius }
                MouseArea { id: area; anchors.fill: parent; hoverEnabled: true; onClicked: root.picked(cell.modelData.value) }
            }
        }
    }
}
