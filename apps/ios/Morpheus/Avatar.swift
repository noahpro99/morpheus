import SwiftUI
import UIKit

/// Pictures already fetched, by the core's key for them.
private let avatarCache = NSCache<NSString, UIImage>()

/// A person's or room's picture, or their first letter on the accent while it is not there. Decorative: the name is
/// always beside it, so it is hidden from accessibility.
struct Avatar: View {
    @Environment(AppModel.self) private var model
    let name: String
    let media: MediaHandle?
    var size: CGFloat = 32
    /// A rounded square of this corner radius instead of a circle (a server on the rail).
    var corner: CGFloat?
    @State private var image: UIImage?

    /// Android's pick (Avatar.kt): Java's String.hashCode of the trimmed name, into the six pairs.
    private var pair: (fill: Color, ink: Color) {
        var h: Int32 = 0
        for unit in name.trimmingCharacters(in: .whitespacesAndNewlines).utf16 { h = h &* 31 &+ Int32(unit) }
        let pairs = model.theme.avatarPairs
        return pairs[Int(h & 0x7fffffff) % pairs.count]
    }

    /// The first letter of the name past any #, @ or space.
    private var letter: String {
        String(name.drop { $0 == "#" || $0 == "@" || $0 == " " }.first ?? "?").uppercased()
    }

    var body: some View {
        ZStack {
            if let image {
                Image(uiImage: image).resizable().scaledToFill()
            } else {
                Rectangle().fill(pair.fill)
                Text(letter)
                    .font(size > 40 ? .title3.bold() : .footnote.bold())
                    .foregroundStyle(pair.ink)
            }
        }
        .frame(width: size, height: size)
        .eases(image != nil)
        .eases(name)
        .clipShape(RoundedRectangle(cornerRadius: corner ?? size / 2))
        .testID("avatar")
        .accessibilityHidden(true)
        .task(id: media?.key()) { await load() }
    }

    private func load() async {
        guard let media else { return }
        let key = media.key() as NSString
        if let hit = avatarCache.object(forKey: key) {
            image = hit
            return
        }
        let pixels = UInt32(size * 3)
        if let data = await media.thumbnail(width: pixels, height: pixels), let picture = UIImage(data: data) {
            avatarCache.setObject(picture, forKey: key)
            image = picture
        }
    }
}
