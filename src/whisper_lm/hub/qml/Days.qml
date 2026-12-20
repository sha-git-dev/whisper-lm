import QtQuick

// Words per day for the last 30 days. Point at a day for its number.
Item {
    id: root
    property var days: []
    property color ink: T.accent
    property bool labels: true
    readonly property real slot: width / Math.max(1, days.length)
    readonly property real base: height - (labels ? 20 : 0)

    Accessible.role: Accessible.Chart
    Accessible.name: "Words per day, last 30 days. " + days.filter(d => d.words > 0).map(d => d.day + ": " + d.words).join(", ")

    Repeater {
        model: root.days
        Item {
            id: day
            required property var modelData
            required property int index
            x: index * root.slot
            width: root.slot
            height: root.base
            Rectangle {
                readonly property real thick: Math.min(T.paper ? 4 : 18, root.slot - Math.max(2, root.slot * 0.28))
                width: Math.max(2, thick)
                height: day.modelData.words > 0 ? Math.max(4, (parent.height - 2) * day.modelData.share) : 2
                x: (parent.width - width) / 2
                y: parent.height - height
                topLeftRadius: T.paper ? 0 : Math.min(4, width / 2)
                topRightRadius: topLeftRadius
                color: day.modelData.words > 0 ? (spot.containsMouse ? T.text : root.ink) : T.fade(T.muted, 0.4)
                antialiasing: true
            }
            MouseArea {
                id: spot
                anchors.fill: parent
                hoverEnabled: true
                acceptedButtons: Qt.NoButton
                onContainsMouseChanged: containsMouse ? Bus.tipOn(day, day.modelData.day + ": " + day.modelData.words.toLocaleString(Qt.locale("en_US"), "f", 0) + (day.modelData.words === 1 ? " word" : " words")) : Bus.tipOff(day)
            }
        }
    }
    Rectangle { y: root.base; width: parent.width; height: T.comic ? 2 : 1; color: T.comic ? T.line : T.paper ? T.text : T.line }
    Txt { visible: root.labels; role: "meta"; font.pixelSize: 12; text: root.days.length ? root.days[0].day : ""; anchors { left: parent.left; bottom: parent.bottom } }
    Txt { visible: root.labels; role: "meta"; font.pixelSize: 12; text: "Today"; anchors { right: parent.right; bottom: parent.bottom } }
}
