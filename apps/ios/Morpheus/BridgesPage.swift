import SwiftUI

/// Settings > Bridges (#1003, Android's `BridgesScreen`, #107): connect Discord, WhatsApp, Telegram, Signal and the other networks through the
/// bridge bots of the server. The conversation with each bot runs in the core (`BridgeHandle`); this draws what it pushes: the status, the QR code
/// (the bot's image), the question to answer. The names a person types (a bot, an answer) go in a sheet a row opens, as Android's dialogs.
struct BridgesPage: View {
    @Environment(AppModel.self) private var model
    @State private var bots: [BridgeBot]?
    @State private var note: String?
    @State private var botOpen = false
    @State private var store = BridgeStore()
    /// The bot whose question is being answered: its sheet belongs to the page, so a row redrawn by a new snapshot never closes it.
    @State private var answering: BridgeBot?

    var body: some View {
        NativeBottomList {
            NativeSection("Bridges") {
                Text("Connect chats from other networks. Morpheus messages the bridge's bot for you and shows what to scan or type.")
                    .font(.footnote).foregroundStyle(model.theme.muted)
                if let bots {
                    if bots.isEmpty {
                        Text("No bridge bots were found on your server. If your bridge's bot has another name, add it below.")
                            .font(.footnote).foregroundStyle(model.theme.muted).accessibilityIdentifier("bridges-none")
                    }
                } else {
                    Text("Looking for bridges…").font(.footnote).foregroundStyle(model.theme.muted).accessibilityIdentifier("bridges-looking")
                }
            }
            ForEach(bots ?? [], id: \.bot) { bot in BridgeCard(bot: bot, store: store) { answering = bot } }
            NativeSection("Another bridge bot") {
                Text("Bridges are run by your server's administrator. If the bot of yours has another name, type it here.")
                    .font(.footnote).foregroundStyle(model.theme.muted)
                Button { botOpen = true } label: { Label("Another bridge bot", systemImage: "plus") }
                    .accessibilityIdentifier("bridge-bot-row")
                if let note { Text(note).font(.footnote).foregroundStyle(model.theme.danger).accessibilityIdentifier("bridges-note") }
            }
        }
        .accessibilityElement(children: .contain)
        .task { await find() }
        .onDisappear { store.stopAll() }
        .sheet(item: $answering) { bot in
            TextEntrySheet(title: "Type your answer", prompt: "Type your answer", confirm: "Send",
                           fieldId: "bridge-answer-\(local(bot.bot))", confirmId: "bridge-send-\(local(bot.bot))") { typed in store.handle(bot.bot)?.answer(typed: typed) }
        }
        .sheet(isPresented: $botOpen) {
            TextEntrySheet(title: "Another bridge bot", prompt: "Bot name, e.g. discordbot or @bot:example.org", confirm: "Add",
                           fieldId: "bridge-bot-input", confirmId: "bridge-bot-add") { name in
                do { _ = try await model.morpheus.addBridgeBot(typed: name); note = nil; await find() } catch { note = AppModel.sentence(error) }
            }
        }
    }

    private func find() async {
        do {
            let found = try await model.morpheus.bridgeBots()
            for bot in found { store.open(bot.bot, model.morpheus) }
            bots = found
        } catch { note = AppModel.sentence(error); bots = bots ?? [] }
    }
}

/// The conversations with the bots live as long as the page, not as long as a row is on screen (a list drops the rows it scrolls past, and a dropped row
/// must not end a login in progress).
@Observable
@MainActor
final class BridgeStore {
    var snapshots: [String: BridgeSnapshot] = [:]
    private var handles: [String: BridgeHandle] = [:]

    func open(_ bot: String, _ morpheus: Morpheus) {
        guard handles[bot] == nil else { return }
        let bridge = BridgeBridge { [weak self] snap in Task { @MainActor in self?.snapshots[bot] = snap } }
        handles[bot] = try? morpheus.openBridge(bot: bot, listener: bridge)
    }

    func handle(_ bot: String) -> BridgeHandle? { handles[bot] }

    func stopAll() {
        for handle in handles.values { handle.stop() }
        handles = [:]
    }
}

/// A sheet with one text field: Cancel, and a confirm button that is on only when something is typed (Android's `ConfirmDialog` with a field).
struct TextEntrySheet: View {
    @Environment(\.dismiss) private var dismiss
    let title: String
    let prompt: String
    let confirm: String
    let fieldId: String
    let confirmId: String
    let done: (String) async -> Void
    @State private var text = ""

    var body: some View {
        NavigationStack {
            Form { TextField(prompt, text: $text).textInputAutocapitalization(.never).autocorrectionDisabled().accessibilityIdentifier(fieldId) }
                .navigationTitle(title)
                .navigationBarTitleDisplayMode(.inline)
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() }.accessibilityIdentifier("dialog-cancel") }
                    ToolbarItem(placement: .confirmationAction) {
                        Button(confirm) {
                            let typed = text
                            dismiss()
                            Task { await done(typed) }
                        }
                        .disabled(text.trimmingCharacters(in: .whitespaces).isEmpty).accessibilityIdentifier(confirmId)
                    }
                }
        }
        .presentationDetents([.medium])
    }
}

/// The localpart of a bot's ID, for ids (`@discordbot:server` -> `discordbot`).
func local(_ bot: String) -> String { String(bot.drop { $0 == "@" }.prefix { $0 != ":" }) }

private struct BridgeCard: View {
    @Environment(AppModel.self) private var model
    let bot: BridgeBot
    let store: BridgeStore
    let answer: () -> Void

    private var snapshot: BridgeSnapshot { store.snapshots[bot.bot] ?? BridgeSnapshot(phase: .unknown, label: "Not connected", detail: nil, qr: nil) }
    private var handle: BridgeHandle? { store.handle(bot.bot) }

    private var id: String { local(bot.bot) }
    private var connecting: Bool { [.starting, .qr, .prompt].contains(snapshot.phase) }

    private var status: String {
        snapshot.label + (snapshot.phase == .loggedIn && snapshot.detail != nil ? " as \(snapshot.detail ?? "")" : "")
    }

    var body: some View {
        NativeSection {
            HStack(spacing: 12) {
                Image(systemName: "link").frame(width: 24).foregroundStyle(model.theme.accent).accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 2) {
                    Text(bot.name).accessibilityIdentifier("bridge-row-\(id)")
                    Text(status).font(.footnote).foregroundStyle(model.theme.muted).accessibilityIdentifier("bridge-status-\(id)")
                }
            }
            Text(bot.bot).font(.footnote).foregroundStyle(model.theme.muted).accessibilityIdentifier("bridge-bot-\(id)")
            if connecting { Text(bot.steps).font(.footnote).foregroundStyle(model.theme.muted).accessibilityIdentifier("bridge-steps-\(id)") }
            if snapshot.phase == .qr, let data = snapshot.qr, let picture = UIImage(data: data) {
                Image(uiImage: picture).resizable().interpolation(.none).scaledToFit().frame(width: 220, height: 220)
                    .accessibilityLabel("QR code").accessibilityIdentifier("bridge-qr-\(id)")
            }
            if snapshot.phase == .prompt {
                Text(snapshot.detail ?? "").accessibilityIdentifier("bridge-question-\(id)")
                Button { answer() } label: { Label("Type your answer", systemImage: "paperplane") }
                    .accessibilityIdentifier("bridge-answer-row-\(id)")
            }
            if [.error, .needsLogin].contains(snapshot.phase), let detail = snapshot.detail {
                Text(detail).font(.footnote).foregroundStyle(model.theme.danger).accessibilityIdentifier("bridge-error-\(id)")
            }
            HStack(spacing: 8) {
                if snapshot.phase == .loggedIn {
                    Button("Log out") { handle?.logOut() }.accessibilityIdentifier("bridge-logout-\(id)")
                } else if connecting {
                    Button("Cancel") { handle?.cancel() }.accessibilityIdentifier("bridge-cancel-\(id)")
                } else {
                    Button(snapshot.phase == .needsLogin ? "Log in again" : "Connect") { handle?.connect() }
                        .buttonStyle(.borderedProminent).accessibilityIdentifier("bridge-connect-\(id)")
                }
                if !connecting { Button("Check status") { handle?.check() }.accessibilityIdentifier("bridge-check-\(id)") }
            }
            .buttonStyle(.bordered)
        }
    }
}

final class BridgeBridge: BridgeListener, @unchecked Sendable {
    let handler: @Sendable (BridgeSnapshot) -> Void
    init(_ handler: @escaping @Sendable (BridgeSnapshot) -> Void) { self.handler = handler }
    func onBridge(snapshot: BridgeSnapshot) { handler(snapshot) }
}
extension BridgeBot: Identifiable { public var id: String { bot } }
