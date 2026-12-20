import QtQuick

// What lies behind everything.
Item {
    Rectangle {
        anchors.fill: parent
        color: T.ground
        visible: !T.glass
    }
    Image {  // pale colour field; a little see-through when Windows can blur the desktop behind it
        anchors.fill: parent
        visible: T.glass
        opacity: frame.glass ? 0.86 : 1
        sourceSize: Qt.size(160, 110)
        source: visible ? "image://art/glow/E6EDFA/CFE0FF/FBE3D6/DCE6FF/E9DDF7" : ""
        fillMode: Image.Stretch
        smooth: true
    }
    Image {  // printing dots, densest at the top like a comic's first panel
        anchors.fill: parent
        visible: T.comic
        sourceSize: Qt.size(16, 16)
        source: visible ? "image://art/dots/" + T.hex(T.m.groundAlt) : ""
        fillMode: Image.Tile
        horizontalAlignment: Image.AlignLeft
        verticalAlignment: Image.AlignTop
    }
}
