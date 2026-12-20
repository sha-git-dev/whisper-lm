import QtQuick
import QtQuick.Templates as C
import QtMultimedia

Feed {
    id: page
    property var current: meetings.current
    property bool watching: visible && Window.window.visible
    function clock(ms) {
        const s = Math.floor(ms / 1000)
        return Math.floor(s / 60) + ":" + String(s % 60).padStart(2, "0")
    }
    Connections {
        target: meetings
        function onReleaseMedia() { player.stop(); player.source = "" }
        function onCurrentChanged() { Qt.callLater(page.loadMedia) }
    }
    function loadMedia() {
        const url = watching ? current.source || "" : ""
        if (player.source.toString() !== url) player.source = url
    }
    onWatchingChanged: {
        if (watching) meetings.opened()
        loadMedia()
    }
    MediaPlayer {
        id: player
        audioOutput: AudioOutput {}
        videoOutput: page.headerItem ? page.headerItem.output : null
        onErrorOccurred: (error, message) => Bus.toast(message || "Cannot play recording", false)
    }
    model: meetings.lines
    header: Item {
        property alias output: video
        width: page.width
        height: top.height + Room.padTop + 16
        Column {
            id: top
            x: Room.padX
            y: Room.padTop
            width: Room.inner
            spacing: 12
            Flow {
                width: parent.width
                spacing: 12
                Txt { role: "title"; text: "Meetings" }
                Btn { kind: "primary"; text: meetings.status === "recording" ? "Stop recording" : "Record"; onClicked: meetings.record() }
            }
            Txt { visible: !!text; text: meetings.statusText; width: parent.width; wrapMode: Text.Wrap }
            Row {
                spacing: 10
                Flip { checked: meetings.auto; Accessible.name: "Detect meetings"; onClicked: meetings.setAuto(checked) }
                Txt { text: "Detect meetings automatically" }
            }
            Field { width: parent.width; glyph: "search"; placeholderText: "Search meetings and transcripts"; clearable: true; onTextChanged: meetings.query = text }
            Txt { visible: !cards.count; quiet: true; text: meetings.total ? "No matching meetings" : "Your recordings will appear here." }
            C.ComboBox {
                id: cards
                objectName: "recordingPicker"
                visible: count > 0
                width: parent.width
                height: 74
                model: meetings.list
                textRole: "title"
                valueRole: "key"
                currentIndex: meetings.selected ? meetings.list.indexOf(meetings.selected) : -1
                onActivated: index => meetings.open(meetings.list.get(index).key)
                Connections {
                    target: meetings
                    function onListChanged() { cards.currentIndex = meetings.list.indexOf(meetings.selected) }
                    function onCurrentChanged() { cards.currentIndex = meetings.list.indexOf(meetings.selected) }
                }
                Accessible.name: "Choose recording, " + currentText
                leftPadding: 14
                rightPadding: 48
                background: Rectangle {
                    radius: T.controlRadius
                    color: T.raised
                    border.color: cards.visualFocus || cards.hovered ? T.accent : T.controlLine
                }
                indicator: Icon {
                    name: "down"; color: T.text; size: 18
                    anchors { right: parent.right; rightMargin: 15; verticalCenter: parent.verticalCenter }
                    rotation: cards.popup.visible ? 180 : 0
                }
                contentItem: Column {
                    spacing: 3
                    topPadding: Math.max(0, (height - heading.height - facts.height - spacing) / 2)
                    Txt { id: heading; width: parent.width; role: "strong"; elide: Text.ElideRight; text: page.current.title || "" }
                    Txt {
                        id: facts
                        width: parent.width; role: "meta"; elide: Text.ElideRight
                        text: (cards.currentIndex + 1) + " of " + cards.count + "   ?   " + (page.current.facts || "")
                    }
                }
                delegate: C.ItemDelegate {
                    id: choice
                    required property int index
                    required property string key
                    required property string title
                    required property string when
                    required property string length
                    required property string thumb
                    width: ListView.view.width
                    height: 66
                    Accessible.name: title + ", " + when
                    background: Rectangle {
                        radius: T.controlRadius
                        color: choice.index === cards.highlightedIndex ? T.hover : "transparent"
                    }
                    Image { x: 8; y: 11; width: 66; height: 44; source: choice.thumb; fillMode: Image.PreserveAspectCrop; clip: true }
                    Column {
                        x: choice.thumb ? 84 : 12
                        width: parent.width - x - 44
                        anchors.verticalCenter: parent.verticalCenter
                        spacing: 3
                        Txt { role: "strong"; width: parent.width; elide: Text.ElideRight; text: choice.title }
                        Txt { role: "meta"; width: parent.width; elide: Text.ElideRight; text: choice.when + "   " + choice.length }
                    }
                    Icon { visible: choice.key === meetings.selected; name: "check"; size: 16; color: T.accentText; x: parent.width - 32; y: 25 }
                }
                popup: Pop {
                    width: cards.width
                    y: cards.height + 4
                    height: Math.min(cards.count * 66 + padding * 2, 300, Room.height * .58)
                    contentItem: ListView {
                        clip: true
                        model: cards.popup.visible ? cards.delegateModel : null
                        currentIndex: cards.highlightedIndex
                        boundsBehavior: Flickable.StopAtBounds
                        C.ScrollBar.vertical: Slim {}
                    }
                    onOpened: contentItem.positionViewAtIndex(cards.currentIndex, ListView.Contain)
                }
            }
            Column {
                width: parent.width
                visible: !!meetings.selected
                spacing: 12
                Txt { quiet: true; visible: !!text; text: page.current.working || ""; width: parent.width; wrapMode: Text.Wrap }
                Rectangle {
                    visible: !!page.current.source
                    width: parent.width
                    height: page.current.media === "video" ? Math.min(Room.height * .42, width * 9/16) : 72
                    color: page.current.media === "video" ? "#101116" : T.surface
                    radius: T.controlRadius
                    VideoOutput { id: video; anchors.fill: parent; visible: page.current.media === "video" }
                    Image { anchors.fill: parent; source: meetings.poster; visible: !player.position && !player.playing; fillMode: Image.PreserveAspectFit }
                    Row {
                        id: wave
                        property var levels: meetings.wave
                        anchors.centerIn: parent
                        width: parent.width - 28
                        height: 48
                        spacing: 1
                        Repeater {
                            model: wave.levels
                            Rectangle {
                                required property real modelData
                                required property int index
                                width: Math.max(1, wave.width / wave.levels.length - 1)
                                height: Math.max(3, modelData * 48)
                                radius: width / 2
                                anchors.verticalCenter: parent.verticalCenter
                                color: index < wave.levels.length * seek.position ? T.accent : T.muted
                                opacity: modelData > .02 ? 1 : .45
                            }
                        }
                    }
                    TapHandler {
                        onTapped: eventPoint => {
                            if (page.current.media === "video") player.playing ? player.pause() : player.play()
                            else player.position = Math.round(player.duration * Math.max(0, Math.min(1, (eventPoint.position.x - wave.x) / wave.width)))
                        }
                    }
                }
                Row {
                    visible: !!page.current.source
                    width: parent.width
                    spacing: 12
                    Btn { id: play; text: player.playing ? "Pause" : "Play"; kind: "primary"; onClicked: player.playing ? player.pause() : player.play() }
                    C.Slider {
                        id: seek
                        width: parent.width - play.width - time.width - 24
                        height: play.height
                        leftPadding: 7; rightPadding: 7
                        Accessible.name: "Seek recording"
                        to: Math.max(1, player.duration)
                        value: player.position
                        onMoved: player.position = Math.round(value)
                        background: Rectangle {
                            x: seek.leftPadding; width: seek.availableWidth
                            anchors.verticalCenter: parent.verticalCenter
                            height: 5; radius: 3; color: T.controlLine
                            Rectangle { height: parent.height; width: parent.width * seek.visualPosition; radius: 3; color: T.accent }
                        }
                        handle: Rectangle {
                            x: seek.leftPadding + seek.visualPosition * seek.availableWidth - width / 2
                            anchors.verticalCenter: parent.verticalCenter
                            width: 14; height: 14; radius: 7; color: T.accent
                            border.color: seek.visualFocus ? T.text : T.surface
                        }
                    }
                    Txt { id: time; anchors.verticalCenter: parent.verticalCenter; role: "meta"; text: page.clock(player.position) + " / " + page.clock(player.duration) }
                }
                Rectangle { width: parent.width; height: 1; color: T.line }
                Segs {
                    options: [{value:"transcript", label:"Transcript"}, {value:"summary", label:"Summary"}, {value:"raw", label:"Original"}]
                    value: meetings.view
                    onPicked: v => meetings.show(v)
                }
                Flow {
                    width: parent.width
                    spacing: 8
                    Btn { small: true; text: "Copy text"; visible: page.count > 0; onClicked: if (meetings.copy()) Bus.toast("Copied", false) }
                    Btn { small: true; text: page.current.hasSummary ? "Rewrite summary" : "Write summary"; visible: !!page.current.canWrite; onClicked: meetings.writeSummary() }
                    Btn { small: true; text: "Show in folder"; visible: !!page.current.source; onClicked: meetings.reveal() }
                    Btn {
                        small: true
                        text: "Delete"; kind: "danger"
                        enabled: page.current.state === "done"
                        onClicked: {
                            const key = meetings.selected
                            Bus.ask({title:"Delete meeting?", body:"This removes the recording and transcript permanently.", yes:"Delete", no:"Cancel", danger:true, run:() => meetings.remove(key)})
                        }
                    }
                }
                Txt { visible: !page.count; quiet: true; text: meetings.view === "summary" ? "No summary yet" : "No transcript yet" }
            }
        }
    }
    delegate: Item {
        required property string text
        required property string who
        required property string stamp
        required property int at
        required property string kind
        width: page.width
        height: line.height + 14
        Txt {
            id: line
            x: Room.padX
            width: Room.inner
            wrapMode: Text.Wrap
            role: parent.kind === "heading" ? "section" : "read"
            text: (parent.stamp ? parent.stamp + "   " : "") + (parent.who ? parent.who + "   " : "") + parent.text
        }
        TapHandler { enabled: parent.at >= 0 && !!page.current.source; onTapped: { player.position = parent.at * 1000; player.play() } }
    }
    footer: Item { height: Room.padBottom; width: 1 }
}
