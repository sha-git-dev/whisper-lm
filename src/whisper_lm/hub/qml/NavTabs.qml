import QtQuick

// Comic: folder tabs joined to a big outlined page.
Item {
    id: root
    property var places: []
    readonly property bool tight: width < 700
    readonly property real tabsY: 58
    readonly property rect sheet: Qt.rect(14, 98, width - 14 - 20, height - 98 - 20)
    readonly property rect page: Qt.rect(sheet.x + 3, sheet.y + 3, sheet.width - 6, sheet.height - 6)
    readonly property real edge: tight ? 18 : 32
    readonly property real padX: Math.max(edge, (page.width - 980) / 2)
    readonly property real padTop: 24
    readonly property real padBottom: 34

    Grab { width: parent.width; height: 98 }
    Row {
        x: 18
        y: 12
        spacing: 10
        Mark { size: 26; sparkColor: T.accent; busy: app.setup.active || meetings.status === "recording"; anchors.verticalCenter: parent.verticalCenter }
        Txt {
            text: "WhisperLM"
            role: "strong"
            font.pixelSize: 25
            font.weight: Font.ExtraBold
            font.letterSpacing: -0.6
            anchors.verticalCenter: parent.verticalCenter
            anchors.verticalCenterOffset: 1
        }
    }
    WinButtons { anchors { right: parent.right; rightMargin: 18; top: parent.top; topMargin: 11 } }

    Row {
        x: 30
        y: root.tabsY
        spacing: root.tight ? 4 : 6
        Repeater {
            model: root.places
            Item {
                id: tab
                required property var modelData
                required property int index
                readonly property bool here: app.page === modelData.id
                readonly property bool named: here || !root.tight
                width: named ? label.implicitWidth + 58 : 50
                height: 43
                z: here ? 2 : 0
                Accessible.role: Accessible.PageTab
                Accessible.name: modelData.label
                Accessible.selected: here
                Item {
                    anchors.fill: parent
                    clip: true
                    Rectangle {
                        y: tab.here ? 0 : area.containsMouse ? 3 : 7
                        width: parent.width
                        height: 80
                        radius: 14
                        color: tab.here ? "#FFFFFF" : T.tint(tab.index)
                        border.width: T.stroke
                        border.color: T.line
                        Behavior on y { Ease { pop: true; duration: T.base } }
                        Row {
                            x: 15
                            y: 9
                            spacing: 7
                            Icon { name: tab.modelData.icon; size: 18; color: T.text; anchors.verticalCenter: parent.verticalCenter }
                            Txt {
                                id: label
                                visible: tab.named
                                role: "strong"
                                text: tab.modelData.label
                                font.weight: Font.Bold
                                font.pixelSize: 16
                                anchors.verticalCenter: parent.verticalCenter
                                anchors.verticalCenterOffset: 1
                            }
                        }
                    }
                }
                Rectangle {  // keeps the page's top edge dark under the tabs at the back
                    visible: !tab.here
                    y: 40
                    width: parent.width
                    height: T.stroke
                    color: T.line
                }
                Rectangle {
                    visible: tab.modelData.id === "meetings" && meetings.status === "recording"
                    x: parent.width - 18
                    y: 8
                    width: 12
                    height: 12
                    radius: 6
                    color: T.accent
                    border.width: 2
                    border.color: T.line
                }
                MouseArea {
                    id: area
                    anchors.fill: parent
                    hoverEnabled: true
                    onClicked: app.goTo(tab.modelData.id)
                    onContainsMouseChanged: !tab.named && containsMouse ? Bus.tipOn(tab, tab.modelData.label) : Bus.tipOff(tab)
                }
            }
        }
    }
}
