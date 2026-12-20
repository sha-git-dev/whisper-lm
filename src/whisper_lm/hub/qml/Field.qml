import QtQuick
import QtQuick.Templates as C

C.TextField {
    id: root
    property string glyph: ""
    property bool clearable: false
    property bool wrong: false

    implicitHeight: T.comic ? 44 : T.glass ? 40 : 36
    implicitWidth: 220
    leftPadding: glyph ? 38 : T.paper ? 10 : 14
    rightPadding: clearable && text ? 34 : 14
    verticalAlignment: TextInput.AlignVCenter
    font.family: T.uiFont
    font.pixelSize: T.m.bodyPx
    font.weight: T.m.bodyWeight
    color: T.text
    selectionColor: T.accent
    selectedTextColor: T.onAccent
    placeholderTextColor: T.muted
    selectByMouse: true
    renderType: T.comic ? Text.QtRendering : Text.NativeRendering
    Accessible.name: placeholderText

    background: Rectangle {
        radius: T.controlRadius
        color: T.midnight ? T.ground : T.glass ? T.surface : T.paper ? "transparent" : "#FFFFFF"
        border.width: root.activeFocus ? Math.max(2, T.stroke) : T.stroke
        border.color: root.wrong ? T.bad : root.activeFocus ? (T.comic ? T.text : T.accent) : root.hovered ? T.muted : T.controlLine
        Behavior on border.color { ColorAnimation { duration: T.fast } }
    }
    Icon {
        visible: root.glyph !== ""
        name: root.glyph
        size: 16
        color: T.muted
        x: 13
        anchors.verticalCenter: parent.verticalCenter
    }
    Txt {
        x: root.leftPadding
        width: parent.width - root.leftPadding - 12
        anchors.verticalCenter: parent.verticalCenter
        visible: !root.text && !root.preeditText
        text: root.placeholderText
        quiet: true
        elide: Text.ElideRight
    }
    Item {
        visible: root.clearable && root.text !== ""
        width: 32
        height: parent.height
        anchors.right: parent.right
        Accessible.role: Accessible.Button
        Accessible.name: "Clear"
        Icon { anchors.centerIn: parent; name: "x"; size: 14; color: wipe.containsMouse ? T.text : T.muted }
        MouseArea { id: wipe; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.ArrowCursor; onClicked: { root.clear(); root.forceActiveFocus() } }
    }
}
