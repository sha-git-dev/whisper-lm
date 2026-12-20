import QtQuick

// Setup progress and "an update is ready", above everything else on Home.
Column {
    id: root
    spacing: 12
    visible: app.setup.active || options.updateBanner

    Plate {
        id: setup
        visible: app.setup.active
        width: parent.width
        height: setupBody.implicitHeight + 32
        fill: app.setup.failed ? T.badSoft : T.paper ? T.raised : T.glass ? T.raised : T.accentSoft
        shadowed: !T.midnight
        Column {
            id: setupBody
            anchors { left: parent.left; right: parent.right; margins: 18; verticalCenter: parent.verticalCenter }
            spacing: 10
            Item {
                width: parent.width
                height: setupText.implicitHeight
                Txt { id: setupText; role: "strong"; text: app.setup.text; width: parent.width - 60; wrapMode: Text.WordWrap }
                Txt { role: "strong"; visible: app.setup.percent > 0 && !app.setup.failed; text: app.setup.percent + "%"; anchors.right: parent.right }
            }
            Rectangle {
                visible: !app.setup.failed
                width: parent.width
                height: T.comic ? 12 : 6
                radius: T.paper ? 0 : height / 2
                color: T.midnight ? T.ground : T.comic ? "#FFFFFF" : T.fade(T.muted, 0.25)
                border.width: T.comic ? 2 : 0
                border.color: T.line
                Rectangle {
                    width: Math.max(parent.height, parent.width * app.setup.percent / 100)
                    height: parent.height
                    radius: parent.radius
                    color: T.accent
                    border.width: parent.border.width
                    border.color: T.line
                    Behavior on width { Ease { duration: T.base } }
                }
            }
        }
    }
    Plate {
        visible: options.updateBanner
        width: parent.width
        height: Math.max(updateText.implicitHeight, updateRow.height) + 24
        fill: T.paper ? T.raised : T.glass ? T.raised : T.accentSoft
        shadowed: !T.midnight
        Txt {
            id: updateText
            role: "strong"
            text: "Version " + options.newVersion + " of WhisperLM is ready"
            wrapMode: Text.WordWrap
            anchors { left: parent.left; leftMargin: 18; right: updateRow.left; rightMargin: 12; verticalCenter: parent.verticalCenter }
        }
        Row {
            id: updateRow
            spacing: 8
            anchors { right: parent.right; rightMargin: 12; verticalCenter: parent.verticalCenter }
            Btn { small: true; kind: "quiet"; text: "Skip it"; visible: !Room.tiny; onClicked: options.skipUpdate() }
            Btn { small: true; kind: "primary"; text: "Update now"; onClicked: options.installUpdate() }
        }
    }
}
