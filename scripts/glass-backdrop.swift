// A full-screen window of 1-point red and blue stripes below every normal window, for scripts/glass-check.sh (#1054):
// what a blurred glass window over it must smooth out. Runs until killed.
import Cocoa

final class Stripes: NSView {
    override func draw(_ dirtyRect: NSRect) {
        let red = NSColor(srgbRed: 1, green: 0, blue: 0, alpha: 1)
        let blue = NSColor(srgbRed: 0, green: 0, blue: 1, alpha: 1)
        var x = dirtyRect.minX.rounded(.down)
        var i = Int(x)
        while x < dirtyRect.maxX {
            (i % 2 == 0 ? red : blue).setFill()
            NSRect(x: x, y: dirtyRect.minY, width: 1, height: dirtyRect.height).fill()
            x += 1
            i += 1
        }
    }
}

let app = NSApplication.shared
app.setActivationPolicy(.accessory)
let frame = NSScreen.main!.frame
let window = NSWindow(contentRect: frame, styleMask: .borderless, backing: .buffered, defer: false)
window.level = NSWindow.Level(rawValue: Int(CGWindowLevelForKey(.desktopIconWindow)))
window.isOpaque = true
window.contentView = Stripes(frame: frame)
window.orderFrontRegardless()
print("backdrop: \(frame.width)x\(frame.height) points")
fflush(stdout)
app.run()
