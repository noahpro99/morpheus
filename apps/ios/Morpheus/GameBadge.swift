import SwiftUI

/// The game someone in voice is playing (#1057): read from their status by the core (only "Playing <game>"), asked again every 20 s while a
/// call shows them, and the game's icon (Steam's public image, kept on the disk by the core) decoded once per game.
@Observable
@MainActor
final class Games {
    static let shared = Games()
    private(set) var playing: [String: PlayingGame?] = [:]
    private(set) var icons: [UInt32: UIImage] = [:]
    private var iconsAsked: Set<UInt32> = []

    /// Keeps `userId`'s game up to date for as long as the caller's task lives.
    func watch(_ userId: String, _ morpheus: Morpheus) async {
        while !Task.isCancelled {
            let game = try? await morpheus.playingGame(userId: userId)
            playing[userId] = .some(game)
            if let game = playing[userId] ?? nil, game.appId != 0 { await wantIcon(game.appId, morpheus) }
            try? await Task.sleep(for: .seconds(20))
        }
    }

    private func wantIcon(_ appId: UInt32, _ morpheus: Morpheus) async {
        guard iconsAsked.insert(appId).inserted else { return }
        if let bytes = try? await morpheus.gameIcon(appId: appId), let image = UIImage(data: bytes) { icons[appId] = image } else { iconsAsked.remove(appId) }
    }
}

/// The icon of the game `userId` is playing, or nothing when their status is not "Playing <game>": the game's own picture (cropped square,
/// rounded), else a controller glyph, fading in.
struct GameBadge: View {
    @Environment(AppModel.self) private var model
    let userId: String
    let size: CGFloat
    let id: String
    var tint: Color = .white
    private let games = Games.shared

    var body: some View {
        Group {
            if let game = games.playing[userId] ?? nil {
                Group {
                    if let picture = games.icons[game.appId] {
                        Image(uiImage: picture).resizable().scaledToFill().frame(width: size, height: size)
                            .clipShape(RoundedRectangle(cornerRadius: size / 4, style: .continuous))
                    } else {
                        Image(systemName: "gamecontroller.fill").resizable().scaledToFit().foregroundStyle(tint).frame(width: size * 0.8, height: size)
                    }
                }
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(game.tooltip)
                .testID(id)
                .transition(.opacity)
            }
        }
        .animation(.easeOut(duration: 0.25), value: (games.playing[userId] ?? nil) != nil)
        .task(id: userId) { await games.watch(userId, model.morpheus) }
    }
}
