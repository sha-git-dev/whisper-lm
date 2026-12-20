import QtQuick
import QtQuick.Templates as C

// Drop-down list. `options` is [{value, label}].
C.ComboBox {
    id: root
    property var options: []
    property var value
    signal picked(var value)

    model: options
    textRole: "label"
    valueRole: "value"
    currentIndex: options.findIndex(o => o.value === value)
    onActivated: index => {
        const chosen = options[index].value
        // The list would otherwise keep showing a choice the app turned down.
        currentIndex = Qt.binding(() => options.findIndex(o => o.value === value))
        root.picked(chosen)
    }
    implicitWidth: 240
    implicitHeight: T.comic ? 42 : T.glass ? 38 : 36
    leftPadding: T.paper ? 10 : 14
    rightPadding: 36
    Accessible.name: displayText

    background: Plate {
        radius: T.controlRadius
        shadowed: T.hardShadow
        lift: root.down ? 0 : 0.75
        fill: root.hovered || root.down ? T.hover : T.paper ? "transparent" : T.midnight ? T.raised : "#FFFFFF"
        lineColor: root.visualFocus ? T.accent : root.hovered && !T.comic ? T.muted : T.controlLine
        Ring { shown: root.visualFocus; radius: T.controlRadius }
    }
    contentItem: Txt {
        text: root.displayText
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideRight
        font.weight: T.comic || T.glass ? Font.DemiBold : Font.Medium
    }
    indicator: Icon {
        name: "down"
        size: 15
        color: T.muted
        x: parent.width - width - 13
        y: (parent.height - height) / 2
        rotation: root.popup.visible ? 180 : 0
        Behavior on rotation { Ease { duration: T.fast } }
    }
    delegate: C.ItemDelegate {
        id: option
        required property var modelData
        required property int index
        width: ListView.view.width
        implicitHeight: T.comic ? 38 : 36
        highlighted: root.highlightedIndex === index
        Accessible.name: modelData.label
        contentItem: Txt {
            leftPadding: 10
            rightPadding: 28
            text: option.modelData.label
            verticalAlignment: Text.AlignVCenter
            elide: Text.ElideRight
            font.weight: root.currentIndex === option.index ? Font.DemiBold : T.m.bodyWeight
        }
        background: Rectangle { radius: Math.max(0, T.controlRadius - 3); color: option.highlighted ? T.hover : "transparent" }
        Icon { visible: root.currentIndex === option.index; name: "check"; size: 15; color: T.accentText; anchors { right: parent.right; rightMargin: 9; verticalCenter: parent.verticalCenter } }
    }
    popup: Pop {
        y: root.height + 6
        width: Math.max(root.width, 200)
        height: Math.min(contentItem.implicitHeight + topPadding + bottomPadding, 320)
        originX: 0
        transformOrigin: Item.Top
        contentItem: ListView {
            implicitHeight: contentHeight
            clip: true
            model: root.popup.visible ? root.delegateModel : null
            currentIndex: root.highlightedIndex
            boundsBehavior: Flickable.StopAtBounds
            C.ScrollBar.vertical: Slim { }
        }
    }
}
