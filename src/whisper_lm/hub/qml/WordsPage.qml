import QtQuick

Item {
    id: page
    function accept(card, key, term) {
        const start = card.mapToItem(page, 14, 22)
        words.accept(key)
        layout.reveal()
        if (!T.moving) return
        flight.stop()
        flying.text = term
        flying.x = start.x
        flying.y = start.y
        flight.restart()
    }
    Txt {
        id: flying
        z: 2
        visible: flight.running
        role: "strong"
        color: T.accent
        width: Room.inner - 110
        elide: Text.ElideRight
        SequentialAnimation {
            id: flight
            ParallelAnimation {
                NumberAnimation { target: flying; property: "y"; to: layout.y + saved.y + 14; duration: 380; easing.type: Easing.OutBack }
                NumberAnimation { target: flying; property: "x"; to: layout.x + 6; duration: 380 }
                NumberAnimation { target: flying; property: "scale"; from: 1.12; to: 1; duration: 380 }
                NumberAnimation { target: flying; property: "opacity"; from: 1; to: 0; duration: 380; easing.type: Easing.InCubic }
            }
        }
    }
    Column {
        id: layout
        x: Room.padX
        width: Room.inner
        topPadding: Room.padTop
        spacing: 12
        function reveal() {
            saved.forceLayout()
            saved.positionViewAtBeginning()
        }
        Txt { role: "title"; text: "Dictionary" }
        Row {
            spacing: 10
            Flip { checked: words.enabled; Accessible.name: "Suggest words"; onClicked: words.setEnabled(checked) }
            Txt { text: "Suggest words"; anchors.verticalCenter: parent.verticalCenter }
            Btn { small: true; text: words.learning ? "Learning…" : "Relearn"; enabled: words.enabled && !words.learning; onClicked: words.relearn() }
        }
        Rectangle {
            width: parent.width
            height: 82
            radius: T.controlRadius
            color: T.surface
            border.color: T.line
            ListView {
                anchors.fill: parent
                model: words.suggestions
                clip: true
                interactive: false
                delegate: Item {
                    id: card
                    required property string key
                    required property string term
                    width: ListView.view.width
                    height: 82
                    Column {
                        x: 14
                        anchors.verticalCenter: parent.verticalCenter
                        width: actions.x - 22
                        Txt { role: "meta"; quiet: true; text: "Suggested · " + words.suggestions.count }
                        Txt { role: "section"; width: parent.width; elide: Text.ElideRight; text: term }
                    }
                    Row {
                        id: actions
                        anchors { right: parent.right; rightMargin: 12; verticalCenter: parent.verticalCenter }
                        spacing: 8
                        Btn { text: "No"; onClicked: words.dismiss(key) }
                        Btn { objectName: "acceptSuggestion"; text: "Yes"; kind: "primary"; onClicked: page.accept(card, key, term) }
                    }
                }
                onCountChanged: positionViewAtBeginning()
                displaced: Transition { NumberAnimation { property: "y"; duration: T.fast } }
            }
            Txt { anchors.centerIn: parent; quiet: true; visible: !words.suggestions.count; text: words.enabled ? "No suggestions left to review" : "Suggestions are off" }
        }
        Txt { role: "section"; text: "Your words · " + saved.count }
        Row {
            spacing: 8
            Field {
                id: input
                width: parent.parent.width - addButton.width - 8
                placeholderText: "Add a name or phrase"
                onAccepted: addButton.submit()
            }
            Btn {
                id: addButton
                text: "Add"
                kind: "primary"
                enabled: !!input.text.trim()
                function submit() {
                    const result = words.add(input.text)
                    if (result.result === "exists") Bus.toast("Already in your dictionary", false)
                    if (result.result === "added") { input.clear(); Qt.callLater(layout.reveal) }
                }
                onClicked: submit()
            }
        }
        Feed {
            id: saved
            width: parent.width
            height: Math.max(40, Room.height - y - Room.padBottom)
            model: words.words
            clip: true
            add: Transition {
                ParallelAnimation {
                    NumberAnimation { property: "opacity"; from: 0; to: 1; duration: T.fast }
                    NumberAnimation { property: "x"; from: 72; to: 0; duration: T.moving ? 420 : 0; easing.type: Easing.OutBack }
                }
            }
            displaced: Transition { NumberAnimation { property: "y"; duration: T.fast } }
            delegate: Item {
                required property string key
                required property string term
                width: saved.width
                height: 54
                Txt { x: 6; width: removeButton.x - 14; anchors.verticalCenter: parent.verticalCenter; text: term; elide: Text.ElideRight }
                Btn { id: removeButton; anchors { right: parent.right; rightMargin: 12; verticalCenter: parent.verticalCenter } small: true; kind: "quiet"; text: "Remove"; onClicked: words.remove(key) }
                Rectangle { width: parent.width; height: 1; color: T.line }
            }
        }
    }
}
