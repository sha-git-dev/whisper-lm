import QtQuick

// A small picture of a design, drawn with that design's own colours, shapes and layout.
Item {
    id: root
    property var look: ({})
    property real u: width / 120  // the sketch is laid out on 120 x 78 units
    height: width * 78 / 120

    component Bar: Rectangle { property real tone: 1; radius: Math.min(height / 2, root.look.controlRadius); opacity: tone }

    Rectangle {
        anchors.fill: parent
        radius: root.look.squareWindow ? 2 : Math.max(5, 7 * root.u)
        color: root.look.ground
        border.width: 1
        border.color: root.look.dark ? "#33FFFFFF" : "#33000000"
        clip: true

        Image {
            visible: root.look.id === "glass"
            anchors { fill: parent; margins: 1 }
            sourceSize: Qt.size(80, 52)
            source: visible ? "image://art/glow/E6EDFA/CFE0FF/FBE3D6/DCE6FF/E9DDF7" : ""
            opacity: 0.9
        }

        Item {  // Midnight: sidebar and sheet
            visible: root.look.id === "midnight"
            anchors.fill: parent
            Repeater {
                model: 3
                Bar { x: 7 * root.u; y: (16 + index * 9) * root.u; width: 18 * root.u; height: 3 * root.u; color: index ? root.look.muted : root.look.text; tone: index ? 0.4 : 0.9 }
            }
            Rectangle {
                x: 32 * root.u; y: 8 * root.u; width: 83 * root.u; height: 65 * root.u; radius: 5 * root.u
                color: root.look.surface; border.width: 1; border.color: root.look.line
                Bar { x: 8 * root.u; y: 8 * root.u; width: 34 * root.u; height: 5 * root.u; color: root.look.text }
                Repeater {
                    model: 10
                    Rectangle { x: (48 + index * 3) * root.u; y: (13 - h) * root.u; property real h: [3, 5, 2, 7, 4, 8, 5, 3, 6, 9][index]; width: 2 * root.u; height: h * root.u; color: root.look.accent }
                }
                Repeater {
                    model: 4
                    Bar { x: 8 * root.u; y: (23 + index * 10) * root.u; width: [62, 48, 66, 40][index] * root.u; height: 3 * root.u; color: root.look.muted; tone: 0.5 }
                }
            }
        }
        Item {  // Glass: cards and a dock
            visible: root.look.id === "glass"
            anchors.fill: parent
            Rectangle { x: 10 * root.u; y: 10 * root.u; width: 60 * root.u; height: 26 * root.u; radius: 6 * root.u; color: root.look.raised
                Bar { x: 6 * root.u; y: 6 * root.u; width: 24 * root.u; height: 7 * root.u; color: root.look.text }
                Bar { x: 6 * root.u; y: 17 * root.u; width: 34 * root.u; height: 3 * root.u; color: root.look.muted; tone: 0.5 }
            }
            Rectangle { x: 75 * root.u; y: 10 * root.u; width: 35 * root.u; height: 26 * root.u; radius: 6 * root.u; color: root.look.raised
                Rectangle { x: 8 * root.u; y: 8 * root.u; width: 10 * root.u; height: width; radius: width / 2; color: root.look.accent }
            }
            Rectangle { x: 10 * root.u; y: 41 * root.u; width: 100 * root.u; height: 12 * root.u; radius: 5 * root.u; color: root.look.raised; opacity: 0.8 }
            Rectangle { x: 34 * root.u; y: 59 * root.u; width: 52 * root.u; height: 13 * root.u; radius: height / 2; color: "#F4FFFFFF"
                Repeater { model: 4; Rectangle { x: (7 + index * 11) * root.u; y: 4.5 * root.u; width: 4 * root.u; height: width; radius: width / 2; color: index ? root.look.muted : root.look.accent } }
            }
        }
        Item {  // Comic: tabs and a speech bubble
            visible: root.look.id === "comic"
            anchors.fill: parent
            Repeater {
                model: 3
                Rectangle { x: (9 + index * 24) * root.u; y: (index ? 10 : 7) * root.u; width: 22 * root.u; height: 16 * root.u; radius: 4 * root.u; color: index ? root.look.tints[index] : "#FFFFFF"; border.width: Math.max(1.5, 1.4 * root.u); border.color: root.look.line }
            }
            Rectangle { x: 8 * root.u; y: 21 * root.u; width: 105 * root.u; height: 53 * root.u; radius: 5 * root.u; color: root.look.line }
            Rectangle { x: 5 * root.u; y: 18 * root.u; width: 105 * root.u; height: 53 * root.u; radius: 5 * root.u; color: "#FFFFFF"; border.width: Math.max(1.5, 1.4 * root.u); border.color: root.look.line
                Rectangle { x: 17 * root.u; y: 28 * root.u; width: 9 * root.u; height: width; rotation: 45; color: root.look.tints[1]; border.width: Math.max(1.5, 1.4 * root.u); border.color: root.look.line }
                Rectangle { x: 8 * root.u; y: 9 * root.u; width: 56 * root.u; height: 25 * root.u; radius: 7 * root.u; color: root.look.tints[1]; border.width: Math.max(1.5, 1.4 * root.u); border.color: root.look.line
                    Bar { x: 7 * root.u; y: 7 * root.u; width: 40 * root.u; height: 3.4 * root.u; color: root.look.text }
                    Bar { x: 7 * root.u; y: 14 * root.u; width: 28 * root.u; height: 3.4 * root.u; color: root.look.text }
                }
                Rectangle { x: 73 * root.u; y: 13 * root.u; width: 22 * root.u; height: 15 * root.u; radius: 4 * root.u; rotation: 8; color: root.look.accent; border.width: Math.max(1.5, 1.4 * root.u); border.color: root.look.line }
            }
        }
        Item {  // Paper: masthead, rules and columns
            visible: root.look.id === "paper"
            anchors.fill: parent
            Bar { x: 40 * root.u; y: 7 * root.u; width: 40 * root.u; height: 5 * root.u; radius: 0; color: root.look.text }
            Rectangle { x: 10 * root.u; y: 16 * root.u; width: 100 * root.u; height: Math.max(1.5, 1.2 * root.u); color: root.look.text }
            Rectangle { x: 10 * root.u; y: 24 * root.u; width: 100 * root.u; height: 1; color: root.look.text }
            Rectangle { x: 10 * root.u; y: 31 * root.u; width: 76 * root.u; height: 6 * root.u; color: root.look.text }
            Rectangle { x: 10 * root.u; y: 40 * root.u; width: 48 * root.u; height: 6 * root.u; color: root.look.text }
            Repeater {
                model: 3
                Item {
                    x: 10 * root.u; y: (53 + index * 8) * root.u
                    Rectangle { width: 100 * root.u; height: 1; color: root.look.line }
                    Rectangle { y: 3 * root.u; width: 12 * root.u; height: 2 * root.u; color: root.look.accent }
                    Rectangle { x: 20 * root.u; y: 3 * root.u; width: [72, 58, 66][index] * root.u; height: 2 * root.u; color: root.look.muted; opacity: 0.6 }
                }
            }
        }
    }
}
