import SwiftUI

/// A row that picks one of several, in a grouped list (Android's `ChoiceRow`, a radio row): the label, and the system's checkmark on the chosen one.
struct ChoiceRow: View {
    @Environment(AppModel.self) private var model
    let label: String
    let chosen: Bool
    let identifier: String
    var supporting: String?
    let pick: () -> Void

    var body: some View {
        Button {
            Haptics.selection()
            pick()
        } label: {
            HStack(spacing: 12) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(label).foregroundStyle(model.theme.text)
                    if let supporting { Text(supporting).font(.footnote).foregroundStyle(model.theme.muted) }
                }
                Spacer()
                if chosen { Image(systemName: "checkmark").foregroundStyle(model.theme.accent).accessibilityHidden(true) }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .contentShape(Rectangle())
        }
        .eases(chosen)
        .buttonStyle(.plain)
        .accessibilityAddTraits(chosen ? .isSelected : [])
        .testID(identifier)
    }
}

/// Privacy & encryption (Android's `PrivacyPage`): who can join, the history new members see, the encryption line (with Turn on encryption when it
/// is off), and Save at the foot. The core says which of them the room has (`privacyInfo`).
struct PrivacyPage: View {
    @Environment(AppModel.self) private var model
    let roomId: String
    @State private var info: PrivacyInfo?
    @State private var join = "public"
    @State private var history = "shared"
    @State private var confirming = false
    @State private var note: String?
    @State private var failed = false

    var body: some View {
        BottomFirstList {
            if let info {
                if info.hasJoinAndHistory {
                    PageSection("Who can join") {
                        ForEach(info.joinChoices, id: \.key) { choice in
                            ChoiceRow(label: choice.label, chosen: join == choice.key, identifier: "privacy-join-\(choice.key)") { join = choice.key }
                        }
                    }
                    PageSection("History for new members") {
                        ForEach(info.historyChoices, id: \.key) { choice in
                            ChoiceRow(label: choice.label, chosen: history == choice.key, identifier: "privacy-history-\(choice.key)") { history = choice.key }
                        }
                    }
                }
                if info.hasEncryption {
                    PageSection("Encryption") {
                        Label(info.encrypted == nil ? "…" : info.encryptionNote, systemImage: info.encrypted == false ? "lock.open" : "lock")
                            .testID("privacy-encryption")
                        if info.encrypted == false {
                            Button { confirming = true } label: { Label("Turn on encryption", systemImage: "lock") }
                                .testID("privacy-encrypt")
                        }
                    }
                }
                if let note { Text(note).font(.footnote).foregroundStyle(failed ? model.theme.danger : model.theme.muted).padding(.horizontal, 16) }
                if info.hasJoinAndHistory {
                    PageSection {
                        Button { Task { await save() } } label: { Label("Save", systemImage: "checkmark") }
                            .testID("privacy-save")
                    }
                }
            }
        }
        // The sections fade in when the room's facts arrive, the choice mark and the note ease (#1029).
        .eases(info != nil)
        .eases(info?.encrypted)
        .eases(note)
        .eases(failed)
        .eases(join)
        .eases(history)
        .testID("page-privacy")
        .alert("Turn on encryption", isPresented: $confirming) {
            Button("Turn on encryption", role: .destructive) {
                Task {
                    do { try await model.morpheus.turnOnEncryption(roomIdOf: roomId) } catch { show(error) }
                    await load()
                }
            }
            Button("Cancel", role: .cancel) {}
        } message: { Text(info?.encryptionWarning ?? "") }
        .task { await load() }
    }

    private func load() async {
        guard let loaded = try? await model.morpheus.privacyInfo(roomIdOf: roomId) else { return }
        info = loaded
        join = loaded.public ? "public" : "invite"
        history = loaded.history
    }

    private func save() async {
        do {
            try await model.morpheus.setPrivacy(roomIdOf: roomId, join: join, history: history)
            note = "Saved."
            failed = false
            await load()
        } catch { show(error) }
    }

    private func show(_ error: Error) {
        note = "\(error)"
        failed = true
    }
}
