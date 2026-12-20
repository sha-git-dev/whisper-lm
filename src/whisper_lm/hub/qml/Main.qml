import QtQuick
import QtQuick.Window

Window {
    id: win
    width: 1080
    height: 740
    minimumWidth: 480
    minimumHeight: 520
    title: "WhisperLM"
    color: frame.glass ? "transparent" : T.ground
    flags: Qt.Window | Qt.FramelessWindowHint | Qt.WindowMinMaxButtonsHint | Qt.WindowSystemMenuHint
    onClosing: meetings.releaseMedia()

    App {
        width: win.width  // bound rather than anchored, so it has a size before the window is first shown
        height: win.height
    }
}
