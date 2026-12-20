import QtQuick
import QtQuick.Templates as C

// Every button in the app. `text` is always set: icon-only buttons show it as a tooltip and to screen readers.
C.AbstractButton {
    id: root
    property string kind: "plain"  // primary | plain | quiet | danger
    property string glyph: ""
    property bool bare: false      // icon only
    property bool small: false
    property string tip: bare ? text : ""
    property color ink: {
        if (kind === "primary") return T.onPrimary
        if (kind === "danger") return T.bad
        return kind === "quiet" && !over ? T.muted : T.text
    }
    readonly property bool over: hovered || visualFocus
    readonly property bool outlined: kind !== "quiet"
    property real lift: down || checked ? 0 : hovered && T.hardShadow ? 1.05 : 0.75
    property real radius: bare && T.glass ? height / 2 : T.controlRadius

    implicitHeight: T.comic ? (small ? 34 : 42) : T.glass ? (small ? 32 : 38) : (small ? 30 : 36)
    implicitWidth: bare ? implicitHeight : row.implicitWidth + leftPadding + rightPadding
    leftPadding: bare ? 0 : T.glass ? (small ? 13 : 17) : (small ? 11 : 15)
    rightPadding: leftPadding
    hoverEnabled: true
    opacity: enabled ? 1 : 0.45
    scale: down && !T.hardShadow ? 0.97 : 1
    transform: Translate {
        x: T.hardShadow && root.outlined ? 3 * (1 - Math.min(1, root.lift / 0.75)) : 0
        y: x
    }
    onHoveredChanged: hovered && tip ? Bus.tipOn(root, tip) : Bus.tipOff(root)
    onPressed: Bus.tipOff(root)
    Keys.onReturnPressed: click()
    Keys.onEnterPressed: click()

    Behavior on scale { Ease { duration: T.fast } }
    Behavior on lift { Ease { duration: T.fast } }
    Behavior on opacity { NumberAnimation { duration: T.fast } }

    background: Item {
        Plate {
            anchors.fill: parent
            visible: root.outlined
            radius: root.radius
            lift: root.lift
            shadowed: T.hardShadow && root.enabled
            line: root.kind === "primary" && !T.comic ? 0 : T.stroke
            lineColor: root.kind === "danger" && !T.comic ? T.fade(T.bad, 0.4) : root.over && !T.comic ? T.muted : T.controlLine
            fill: {
                if (root.kind === "primary") return root.hovered ? Qt.tint(T.primary, T.fade(T.onPrimary, T.comic ? 0.1 : 0.16)) : T.primary
                if (root.kind === "danger") return root.hovered ? Qt.tint(T.badSoft, T.fade(T.bad, 0.14)) : T.badSoft
                return root.hovered ? T.hover : T.paper ? "transparent" : T.raised
            }
        }
        Rectangle {
            anchors.fill: parent
            visible: !root.outlined
            radius: root.radius
            color: root.down ? Qt.darker(T.hover, 1.04) : root.hovered ? T.hover : "transparent"
            Behavior on color { ColorAnimation { duration: T.fast } }
        }
        Ring { shown: root.visualFocus; radius: root.radius }
    }
    contentItem: Item {
        implicitWidth: row.implicitWidth
        implicitHeight: row.implicitHeight
        Row {
            id: row
            anchors.centerIn: parent
            spacing: root.small ? 6 : 8
            Icon {
                visible: root.glyph !== ""
                name: root.glyph
                size: root.small ? 15 : 17
                color: root.ink
                anchors.verticalCenter: parent.verticalCenter
            }
            Txt {
                visible: !root.bare && root.text !== ""
                role: "strong"
                text: root.text
                color: root.ink
                font.pixelSize: T.m.bodyPx - (root.small ? 1 : 0)
                font.weight: T.comic ? Font.Bold : T.glass ? Font.DemiBold : Font.Medium
                anchors.verticalCenter: parent.verticalCenter
                anchors.verticalCenterOffset: T.comic ? 1 : 0
            }
        }
    }
}
