pragma Singleton
import QtQuick

// The space a page has, set by App.qml from the navigation in use.
QtObject {
    property real width: 800
    property real height: 600
    property real padX: 30   // side margins of a column of text
    property real edge: 30   // side margins when a page wants all the width
    property real padTop: 26
    property real padBottom: 28
    property real toastLift: 26
    readonly property real inner: width - padX * 2
    readonly property bool narrow: inner < 640
    readonly property bool tiny: inner < 440
}
