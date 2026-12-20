import QtQuick
import QtQuick.Effects

// A plain dark shadow for panels in designs whose cards have none.
RectangularShadow {
    z: -1
    anchors.fill: parent
    offset.y: 8
    blur: 28
    spread: -4
    radius: 12
    color: T.dark ? "#B3000000" : "#33000000"
}
