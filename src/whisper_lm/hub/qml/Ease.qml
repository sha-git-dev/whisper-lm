import QtQuick

// The design's own curve, or a spring-like overshoot when `pop` is set and the design bounces.
NumberAnimation {
    property bool pop: false
    duration: T.base
    easing.type: pop && T.bounce > 0 ? Easing.OutBack : Easing.BezierSpline
    easing.overshoot: 1 + T.bounce * 2.2
    easing.bezierCurve: T.curve
}
