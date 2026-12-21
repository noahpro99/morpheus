import SwiftUI

final class CallBridge: CallListener, @unchecked Sendable {
    let handler: @Sendable (CallSnapshot) -> Void
    init(_ handler: @escaping @Sendable (CallSnapshot) -> Void) { self.handler = handler }
    func onCall(snapshot: CallSnapshot) { handler(snapshot) }
}

@Observable
@MainActor
final class CallModel {
    var snapshot: CallSnapshot?
    var failed: String?
    private var handle: CallHandle?
    nonisolated private let latest = Latest<CallSnapshot>()

    func join(_ morpheus: Morpheus, roomId: String) async {
        let bridge = CallBridge { [weak self] snapshot in
            self?.latest.push(snapshot) { self?.snapshot = $0 }
        }
        do { handle = try await morpheus.joinCall(roomId: roomId, listener: bridge) } catch { failed = "\(error)" }
    }

    func toggleMute() { handle?.toggleMute() }
    func toggleDeafen() { handle?.toggleDeafen() }
    var cameraOn: Bool { snapshot?.camera ?? false }
    func setCamera(_ on: Bool) { handle?.setCamera(on: on) }
    func frame(_ feed: String) -> VideoFrame? { handle?.frame(feed: feed) }
    func hasVideo() -> Bool { snapshot?.cards.contains { $0.feed != nil } ?? false }
    func leave() async { await handle?.leave() }
}

/// A call, full screen over the lists: the people as cards (a ring round the one speaking), the controls on glass at the bottom.
struct CallView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @State private var call = CallModel()
    @State private var pip = CallPip()
    @Environment(\.scenePhase) private var phase
    let roomId: String
    let title: String

    var body: some View {
        VStack(spacing: 0) {
            ScrollView {
                VStack(spacing: 4) {
                    Spacer(minLength: 0)
                    Text(title).font(.headline).foregroundStyle(model.theme.text)
                    TimelineView(.periodic(from: .now, by: 1)) { _ in Text(status) }.font(.footnote).foregroundStyle(model.theme.muted)
                        .accessibilityIdentifier("call-status")
                        .padding(.bottom, 16)
                    LazyVGrid(columns: [GridItem(.adaptive(minimum: 140), spacing: 12)], spacing: 12) {
                        ForEach(call.snapshot?.cards ?? [], id: \.key) { card in tile(card) }
                    }
                }
                .padding(16)
                .containerRelativeFrame(.vertical, alignment: .bottom) { length, _ in length }
            }
            .defaultScrollAnchor(.bottom)
            controls
        }
        .background(model.theme.surface)
        .background(PipHost(pip: pip).frame(width: 1, height: 1).opacity(0.01))
        .task { pip.setUp() }
        .task {
            // With no video in the call the floating window shows who is speaking, never an empty window; video replaces it once it arrives.
            while !Task.isCancelled {
                if !call.hasVideo(), let cards = call.snapshot?.cards, let card = cards.first(where: \.speaking) ?? cards.first {
                    var picture: UIImage?
                    if let data = await card.avatar?.thumbnail(width: 280, height: 280) { picture = UIImage(data: data) }
                    pip.show(CallPip.card(title: title, name: card.name, picture: picture, colours: .init(accent: UIColor(model.theme.accentSolid), ink: UIColor(model.theme.text), background: UIColor(model.theme.background))))
                }
                try? await Task.sleep(for: .milliseconds(700))
            }
        }
        .onChange(of: phase) { _, now in if now == .background { pip.start() } else if now == .active { pip.stop() } }
        .task { await call.join(model.morpheus, roomId: roomId) }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("call")
    }

    private var status: String {
        if let failed = call.failed ?? call.snapshot?.error { return failed }
        switch call.snapshot?.phase {
        case .connected:
            return callTimer(nowMs: UInt64(Date().timeIntervalSince1970 * 1000), startedMs: call.snapshot?.startedMs) ?? "Connected"
        case .ended: return "Call ended"
        case .failed: return "Could not join"
        default: return "Connecting"
        }
    }

    private func tile(_ card: CallCard) -> some View {
        Group {
            if let feed = card.feed { VideoCardTile(feed: feed, name: card.name, speaking: card.speaking, call: call, pip: pip) } else { personTile(card) }
        }
    }

    private func personTile(_ card: CallCard) -> some View {
        VStack(spacing: 8) {
            Avatar(name: card.name, media: card.avatar, size: 72)
                .overlay(Circle().strokeBorder(Color.green, lineWidth: card.speaking ? 3 : 0).padding(-4))
            Text(card.name).font(.subheadline).foregroundStyle(model.theme.text).lineLimit(1)
        }
        .frame(maxWidth: .infinity, minHeight: 132)
        .background(model.theme.raised, in: RoundedRectangle(cornerRadius: 20, style: .continuous))
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("call-card")
    }

    private var controls: some View {
        let muted = call.snapshot?.muted ?? false
        let deafened = call.snapshot?.deafened ?? false
        // The bar's controls, their order, ids and words are the core's (#963, `call`); the sharing, speaker, settings, invite, chat, flip and signal rows of the
        // sheet under it are not on iPhone yet. The app keeps what each control holds (muted, deafened, camera on).
        let def = coreScreen("call", flags: call.snapshot?.canSendVideo == true ? ["can-video"] : [])
        let hangUp = def.row("call-hangup")
        return HStack(spacing: 16) {
            control(muted ? "mic.slash.fill" : "mic.fill", def.row("call-mute"), on: muted) { call.toggleMute() }
            control(CoreIcons.symbol(def.row("call-deafen").icon), def.row("call-deafen"), on: deafened) { call.toggleDeafen() }
            if call.snapshot?.canSendVideo == true {
                control(call.cameraOn ? "video.fill" : "video.slash.fill", def.row("call-camera"), on: call.cameraOn) { call.setCamera(!call.cameraOn) }
            }
            Button {
                Haptics.tap()
                Task { await call.leave(); dismiss() }
            } label: {
                Image(systemName: "phone.down.fill").font(.title3)
                    .frame(width: 56, height: 56)
                    .foregroundStyle(model.theme.onDanger)
                    .background(model.theme.danger, in: Circle())
            }
            .accessibilityLabel(hangUp.label)
            .accessibilityIdentifier(hangUp.id)
        }
        .padding(10)
        .glass(in: Capsule())
        .padding(.bottom, 8)
    }

    private func control(_ symbol: String, _ item: ScreenItem, on: Bool, action: @escaping () -> Void) -> some View {
        Button {
            Haptics.selection()
            action()
        } label: {
            Image(systemName: symbol).font(.title3)
                .frame(width: 56, height: 56)
                .foregroundStyle(on ? model.theme.onAccentSolid : model.theme.text)
                .background(on ? model.theme.accentSolid : model.theme.raised, in: Circle())
        }
        .accessibilityLabel(item.label)
        .accessibilityIdentifier(item.id)
        .accessibilityAddTraits(on ? .isSelected : [])
    }
}

/// Someone's camera or a shared screen: the core's latest picture, polled while it is on screen, in a tile of a fixed 16:9 shape (it never
/// changes size as pictures arrive). The same pictures go to the picture-in-picture window.
struct VideoCardTile: View {
    @Environment(AppModel.self) private var model
    let feed: String
    let name: String
    let speaking: Bool
    let call: CallModel
    let pip: CallPip
    @State private var image: UIImage?
    @State private var seq: UInt64 = 0

    var body: some View {
        ZStack(alignment: .bottomLeading) {
            model.theme.raised
            if let image { Image(uiImage: image).resizable().scaledToFill().accessibilityHidden(true) } else { ProgressView() }
            Text(name).font(.footnote.bold()).padding(.horizontal, 8).padding(.vertical, 4)
                .glass(in: Capsule()).padding(8)
        }
        .aspectRatio(16 / 9, contentMode: .fit)
        .clipShape(RoundedRectangle(cornerRadius: 20, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: 20, style: .continuous).strokeBorder(Color.green, lineWidth: speaking ? 3 : 0))
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(name) video")
        .accessibilityIdentifier("call-video")
        .task {
            while !Task.isCancelled {
                if let frame = call.frame(feed), frame.seq != seq, let picture = UIImage(data: frame.jpeg) {
                    seq = frame.seq
                    image = picture
                    pip.show(picture)
                }
                try? await Task.sleep(for: .milliseconds(66))
            }
        }
    }
}
