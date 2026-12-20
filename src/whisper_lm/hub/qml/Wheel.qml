import QtQuick

// Wheel scrolling that glides to a stop. Touchpads already glide, so those move the page directly.
WheelHandler {
    id: root
    required property Flickable view
    property real goal: 0
    property NumberAnimation glide: NumberAnimation {
        target: root.view
        property: "contentY"
        duration: T.moving ? 170 : 0
        easing.type: Easing.OutCubic
    }
    acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad
    onWheel: event => {
        const exact = event.pixelDelta.y
        if (exact) { glide.stop(); view.contentY = limit(view.contentY - exact); return }
        const from = glide.running ? goal : view.contentY
        goal = limit(from - event.angleDelta.y * 0.9)
        glide.stop()
        if (goal === view.contentY) return
        glide.to = goal
        glide.start()
    }
    function limit(y) {
        return Math.max(view.originY, Math.min(y, view.originY + view.contentHeight + view.bottomMargin - view.height))
    }
}
