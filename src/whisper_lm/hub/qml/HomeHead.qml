import QtQuick

// The top of Home: how to dictate, and how much you have said. Each design lays it out its own way.
Item {
    id: root
    readonly property bool some: history.total > 0
    height: body.height
    implicitHeight: height

    function count(n) { return n.toLocaleString(Qt.locale("en_US"), "f", 0) }
    function many(n, one) { return n === 1 ? one : one + "s" }

    Loader {
        id: body
        width: parent.width
        sourceComponent: T.glass ? cards : T.comic ? panel : T.paper ? headline : strip
    }

    component HowTo: Flow {  // "Hold Ctrl + Win and talk", with the keys drawn as keys
        property real size: T.m.titlePx
        property string role: "title"
        property real line: size * 1.25
        spacing: size * 0.36
        Txt { role: parent.role; text: "Hold"; font.pixelSize: parent.size; height: parent.line; verticalAlignment: Text.AlignVCenter }
        Item { width: caps.width; height: parent.line; KeyCaps { id: caps; keys: app.holdKeys; size: parent.parent.size * 0.62; anchors.verticalCenter: parent.verticalCenter } }
        Txt { role: parent.role; text: "and talk"; font.pixelSize: parent.size; height: parent.line; verticalAlignment: Text.AlignVCenter }
    }
    readonly property string tapLine: "Double-tap to keep listening, tap once more to stop."

    Component {
        id: strip
        Column {
            spacing: 8
            HowTo { width: parent.width }
            Txt { text: root.tapLine; quiet: true; width: parent.width; wrapMode: Text.WordWrap }
            Item { width: 1; height: 8; visible: root.some }
            Rectangle {
                visible: root.some
                width: parent.width
                height: wide ? 92 : 156
                readonly property bool wide: width > 620
                radius: T.cardRadius
                color: T.ground
                border.width: 1
                border.color: T.line
                Row {
                    id: numbers
                    x: 22
                    y: parent.wide ? (parent.height - height) / 2 : 18
                    spacing: parent.width < 420 ? 20 : 32
                    Repeater {
                        model: [[history.words, "word"], [history.total, "dictation"], [history.days, "day"]]
                        Column {
                            required property var modelData
                            spacing: 2
                            Txt { text: root.count(modelData[0]); font.pixelSize: 22; font.weight: Font.DemiBold; font.letterSpacing: -0.5 }
                            Txt { role: "meta"; text: root.many(modelData[0], modelData[1]) }
                        }
                    }
                }
                Days {
                    days: history.activity
                    labels: false
                    height: parent.wide ? 52 : 50
                    x: parent.wide ? Math.max(numbers.width + 60, parent.width - 22 - 420) : 22
                    width: parent.width - x - 22
                    y: parent.wide ? (parent.height - height) / 2 : parent.height - height - 18
                }
            }
        }
    }

    Component {
        id: cards
        Column {
            spacing: 14
            HowTo { width: parent.width }
            Txt { text: root.tapLine; quiet: true; width: parent.width; wrapMode: Text.WordWrap }
            Item { width: 1; height: 4; visible: root.some }
            Item {
                visible: root.some
                width: parent.width
                readonly property bool wide: width > 620
                height: wide ? 176 : 176 + 14 + 96
                Plate {
                    id: big
                    width: parent.wide ? parent.width - 14 - 200 : parent.width
                    height: 176
                    radius: 26
                    fill: T.raised
                    lineColor: "#B3FFFFFF"
                    Txt { id: total; x: 24; y: 14; text: root.count(history.words); font.pixelSize: 50; font.weight: Font.Bold; font.letterSpacing: -1.8 }
                    Txt { x: 25; y: 74; text: root.many(history.words, "word") + (history.since ? " since " + history.since : ""); quiet: true }
                    Days { days: history.activity; labels: false; x: 24; width: parent.width - 48; y: 108; height: 48 }
                }
                Repeater {
                    model: [[history.total, "dictation"], [history.days, history.days === 1 ? "day used" : "days used"]]
                    Plate {
                        required property var modelData
                        required property int index
                        readonly property bool side: parent.wide
                        x: side ? parent.width - width : index * (width + 14)
                        y: side ? index * (height + 14) : 190
                        width: side ? 200 : (parent.width - 14) / 2
                        height: side ? 81 : 96
                        radius: 22
                        fill: T.raised
                        lineColor: "#B3FFFFFF"
                        Txt { x: 20; y: parent.side ? 12 : 18; text: root.count(modelData[0]); font.pixelSize: 25; font.weight: Font.Bold; font.letterSpacing: -0.6 }
                        Txt { x: 20; y: parent.side ? 45 : 52; role: "meta"; text: index ? modelData[1] : root.many(modelData[0], modelData[1]) }
                    }
                }
            }
        }
    }

    Component {
        id: panel
        Item {
            height: left.height + (root.some ? daysBox.height + 26 : 0)
            readonly property bool wide: width > 660
            Column {
                id: left
                width: parent.width - (parent.wide && root.some ? 236 : 0)
                spacing: 4
                HowTo { width: parent.width; spacing: 12 }
                Txt { text: root.tapLine; quiet: true; width: parent.width; wrapMode: Text.WordWrap; font.weight: Font.DemiBold }
            }
            Item {
                id: daysBox
                visible: root.some
                y: left.height + 16
                width: left.width
                height: 92
                Days { anchors.fill: parent; days: history.activity; visible: parent.width > 300 }
            }
            Item {  // the running total, shouted
                visible: parent.wide && root.some
                anchors.right: parent.right
                y: -6
                width: 218
                height: 178
                rotation: 5
                Image {
                    anchors.fill: parent
                    sourceSize: Qt.size(width * Screen.devicePixelRatio, height * Screen.devicePixelRatio)
                    source: "image://art/burst/" + T.hex(T.accent) + "/" + T.hex(T.line)
                }
                Column {
                    anchors.centerIn: parent
                    anchors.verticalCenterOffset: 3
                    spacing: -10
                    Txt { text: root.count(history.words); font.pixelSize: 36; font.weight: Font.ExtraBold; font.letterSpacing: -1; anchors.horizontalCenter: parent.horizontalCenter }
                    Txt { text: root.many(history.words, "word") + "!"; font.pixelSize: 21; font.weight: Font.Bold; anchors.horizontalCenter: parent.horizontalCenter }
                }
            }
        }
    }

    Component {
        id: headline
        Column {
            spacing: 16
            Txt {
                role: "title"
                width: parent.width
                wrapMode: Text.WordWrap
                text: root.some ? "You\u2019ve said " + root.count(history.words) + " " + root.many(history.words, "word") + (history.since ? " since " + history.since : "") + "." : "Nothing said yet."
                font.pixelSize: parent.width < 560 ? 36 : 50
            }
            Flow {
                width: parent.width
                spacing: 8
                Txt { role: "read"; height: 26; verticalAlignment: Text.AlignVCenter; width: Math.min(implicitWidth, parent.width); wrapMode: Text.WordWrap; visible: root.some; text: root.count(history.total) + " " + root.many(history.total, "dictation") + " on " + history.days + " " + root.many(history.days, "day") + "." }
                HowTo { size: 18; role: "read"; line: 26 }
                Txt { role: "read"; height: 26; verticalAlignment: Text.AlignVCenter; visible: root.some; text: "to add to them." }
            }
            Item { width: 1; height: 2; visible: root.some }
            Days { visible: root.some; width: parent.width; height: 78; days: history.activity; ink: T.text }
        }
    }
}
