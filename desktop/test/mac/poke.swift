// Test only: presses keys and moves the mouse like a person would.
import CoreGraphics
import Foundation

func key(_ code: CGKeyCode, _ down: Bool, _ flags: CGEventFlags) {
    let e = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: down)!
    e.type = .flagsChanged
    e.flags = flags
    e.post(tap: .cghidEventTap)
    usleep(30_000)
}
func mouse(_ type: CGEventType, _ p: CGPoint) {
    CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: p, mouseButton: .left)!.post(tap: .cghidEventTap)
    usleep(60_000)
}
let a = CommandLine.arguments
switch a[1] {
case "hold":
    key(59, true, .maskControl)
    key(55, true, [.maskControl, .maskCommand])
    usleep(UInt32(Double(a[2])! * 1_000_000))
    key(55, false, .maskControl)
    key(59, false, [])
case "move", "click":
    let p = CGPoint(x: Double(a[2])!, y: Double(a[3])!)
    mouse(.mouseMoved, CGPoint(x: p.x + 3, y: p.y))
    mouse(.mouseMoved, p)
    if a[1] == "click" {
        usleep(400_000)
        mouse(.leftMouseDown, p)
        mouse(.leftMouseUp, p)
    }
default: exit(2)
}
