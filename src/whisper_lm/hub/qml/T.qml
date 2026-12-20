pragma Singleton
import QtQuick

// The chosen design, ready to bind to. Values come from whisper_lm/themes.py.
QtObject {
    readonly property var m: app.theme
    readonly property string name: m.id
    readonly property bool midnight: name === "midnight"
    readonly property bool glass: name === "glass"
    readonly property bool comic: name === "comic"
    readonly property bool paper: name === "paper"
    readonly property bool dark: m.dark

    readonly property color ground: m.ground
    readonly property color surface: m.surface
    readonly property color raised: m.raised
    readonly property color hover: m.hover
    readonly property color line: m.line
    readonly property color controlLine: m.controlLine
    readonly property color text: m.text
    readonly property color muted: m.muted
    readonly property color accent: m.accent
    readonly property color onAccent: m.onAccent
    readonly property color accentText: m.accentText
    readonly property color accentSoft: m.accentSoft
    readonly property color primary: m.primary
    readonly property color onPrimary: m.onPrimary
    readonly property color good: m.good
    readonly property color bad: m.bad
    readonly property color badSoft: m.badSoft
    readonly property color scrim: m.scrim
    readonly property color shadow: m.shadow
    readonly property var tints: m.tints

    readonly property string uiFont: m.uiFont
    readonly property string displayFont: m.displayFont
    readonly property string readingFont: m.readingFont

    readonly property real sheetRadius: m.sheetRadius
    readonly property real cardRadius: m.cardRadius
    readonly property real controlRadius: m.controlRadius
    readonly property real chipRadius: m.chipRadius
    readonly property real stroke: m.stroke
    readonly property bool hardShadow: m.shadowStyle === "hard"
    readonly property bool softShadow: m.shadowStyle === "soft"

    // Motion. Everything animated reads these, so one switch turns it all off.
    readonly property bool moving: app.motion
    readonly property int fast: moving ? m.fastMs : 0
    readonly property int base: moving ? m.baseMs : 0
    readonly property int slow: moving ? m.slowMs : 0
    readonly property var curve: [m.curve[0], m.curve[1], m.curve[2], m.curve[3], 1, 1]
    readonly property real bounce: m.bounce

    function tint(index) { return tints[Math.abs(index) % tints.length] }
    function fade(c, alpha) { return Qt.rgba(c.r, c.g, c.b, c.a * alpha) }
    function hex(c) { return String(c).slice(1) }  // for image://art/... addresses
}
