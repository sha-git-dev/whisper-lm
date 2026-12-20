import QtQuick
import QtQuick.Templates as C

// On/off switch.
C.Switch {
    id: root
    implicitWidth: T.glass ? 48 : T.comic ? 50 : 40
    implicitHeight: T.glass ? 28 : T.comic ? 28 : 22
    opacity: enabled ? 1 : 0.45
    indicator: Rectangle {
        anchors.fill: parent
        radius: T.paper ? 0 : height / 2
        color: root.checked ? (T.paper ? T.text : T.glass ? "#1FA463" : T.accent) : T.midnight ? T.controlLine : T.glass ? "#33365F99" : T.comic ? "#FFFFFF" : "transparent"
        border.width: T.comic ? T.stroke : T.paper ? 1 : 0
        border.color: T.comic ? T.line : T.text
        Behavior on color { ColorAnimation { duration: T.fast } }
        Rectangle {
            readonly property real inset: T.comic ? 5 : T.paper ? 4 : 3
            x: root.checked ? parent.width - width - inset : inset
            y: inset
            width: (T.paper ? parent.height - inset * 2 + (root.down ? 3 : 0) : height + (root.down ? 4 : 0))
            height: parent.height - inset * 2
            radius: T.paper ? 0 : height / 2
            color: T.comic ? T.line : T.paper ? (root.checked ? T.ground : T.text) : T.midnight ? (root.checked ? "#0B0C16" : "#F3F3F7") : "#FFFFFF"
            Behavior on x { Ease { pop: true; duration: T.base } }
            Behavior on width { Ease { duration: T.fast } }
        }
        Ring { shown: root.visualFocus; radius: parent.radius + 3 }
    }
    Keys.onReturnPressed: { toggle(); toggled() }
}
