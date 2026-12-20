import QtQuick

// Everything you have dictated, newest first.
Item {
    id: page
    readonly property var ranges: [
        { value: "all", label: "All" },
        { value: "today", label: "Today" },
        { value: "week", label: "This week" },
        { value: "month", label: "This month" },
        { value: "older", label: "Older" }
    ]

    function copy(key) {
        history.copy(key)
        Bus.toast("Copied", false)
    }

    Feed {
        id: feed
        anchors.fill: parent
        model: history.rows
        activeFocusOnTab: true
        currentIndex: -1
        Keys.onDownPressed: { if (currentIndex < count - 1) currentIndex++; positionViewAtIndex(currentIndex, ListView.Contain) }
        Keys.onUpPressed: { if (currentIndex > 0) currentIndex--; positionViewAtIndex(currentIndex, ListView.Contain) }
        Keys.onReturnPressed: if (currentItem) page.copy(currentItem.key)
        onActiveFocusChanged: if (!activeFocus) currentIndex = -1

        header: Item {
            width: feed.width
            height: top.height + Room.padTop
            Column {
                id: top
                x: Room.padX
                y: Room.padTop
                width: Room.inner
                spacing: T.paper ? 22 : 20
                Notices { width: parent.width }
                HomeHead { width: parent.width }
                Item {
                    visible: history.total > 0
                    width: parent.width
                    height: search.height + (T.paper ? 6 : 4)
                    readonly property bool room: width > 640
                    Field {
                        id: search
                        width: parent.room ? Math.min(300, parent.width - ranges.width - 20) : parent.width - menu.width - 10
                        glyph: "search"
                        clearable: true
                        placeholderText: "Search what you said"
                        onTextChanged: history.query = text
                        Keys.onEscapePressed: clear()
                    }
                    Segs {
                        id: ranges
                        visible: parent.room
                        anchors { right: parent.right; verticalCenter: search.verticalCenter }
                        options: page.ranges
                        value: history.range
                        onPicked: v => history.range = v
                    }
                    Pick {
                        id: menu
                        visible: !parent.room
                        anchors.right: parent.right
                        width: Math.min(150, parent.width * 0.4)
                        options: page.ranges
                        value: history.range
                        onPicked: v => history.range = v
                    }
                }
                Column {
                    visible: history.matching === 0
                    width: parent.width
                    spacing: 10
                    topPadding: 26
                    bottomPadding: 20
                    Txt { role: "section"; width: parent.width; horizontalAlignment: Text.AlignHCenter; wrapMode: Text.WordWrap; text: history.total === 0 ? "What you say will show up here" : "Nothing matches" }
                    Txt {
                        quiet: true
                        width: parent.width
                        horizontalAlignment: Text.AlignHCenter
                        wrapMode: Text.WordWrap
                        text: history.total === 0 ? "Click into any app, hold " + app.holdKeys.join(" + ") + ", say a sentence and let go." : "Try another word, or look in \u201cAll\u201d."
                    }
                }
            }
        }
        footer: Item { width: 1; height: Room.padBottom }

        section.property: "bucket"
        section.labelPositioning: T.glass || T.comic ? ViewSection.InlineLabels : ViewSection.InlineLabels | ViewSection.CurrentLabelAtStart
        section.delegate: Item {
            required property string section
            width: feed.width
            height: T.paper ? 62 : T.comic ? 58 : T.glass ? 52 : 44
            z: 3
            Rectangle { visible: T.midnight || T.paper; x: Room.padX - 14; width: Room.inner + 28; height: parent.height; color: T.midnight ? T.surface : T.ground }
            Rectangle { visible: T.paper; x: Room.padX; y: 18; width: Room.inner; height: 2; color: T.text }
            Txt {
                x: Room.padX + (T.glass ? 6 : 0)
                anchors { bottom: parent.bottom; bottomMargin: T.paper ? 6 : T.comic ? 8 : 10 }
                role: T.midnight ? "strong" : "section"
                text: parent.section
                color: T.midnight ? T.muted : T.text
                Accessible.role: Accessible.Heading
            }
        }

        delegate: HomeRow {
            width: feed.width
            chosen: feed.activeFocus && ListView.isCurrentItem
            first: ListView.previousSection !== ListView.section
            last: ListView.nextSection !== ListView.section
            onCopied: page.copy(key)
        }
    }
}
