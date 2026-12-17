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

    var body: some View {
        ZStack {
            if let image {
                Image(uiImage: image).resizable().scaledToFill()
            } else {
                Rectangle().fill(model.theme.accentSolid)
                Text(String(name.trimmingCharacters(in: .whitespaces).first ?? "?").uppercased())
                    .font(size > 40 ? .title3.bold() : .footnote.bold())
                    .foregroundStyle(model.theme.onAccentSolid)
            }
        }
        .frame(width: size, height: size)
        .clipShape(RoundedRectangle(cornerRadius: corner ?? size / 2))
        .accessibilityIdentifier("avatar")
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
