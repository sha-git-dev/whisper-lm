import QtQuick

Image {
    property string name
    property color color: T.text
    property real size: 18
    property real stroke: T.comic ? 2.6 : T.paper ? 1.6 : 1.9

    width: size
    height: size
    sourceSize: Qt.size(Math.ceil(size * Screen.devicePixelRatio), Math.ceil(size * Screen.devicePixelRatio))
    source: name ? "image://art/icon/" + name + "/" + T.hex(color) + "/" + stroke : ""
    asynchronous: false
    smooth: true
}
