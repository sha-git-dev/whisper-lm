import QtQuick

// Design menu, minimise, maximise and close, in the usual Windows order.
Row {
    id: root
    readonly property bool full: Window.window !== null && Window.window.visibility === Window.Maximized
    readonly property real cell: T.comic ? 34 : 42
    spacing: T.comic ? 7 : 0

    component Cell: Item {
        id: cellRoot
        property string glyph
        property string label
        property bool hinted: false  // Windows says the pointer is here; see frame.setMaxButton
        property bool pushed: false
        readonly property bool over: area.containsMouse || hinted
        readonly property bool held: area.pressed || pushed
        property bool closes: false
        signal hit()
        width: root.cell
        height: T.comic ? 32 : 34
        Accessible.role: Accessible.Button
        Accessible.name: label
        Accessible.onPressAction: hit()
        Plate {
            anchors.fill: parent
            visible: T.comic
            radius: 10
            lift: cellRoot.held ? 0 : 0.6
            fill: cellRoot.over ? (cellRoot.closes ? T.accent : T.hover) : "#FFFFFF"
            transform: Translate { x: cellRoot.held ? 2.4 : 0; y: x }
        }
        Rectangle {
            anchors.fill: parent
            visible: !T.comic
            radius: T.glass ? 12 : T.paper ? 0 : 8
            color: !cellRoot.over ? "transparent" : cellRoot.closes ? "#E5484D" : T.hover
        }
        Icon {
            anchors.centerIn: parent
            name: cellRoot.glyph
            size: T.comic ? 15 : 14.5
            stroke: T.comic ? 3.2 : 1.7
            color: cellRoot.over && cellRoot.closes && !T.comic ? "#FFFFFF" : cellRoot.over || T.comic ? T.text : T.muted
            transform: Translate { x: T.comic && cellRoot.held ? 2.4 : 0; y: x }
        }
        MouseArea {
            id: area
            anchors.fill: parent
            hoverEnabled: true
            onClicked: cellRoot.hit()
        }
    }

    Cell {
        id: palette
        glyph: "palette"
        label: "Change the design"
        onOverChanged: over ? Bus.tipOn(palette, label) : Bus.tipOff(palette)
        onHit: menu.open()
        DesignMenu {
            id: menu
            y: parent.height + 6
            x: parent.width - width
        }
    }
    Cell {
        glyph: "minus"
        label: "Minimise"
        onHit: Window.window.showMinimized()
    }
    Cell {
        id: grow
        glyph: root.full ? "restore" : "square"
        label: root.full ? "Restore" : "Maximise"
        hinted: frame.overMax
        pushed: frame.downMax
        onHit: root.full ? Window.window.showNormal() : Window.window.showMaximized()
        function report() {
            const at = mapToItem(null, 0, 0)
            frame.setMaxButton(at.x, at.y, width, height)
        }
        onXChanged: Qt.callLater(report)
        Component.onCompleted: Qt.callLater(report)
        Connections {
            target: grow.Window.window
            function onWidthChanged() { Qt.callLater(grow.report) }
        }
    }
    Cell {
        glyph: "x"
        label: "Close"
        closes: true
        onHit: Window.window.close()
    }
}
