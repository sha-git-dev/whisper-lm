import QtQuick
import QtQuick.Effects

// A surface: card, sheet, chip or button face, with the design's border and shadow.
Item {
    id: root
    property color fill: T.surface
    property color lineColor: T.line
    property real line: T.stroke
    property real radius: T.cardRadius
    property real lift: 1  // 0 = pressed flat, 1 = resting, more = hovering
    property bool shadowed: true

    RectangularShadow {
        visible: T.softShadow && root.shadowed
        anchors.fill: parent
        offset.y: 3 + 5 * root.lift
        radius: root.radius
        blur: 14 + 12 * root.lift
        spread: -2
        color: T.fade(T.shadow, 0.55)
    }
    Rectangle {
        visible: T.hardShadow && root.shadowed
        x: 4 * root.lift
        y: 4 * root.lift
        width: parent.width
        height: parent.height
        radius: root.radius
        color: T.shadow
    }
    Rectangle {
        anchors.fill: parent
        radius: root.radius
        color: root.fill
        border.width: root.line
        border.color: root.lineColor
        Behavior on color { ColorAnimation { duration: T.fast } }
    }
}
