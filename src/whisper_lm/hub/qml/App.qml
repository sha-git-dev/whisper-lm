import QtQuick
import QtQuick.Effects

// Everything inside the window: background, page, navigation, and the layers that float above them.
Item {
    id: root

    readonly property var places: [
        { id: "home", label: "Home", icon: "home", file: "HomePage.qml" },
        { id: "meetings", label: "Meetings", icon: "meetings", file: "MeetingsPage.qml" },
        { id: "dictionary", label: "Dictionary", icon: "dictionary", file: "WordsPage.qml" },
        { id: "settings", label: "Settings", icon: "settings", file: "SettingsPage.qml" },
        { id: "about", label: "About", icon: "about", file: "AboutPage.qml" }
    ]
    readonly property Item nav: shell.item
    property bool instant: false  // the keyboard changed the page, which never animates

    Item {
        id: stage
        anchors.fill: parent

        Item {
            id: under  // what the glass dock blurs
            anchors.fill: parent

            Backdrop { anchors.fill: parent }
            Plate {
                visible: root.nav !== null && root.nav.sheet.width > 0
                x: root.nav ? root.nav.sheet.x : 0
                y: root.nav ? root.nav.sheet.y : 0
                width: root.nav ? root.nav.sheet.width : 0
                height: root.nav ? root.nav.sheet.height : 0
                radius: T.sheetRadius
                fill: T.comic ? "#FFFFFF" : T.surface
                lift: 1.5
            }
            Item {
                id: host
                x: root.nav ? root.nav.page.x : 0
                y: root.nav ? root.nav.page.y : 0
                width: root.nav ? root.nav.page.width : root.width
                height: root.nav ? root.nav.page.height : root.height
                clip: true

                Repeater {
                    model: root.places
                    Loader {
                        id: slot
                        required property var modelData
                        readonly property bool here: app.page === modelData.id
                        property bool visited: false
                        anchors.fill: parent
                        active: visited || here
                        visible: here
                        source: modelData.file
                        onHereChanged: {
                            if (!here) return
                            visited = true
                            if (!root.instant && T.moving) enter.restart()
                            root.instant = false
                        }
                        Component.onCompleted: visited = here
                        ParallelAnimation {
                            id: enter
                            NumberAnimation { target: slot; property: "opacity"; from: 0; to: 1; duration: T.fast }
                            Ease { target: lift; property: "y"; from: T.comic ? 18 : T.glass ? 14 : T.paper ? 0 : 6; to: 0; duration: T.base }
                        }
                        transform: Translate { id: lift }
                    }
                }
            }
        }

        Loader {
            id: shell
            anchors.fill: parent
            sourceComponent: T.glass ? dock : T.comic ? tabs : T.paper ? mast : side
        }
        Component { id: side; NavSide { places: root.places } }
        Component { id: dock; NavDock { places: root.places; behind: under } }
        Component { id: tabs; NavTabs { places: root.places } }
        Component { id: mast; NavMast { places: root.places } }
    }

    Binding { target: Room; property: "width"; value: host.width }
    Binding { target: Room; property: "height"; value: host.height }
    Binding { target: Room; property: "padX"; value: root.nav ? root.nav.padX : 30 }
    Binding { target: Room; property: "edge"; value: root.nav ? root.nav.edge : 30 }
    Binding { target: Room; property: "padTop"; value: root.nav ? root.nav.padTop : 26 }
    Binding { target: Room; property: "padBottom"; value: root.nav ? root.nav.padBottom : 28 }
    Binding { target: Room; property: "toastLift"; value: T.glass ? 98 : T.comic ? 40 : 26 }

    // --- layers above the pages ---

    Item { id: overlay; anchors.fill: parent; Component.onCompleted: Bus.overlay = overlay }
    Toast { id: toast }
    Tip { }
    Ask { id: ask }

    Connections {
        target: Bus
        function onToast(text, undo) { toast.say(text, undo) }
        function onAsk(question) { ask.ask(question) }
        function onChooseDesign(name, from) { root.dress(name, from) }
    }
    Connections {
        target: words
        function onUndoable(message) { toast.say(message, true) }
    }
    Connections {
        target: meetings
        function onLiveStarted() { if (root.Window.window.visible) app.goTo("meetings") }
    }
    Connections {
        target: options
        function onUpdateOffered() {
            ask.ask({
                title: "Version " + options.newVersion + " is ready",
                body: "You have version " + options.version + "." + (options.updateNotes ? "\n\n" + options.updateNotes : ""),
                yes: "Update now",
                no: "Later",
                third: "Skip this version",
                run: () => options.installUpdate(),
                runThird: () => options.skipUpdate()
            })
        }
    }

    // --- changing the design: the new one opens like a lens from the button that was pressed ---

    function dress(name, from) {
        if (name === T.name || veil.visible) return
        const at = from ? from.mapToItem(root, from.width / 2, from.height / 2) : Qt.point(width / 2, height / 2)
        const started = T.moving && stage.grabToImage(result => {
            veil.kept = result
            old.source = result.url
            veil.visible = true
            options.pick("ui_theme", name)
            lens.cx = at.x
            lens.cy = at.y
            open.to = Math.hypot(Math.max(at.x, width - at.x), Math.max(at.y, height - at.y)) + 8
            // Let the new design lay itself out under the old picture first, or the lens opens in jerks.
            settle.start()
        })
        if (!started) options.pick("ui_theme", name)
    }
    Timer { id: settle; interval: 60; onTriggered: open.restart() }
    Item {
        id: veil
        property var kept: null
        anchors.fill: parent
        visible: false
        Image { id: old; anchors.fill: parent; visible: false; cache: false }
        Item {
            id: lens
            property real cx: 0
            property real cy: 0
            property real reach: 0
            anchors.fill: parent
            visible: false
            layer.enabled: true
            Rectangle {
                width: lens.reach * 2
                height: width
                radius: lens.reach
                x: lens.cx - lens.reach
                y: lens.cy - lens.reach
                color: "white"
                antialiasing: true
            }
        }
        MultiEffect {
            anchors.fill: parent
            source: old
            maskEnabled: true
            maskInverted: true
            maskSource: lens
            maskThresholdMin: 0.5
            maskSpreadAtMin: 1.0
        }
        NumberAnimation {
            id: open
            target: lens
            property: "reach"
            from: 0
            duration: 520
            easing.type: Easing.InOutCubic
            onFinished: {
                veil.visible = false
                lens.reach = 0
                old.source = ""
                veil.kept = null
            }
        }
        MouseArea { anchors.fill: parent; enabled: veil.visible }
    }

    Repeater {
        model: root.places
        Item {
            required property var modelData
            required property int index
            Shortcut { sequence: "Ctrl+" + (index + 1); onActivated: { root.instant = app.page !== modelData.id; app.goTo(modelData.id) } }
        }
    }
}
