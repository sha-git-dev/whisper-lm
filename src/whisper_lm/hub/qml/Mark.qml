import QtQuick

// The WhisperLM mark: three voice bars and a spark. The bars move only while something is recording or loading.
Item {
    id: root
    property real size: 20
    property bool busy: false
    property color ink: T.text
    property color sparkColor: T.accent
    property real beat: 0

    width: size
    height: size
    NumberAnimation on beat {
        running: root.busy && T.moving && root.Window.window !== null && root.Window.window.visible
        from: 0
        to: Math.PI * 2
        duration: 1500
        loops: Animation.Infinite
    }
    Repeater {
        model: [0.46, 0.92, 0.6]
        Rectangle {
            required property int index
            required property real modelData
            readonly property real tall: root.busy ? modelData * (0.82 + 0.18 * Math.sin(root.beat - index * 0.9)) : modelData
            x: index * root.size * 0.215
            width: Math.max(2, root.size * 0.125)
            height: root.size * tall
            y: (root.size - height) / 2
            radius: width / 2
            color: root.ink
            antialiasing: true
        }
    }
    Image {
        width: root.size * 0.42
        height: width
        x: root.size - width
        y: root.size * 0.15
        sourceSize: Qt.size(Math.ceil(width * Screen.devicePixelRatio), Math.ceil(width * Screen.devicePixelRatio))
        source: "image://art/spark/" + T.hex(root.sparkColor)
    }
}
