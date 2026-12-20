import QtQuick

// Text in the design's voice. `role` sets size, weight and font together.
Text {
    id: root
    property string role: "body"  // title | section | strong | body | read | meta
    property bool quiet: false

    textFormat: Text.PlainText  // what people said may contain < and &
    color: quiet || role === "meta" ? T.muted : T.text
    // Native text is the sharpest at rest; rotated and bouncing text needs the scalable kind.
    renderType: T.comic ? Text.QtRendering : Text.NativeRendering
    font.family: role === "title" || role === "section" ? T.displayFont : role === "read" ? T.readingFont : T.uiFont
    font.pixelSize: {
        switch (role) {
        case "title": return T.m.titlePx
        case "section": return T.m.sectionPx
        case "read": return T.m.readingPx
        case "meta": return T.m.metaPx
        default: return T.m.bodyPx
        }
    }
    font.weight: {
        switch (role) {
        case "title": return T.m.titleWeight
        case "section": return T.m.sectionWeight
        case "strong": return T.comic || T.glass ? Font.DemiBold : Font.Medium
        default: return T.m.bodyWeight
        }
    }
    font.letterSpacing: role === "title" ? T.m.titleTracking : role === "section" ? T.m.titleTracking * 0.4 : 0
    lineHeight: role === "read" ? T.m.readingLeading * 0.86 : role === "title" ? (T.comic ? 0.82 : T.paper ? 0.94 : 1.05) : 1.0
}
