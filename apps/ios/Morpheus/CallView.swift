import AVKit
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
    private let micPump = MicPump()
    var micFrames: UInt64 { micPump.frames }

    func join(_ morpheus: Morpheus, roomId: String) async {
        callSetAppMic(available: MicPump.canCapture())
        let bridge = CallBridge { [weak self] snapshot in
            self?.latest.push(snapshot) { self?.snapshot = $0; if $0.phase == .connected { self?.micPump.start() } else if $0.phase == .ended { self?.micPump.stop() } }
        }
        do { handle = try await morpheus.joinCall(roomId: roomId, listener: bridge) } catch { failed = "\(error)" }
    }

    func toggleMute() { handle?.toggleMute() }
    func toggleDeafen() { handle?.toggleDeafen() }
    var cameraOn: Bool { snapshot?.camera ?? false }
    func setCamera(_ on: Bool) { handle?.setCamera(on: on) }
    func frame(_ feed: String) -> VideoFrame? { handle?.frame(feed: feed) }
    func hasVideo() -> Bool { snapshot?.cards.contains { $0.feed != nil } ?? false }
    func leave() async { micPump.stop(); await handle?.leave() }
}

/// A call, full screen over the lists: the people as cards (a ring round the one speaking), the controls on glass at the bottom.
struct CallView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @State private var call = CallModel()
    @State private var pip = CallPip()
    @State private var more = false
    @State private var settings = false
    @State private var inviting = false
    @Environment(\.scenePhase) private var phase
    let roomId: String
    let title: String

    var body: some View {
        VStack(spacing: 0) {
            ScrollView {
                VStack(spacing: 4) {
                    Spacer(minLength: 0)
                    Text(title).font(.headline).foregroundStyle(model.theme.text)
                    TimelineView(.periodic(from: .now, by: 1)) { _ in Text(status + debugMic) }.font(.footnote).foregroundStyle(model.theme.muted)
                        .testID("call-status")
                        .padding(.bottom, 16)
                    LazyVGrid(columns: [GridItem(.adaptive(minimum: 140), spacing: 12)], spacing: 12) {
                        ForEach(call.snapshot?.cards ?? [], id: \.key) { card in tile(card).transition(.opacity.combined(with: .scale(scale: 0.96))) }
                    }
                    .animation(.easeOut(duration: 0.25), value: (call.snapshot?.cards ?? []).map(\.key))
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
        .testID("call")
    }

    /// The e2e driver reads the mic pump from the status line (#531): frames the model cleaned and sent, and frames the pump handed over.
    private var debugMic: String {
        #if DEBUG
        return " mic-frames \(callMicFramesCleaned()) pump \(call.micFrames) src \(MicPump.tone ? "tone" : "mic")"
        #else
        return ""
        #endif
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
            if let feed = card.feed { VideoCardTile(feed: feed, name: card.name, speaking: card.speaking, streamMuted: card.streamMuted, call: call, pip: pip) } else { personTile(card) }
        }
        // Who watches a shared screen, as faces in its top-right corner (#1069), the read receipts' faces; there when the share is.
        .overlay(alignment: .topTrailing) {
            if card.kind == .screen || card.kind == .unwatchedScreen { WatcherFaces(card: card).padding(8) }
        }
    }

    private func personTile(_ card: CallCard) -> some View {
        VStack(spacing: 8) {
            Avatar(name: card.name, media: card.avatar, size: 72)
                .overlay(Circle().strokeBorder(Color.green, lineWidth: card.speaking ? 3 : 0).padding(-4))
                .animation(.easeOut(duration: 0.2), value: card.speaking)
            HStack(spacing: 4) {
                Text(card.name).font(.subheadline).foregroundStyle(model.theme.text).lineLimit(1)
                // A small copy of the game icon right after the name.
                GameBadge(userId: card.userId, size: 14, id: "card-game-name-\(card.name)", tint: model.theme.text)
            }
        }
        .frame(maxWidth: .infinity, minHeight: 132)
        .background(model.theme.raised, in: RoundedRectangle(cornerRadius: 20, style: .continuous))
        // The game they play: the icon in the bottom right corner.
        .overlay(alignment: .bottomTrailing) { GameBadge(userId: card.userId, size: 26, id: "card-game-\(card.name)", tint: model.theme.text).padding(8) }
        .accessibilityElement(children: .combine)
        .testID("call-card")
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
            OutputPicker(item: def.row("call-speaker"))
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
            .testID(hangUp.id)
        }
        .padding(10)
        .glass(in: Capsule())
        .padding(.bottom, 8)
        // The sheet's handle (Android's persistent bottom sheet, #932): a tap or a swipe up on it brings the rest of the call's controls.
        .overlay(alignment: .top) {
            Capsule().fill(model.theme.muted.opacity(0.6)).frame(width: 36, height: 5)
                .frame(width: 120, height: 44).contentShape(Rectangle())
                .offset(y: -34)
                .onTapGesture { Haptics.tap(); more = true } // lint-ok: the handle's swipe and tap are one control, its accessibility action opens More
                .gesture(DragGesture(minimumDistance: 12).onEnded { if $0.translation.height < 0 { Haptics.commit(); more = true } })
                .accessibilityElement(children: .ignore)
                .accessibilityLabel("More call controls")
                .accessibilityAddTraits(.isButton)
                .accessibilityAction { more = true }
                .testID("call-more-handle")
        }
        .sheet(isPresented: $more) { moreSheet }
        .sheet(isPresented: $settings) { VoicePage().environment(model).presentationDetents([.large]) }
        .sheet(isPresented: $inviting) { InvitePeopleSheet(roomId: roomId).environment(model).presentationDetents([.large]) }
    }

    /// What a swipe up on the handle reveals, top down as the core lists it (`call-more`): the duration, Call settings, Invite to call, Flip camera while the
    /// camera is on, and the connection's quality. (Open chat is not here: the call is not a sheet over the chat on iPhone yet.)
    private var moreSheet: some View {
        let def = coreScreen("call", flags: moreFlags).part("call-more")
        return List {
            ForEach(def.topDown, id: \.id) { item in
                switch item.id {
                case "call-vc-timer":
                    TimelineView(.periodic(from: .now, by: 1)) { _ in Text(status) }.foregroundStyle(model.theme.text).testID(item.id)
                case "call-settings":
                    Button { more = false; settings = true } label: { Label(item.label, systemImage: CoreIcons.symbol(item.icon)) }.testID(item.id)
                case "call-invite-button":
                    Button { more = false; inviting = true } label: { Label(item.label, systemImage: CoreIcons.symbol(item.icon)) }.testID(item.id)
                case "call-camera-flip":
                    Button { CameraFeed.shared.flip() } label: { Label(item.label, systemImage: "camera.rotate") }.testID(item.id)
                case "call-signal":
                    SignalRow(item: item, live: call.snapshot?.phase == .connected)
                default: EmptyView()
                }
            }
        }
        .scrollContentBackground(.hidden)
        .background(model.theme.surface)
        .presentationDetents([.medium])
    }

    private var moreFlags: [String] {
        var flags: [String] = []
        if call.cameraOn { flags.append("camera-on") }
        if CameraFeed.shared.canFlip { flags.append("can-flip-camera") }
        return flags
    }

    private func control(_ symbol: String, _ item: ScreenItem, on: Bool, action: @escaping () -> Void) -> some View {
        Button {
            Haptics.selection()
            action()
        } label: {
            Image(systemName: symbol).font(.title3)
                .contentTransition(.symbolEffect(.replace))
                .frame(width: 56, height: 56)
                .foregroundStyle(on ? model.theme.onAccentSolid : model.theme.text)
                .background(on ? model.theme.accentSolid : model.theme.raised, in: Circle())
                .animation(.easeOut(duration: 0.2), value: on)
        }
        .accessibilityLabel(item.label)
        .testID(item.id)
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
    /// A share with sound that I muted for myself (#1061): a red muted speaker beside its name, the alert red of every mute by me (#763), fading in and out.
    let streamMuted: Bool
    let call: CallModel
    let pip: CallPip
    @State private var image: UIImage?
    @State private var seq: UInt64 = 0

    var body: some View {
        ZStack(alignment: .bottomLeading) {
            model.theme.raised
            if let image { Image(uiImage: image).resizable().scaledToFill().accessibilityHidden(true) } else { ProgressView() }
            HStack(spacing: 6) {
                Text(name).font(.footnote.bold())
                if streamMuted {
                    Image(systemName: "speaker.slash.fill").font(.footnote).foregroundStyle(.red).accessibilityHidden(true)
                        .transition(.opacity)
                }
            }
            .padding(.horizontal, 8).padding(.vertical, 4)
            .glass(in: Capsule()).padding(8)
            .animation(.easeOut(duration: 0.2), value: streamMuted)
        }
        .aspectRatio(16 / 9, contentMode: .fit)
        .clipShape(RoundedRectangle(cornerRadius: 20, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: 20, style: .continuous).strokeBorder(Color.green, lineWidth: speaking ? 3 : 0))
        .animation(.easeOut(duration: 0.2), value: speaking)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(name) video")
        .accessibilityValue(streamMuted ? "Stream muted" : "")
        .testID("call-video")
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

/// Where the call's sound goes: the system's route picker (Android's output sheet, #932), as the bar's Speaker control.
private struct OutputPicker: View {
    @Environment(AppModel.self) private var model
    let item: ScreenItem

    var body: some View {
        RoutePickerButton(tint: UIColor(model.theme.text))
            .frame(width: 56, height: 56)
            .background(model.theme.raised, in: Circle())
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(item.label)
            .accessibilityAddTraits(.isButton)
            .testID(item.id)
    }
}

private struct RoutePickerButton: UIViewRepresentable {
    let tint: UIColor

    func makeUIView(context _: Context) -> AVRoutePickerView {
        let picker = AVRoutePickerView()
        picker.activeTintColor = tint
        picker.tintColor = tint
        picker.prioritizesVideoDevices = false
        return picker
    }

    func updateUIView(_ view: AVRoutePickerView, context _: Context) { view.tintColor = tint }
}

/// The connection's quality (Android's `SignalBars`, #440): bars, and its words; asked about once a second while connected.
private struct SignalRow: View {
    @Environment(AppModel.self) private var model
    let item: ScreenItem
    let live: Bool
    @State private var signal = callConnectionSignal()

    var body: some View {
        HStack(spacing: 12) {
            Image(systemName: "cellularbars", variableValue: Double(signal.bars) / 4).foregroundStyle(model.theme.accent).accessibilityHidden(true)
            Text(item.label)
            Spacer()
            if signal.quality != "unknown" { Text(signal.tooltip).font(.footnote).foregroundStyle(model.theme.muted).testID("call-signal-detail") }
        }
        .accessibilityElement(children: .combine)
        .testID(item.id)
        .task(id: live) {
            while live, !Task.isCancelled {
                signal = callConnectionSignal()
                try? await Task.sleep(for: .seconds(1))
            }
        }
    }
}
