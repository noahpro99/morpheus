import UIKit

/// The SF Symbols the first screens draw, looked up once at launch on a background queue (#1053). A symbol's first lookup reads the system's symbol
/// catalog from disk, and when SwiftUI did it during a layout pass the main thread waited for the whole read (on a CI runner's cold disk, tens of
/// seconds, so no tap or accessibility query was answered). The catalog is shared by the process, so the lookups here leave the main thread's ones cached.
enum SymbolWarmup {
    private static let names = [
        "bell", "bell.slash.fill", "bubble.left", "bubble.left.and.bubble.right", "checkmark", "checkmark.circle.fill", "chevron.backward",
        "chevron.down", "chevron.right", "face.smiling", "globe", "key", "link", "lock.fill", "magnifyingglass", "minus", "number", "paintpalette",
        "phone.down.fill", "pin.fill", "play.fill", "plus", "person.crop.circle", "person.2", "gearshape", "lock", "lock.open", "mic", "mic.slash",
        "xmark", "xmark.circle.fill", "arrow.up", "ellipsis", "at", "shield", "square.and.arrow.up", "info.circle", "lock.shield", "eye.slash",
    ]

    static func start() {
        DispatchQueue.global(qos: .userInitiated).async {
            let start = Date()
            let loaded = names.compactMap { UIImage.init(systemName: $0) }.count // (the images themselves are not kept)
            _ = loaded
            Marks.mark("symbols warmed in \(Int(Date().timeIntervalSince(start) * 1000)) ms (off main)")
        }
    }
}
