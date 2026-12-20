import QtQuick
import QtQuick.Templates as C

// A question that has to be answered before going on. The safe answer has the focus.
C.Popup {
    id: root
    property var q: ({})
    function ask(question) { q = question; open() }
    function answer(run) { close(); if (run) run() }

    parent: C.Overlay.overlay
    anchors.centerIn: parent
    width: Math.min(440, parent ? parent.width - 40 : 440)
    padding: T.glass ? 26 : 24
    modal: true
    focus: true
    popupType: C.Popup.Item
    closePolicy: C.Popup.CloseOnEscape | C.Popup.CloseOnPressOutside
    C.Overlay.modal: Rectangle { color: T.scrim; radius: T.paper || Window.window.visibility === Window.Maximized ? 0 : 8; Behavior on opacity { NumberAnimation { duration: T.fast } } }
    background: Plate {
        fill: T.midnight ? T.raised : T.glass ? "#FAFCFEFF" : T.surface
        lineColor: T.comic ? T.line : T.controlLine
        radius: T.paper ? 0 : T.glass ? 28 : 16
        lift: 1.6
    }
    enter: Transition {
        NumberAnimation { property: "opacity"; from: 0; to: 1; duration: T.fast }
        Ease { property: "scale"; from: T.paper ? 1 : 0.96; to: 1; pop: true; duration: T.base }
    }
    exit: Transition { NumberAnimation { property: "opacity"; to: 0; duration: T.fast * 0.7 } }
    onOpened: no.forceActiveFocus()

    contentItem: Column {
        spacing: 12
        Txt { width: parent.width; role: "section"; text: root.q.title || ""; wrapMode: Text.WordWrap; Accessible.role: Accessible.Heading }
        Txt {
            width: parent.width
            visible: text !== ""
            text: root.q.body || ""
            quiet: true
            wrapMode: Text.WordWrap
            lineHeight: T.comic ? 1.05 : 1.3
            maximumLineCount: 12
            elide: Text.ElideRight
        }
        Item { width: 1; height: 4 }
        Flow {
            width: parent.width
            spacing: 10
            layoutDirection: Qt.RightToLeft
            Btn { text: root.q.yes || ""; kind: root.q.danger ? "danger" : "primary"; onClicked: root.answer(root.q.run) }
            Btn { id: no; text: root.q.no || "Cancel"; onClicked: root.answer(root.q.otherwise) }
            Btn { visible: !!root.q.third; text: root.q.third || ""; kind: "quiet"; onClicked: root.answer(root.q.runThird) }
        }
    }
}
