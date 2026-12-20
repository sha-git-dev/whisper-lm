import QtQuick

// Quick design switch, opened from the top of the window.
Pop {
    id: root
    width: 306
    focus: true
    onAboutToShow: app.loadDesigns()
    contentItem: Column {
        spacing: 2
        Repeater {
            model: app.themes
            Item {
                id: row
                required property var modelData
                readonly property bool here: T.name === modelData.id
                width: parent.width
                height: 72
                activeFocusOnTab: true
                Accessible.role: Accessible.RadioButton
                Accessible.name: modelData.name
                Accessible.checked: here
                Keys.onReturnPressed: pick()
                Keys.onSpacePressed: pick()
                function pick() {
                    root.close()
                    Bus.chooseDesign(modelData.id, root.parent)
                }
                Rectangle {
                    anchors.fill: parent
                    radius: T.paper ? 0 : T.controlRadius
                    color: area.containsMouse || row.activeFocus ? T.hover : "transparent"
                }
                DesignCard { id: pic; x: 8; y: 9; width: 84; look: row.modelData }
                Column {
                    anchors { left: pic.right; leftMargin: 13; right: parent.right; rightMargin: 30; verticalCenter: parent.verticalCenter }
                    spacing: 2
                    Txt { role: "strong"; text: row.modelData.name; font.family: row.modelData.displayFont; font.pixelSize: 16 }
                    Txt { role: "meta"; text: row.modelData.blurb; width: parent.width; wrapMode: Text.WordWrap; maximumLineCount: 2; elide: Text.ElideRight; font.pixelSize: 12 }
                }
                Icon { visible: row.here; name: "check"; size: 16; color: T.accentText; anchors { right: parent.right; rightMargin: 10; verticalCenter: parent.verticalCenter } }
                MouseArea { id: area; anchors.fill: parent; hoverEnabled: true; onClicked: row.pick() }
            }
        }
    }
}
