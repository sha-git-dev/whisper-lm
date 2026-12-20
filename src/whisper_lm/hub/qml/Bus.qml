pragma Singleton
import QtQuick

// Messages from anywhere to the layers that float above the pages (see App.qml).
QtObject {
    property Item overlay: null  // covers the whole window; flying words and full-screen video live here
    property bool calm: false    // a page is covered, so nothing in it should keep moving

    signal tipOn(Item target, string text)
    signal tipOff(Item target)
    signal toast(string text, bool undo)
    signal ask(var question)  // {title, body, yes, no, danger, run}
    signal chooseDesign(string name, Item from)
}
