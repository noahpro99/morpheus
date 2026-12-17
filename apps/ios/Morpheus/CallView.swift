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
    func setCamera(_ on: Bool) { handle?.setCamera(on: on) }
    func leave() async { await handle?.leave() }
}

/// A call, full screen over the lists: the people as cards (a ring round the one speaking), the controls on glass at the bottom.
struct CallView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @State private var call = CallModel()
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
        .task { await call.join(model.morpheus, roomId: roomId) }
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
        return HStack(spacing: 16) {
            control(muted ? "mic.slash.fill" : "mic.fill", "Mute", on: muted) { call.toggleMute() }
            control(deafened ? "speaker.slash.fill" : "speaker.wave.2.fill", "Deafen", on: deafened) { call.toggleDeafen() }
            Button {
                Haptics.tap()
                Task { await call.leave(); dismiss() }
            } label: {
                Image(systemName: "phone.down.fill").font(.title3)
                    .frame(width: 56, height: 56)
                    .foregroundStyle(model.theme.onDanger)
                    .background(model.theme.danger, in: Circle())
            }
            .accessibilityLabel("Hang up")
            .accessibilityIdentifier("call-hangup")
        }
        .padding(10)
        .glass(in: Capsule())
        .padding(.bottom, 8)
    }

    private func control(_ symbol: String, _ label: String, on: Bool, action: @escaping () -> Void) -> some View {
        Button {
            Haptics.selection()
            action()
        } label: {
            Image(systemName: symbol).font(.title3)
                .frame(width: 56, height: 56)
                .foregroundStyle(on ? model.theme.onAccentSolid : model.theme.text)
                .background(on ? model.theme.accentSolid : model.theme.raised, in: Circle())
        }
        .accessibilityLabel(label)
        .accessibilityAddTraits(on ? .isSelected : [])
    }
}
