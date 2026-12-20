import QtQuick

// The name of an icon-only button. Waits before the first one, then follows at once.
Item {
    id: root
    property Item target: null
    property string text
    property bool shown: false

    Connections {
        target: Bus
        function onTipOn(item, message) {
            root.target = item
            root.text = message
            if (gone.running) { gone.stop(); root.shown = true } else wait.restart()
        }
        function onTipOff(item) {
            if (item !== root.target) return
            wait.stop()
            if (root.shown) gone.restart()
            root.shown = false
            root.target = null
        }
    }
    Timer { id: wait; interval: 480; onTriggered: if (root.target && root.target.visible) { place(); root.shown = true } }
    Timer { id: gone; interval: 280 }
    onTextChanged: if (target) Qt.callLater(place)

    function place() {
        if (!target) return
        const at = target.mapToItem(parent, target.width / 2, target.height)
        const above = at.y + 8 + height > parent.height
        x = Math.round(Math.max(8, Math.min(parent.width - width - 8, at.x - width / 2)))
        y = Math.round(above ? at.y - target.height - height - 8 : at.y + 8)
    }

    width: label.implicitWidth + 20
    height: label.implicitHeight + 12
    visible: shown
    Rectangle {
        anchors.fill: parent
        radius: T.paper ? 0 : 7
        color: T.midnight ? "#F3F3F7" : T.comic ? T.text : "#14203A"
    }
    Txt { id: label; anchors.centerIn: parent; text: root.text; font.pixelSize: 13; font.weight: Font.Medium; color: T.midnight ? "#0B0B0F" : "#FFFFFF" }
}
