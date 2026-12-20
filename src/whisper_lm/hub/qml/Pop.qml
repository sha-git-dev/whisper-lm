import QtQuick
import QtQuick.Templates as C

// A small panel that grows out of whatever opened it.
C.Popup {
    id: root
    property real originX: width
    property real originY: 0
    margins: 8
    padding: T.glass ? 8 : 6
    popupType: C.Popup.Item
    background: Plate {
        fill: T.midnight ? T.raised : T.glass ? "#F7FBFCFF" : T.surface
        lineColor: T.comic ? T.line : T.controlLine
        radius: T.paper ? 0 : T.glass ? 18 : 12
        lift: 1.4
        RectLift { visible: T.midnight || T.paper }
    }
    transformOrigin: originX > width / 2 ? Item.TopRight : Item.TopLeft
    enter: Transition {
        Ease { property: "opacity"; from: 0; to: 1; duration: T.fast }
        Ease { property: "scale"; from: T.paper ? 1 : 0.95; to: 1; pop: true; duration: T.base }
    }
    exit: Transition { NumberAnimation { property: "opacity"; to: 0; duration: T.fast * 0.7 } }
}
