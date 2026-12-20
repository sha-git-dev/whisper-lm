import QtQuick
import QtQuick.Effects

// Glass: a floating dock. Pages scroll underneath it.
Item {
    id: root
    property var places: []
    property Item behind: null  // what the dock blurs
    readonly property bool tight: width < 620
    readonly property rect sheet: Qt.rect(0, 0, 0, 0)
    readonly property rect page: Qt.rect(0, 46, width, height - 46)
    readonly property real edge: tight ? 18 : 34
    readonly property real padX: Math.max(edge, (width - 940) / 2)
    readonly property real padTop: 10
    readonly property real padBottom: 112

    Grab { width: parent.width; height: 46 }
    Row {
        x: 18
        y: 13
        spacing: 10
        Mark { size: 21; busy: app.setup.active || meetings.status === "recording" }
        Txt { role: "strong"; text: "WhisperLM"; anchors.verticalCenter: parent.verticalCenter }
    }
    WinButtons { anchors { right: parent.right; rightMargin: 8; top: parent.top; topMargin: 6 } }

    Item {
        id: dock
        readonly property real cell: root.tight ? 68 : 86
        width: cell * root.places.length + 16
        height: 66
        x: Math.round((parent.width - width) / 2)
        y: parent.height - height - 16

        RectangularShadow {
            anchors.fill: parent
            radius: 26
            offset.y: 10
            blur: 34
            spread: -4
            color: "#4D1B3A72"
        }
        ShaderEffectSource {
            id: under
            visible: false
            anchors.fill: parent
            sourceItem: T.glass ? root.behind : null
            sourceRect: Qt.rect(dock.x, dock.y, dock.width, dock.height)
        }
        Rectangle { id: shape; anchors.fill: parent; radius: 26; visible: false; layer.enabled: true }
        MultiEffect {
            anchors.fill: parent
            source: under
            blurEnabled: true
            blur: 1
            blurMax: 40
            saturation: 0.25
            autoPaddingEnabled: false
            maskEnabled: true
            maskSource: shape
        }
        Rectangle {
            anchors.fill: parent
            radius: 26
            color: "#B8FFFFFF"
            border.width: 1
            border.color: "#E6FFFFFF"
        }
        Rectangle {
            id: marker
            x: 8 + dock.cell * Math.max(0, root.places.findIndex(p => p.id === app.page))
            y: 7
            width: dock.cell
            height: 52
            radius: 20
            color: T.accentSoft
            Behavior on x { Ease { pop: true; duration: T.base * 1.3 } }
        }
        Repeater {
            model: root.places
            Item {
                id: cell
                required property var modelData
                required property int index
                readonly property bool here: app.page === modelData.id
                x: 8 + index * dock.cell
                y: 7
                width: dock.cell
                height: 52
                Accessible.role: Accessible.PageTab
                Accessible.name: modelData.label
                Accessible.selected: here
                Column {
                    anchors.centerIn: parent
                    spacing: 4
                    scale: area.pressed ? 0.94 : area.containsMouse && !cell.here ? 1.05 : 1
                    Behavior on scale { Ease { duration: T.fast } }
                    Icon {
                        name: cell.modelData.icon
                        size: 20
                        color: cell.here ? T.accentText : T.text
                        anchors.horizontalCenter: parent.horizontalCenter
                    }
                    Txt {
                        text: cell.modelData.label
                        font.pixelSize: root.tight ? 11 : 12
                        font.weight: Font.DemiBold
                        color: cell.here ? T.accentText : T.muted
                        anchors.horizontalCenter: parent.horizontalCenter
                    }
                }
                Rectangle {
                    visible: cell.modelData.id === "meetings" && meetings.status === "recording"
                    width: 8
                    height: 8
                    radius: 4
                    color: "#E5344A"
                    x: parent.width / 2 + 11
                    y: 6
                }
                MouseArea { id: area; anchors.fill: parent; hoverEnabled: true; onClicked: app.goTo(cell.modelData.id) }
            }
        }
    }
}
