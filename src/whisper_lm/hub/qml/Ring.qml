import QtQuick

// Keyboard focus. Only drawn while someone is moving with the keyboard.
Rectangle {
    property bool shown: false
    anchors.fill: parent
    anchors.margins: -3
    visible: shown
    color: "transparent"
    border.width: 2
    border.color: T.comic ? T.text : T.accent
    antialiasing: true
}
