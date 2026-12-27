import SwiftUI

/// The command palette (Android's quick switcher, `Switcher.kt`): full screen over the lists, the results above and the best match lowest,
/// the input at the bottom with the keyboard up. A tap on a list's search bar opens it; choosing a result opens that place or does that command.
struct Palette: View {
    @Environment(AppModel.self) private var model
    let close: () -> Void
    let choose: (SwitcherHit) -> Void
    /// Limited to the settings (the Settings page's own search, as Android's `QuickFind(settings = true)`).
    var settings = false
    @State private var query = ""
    @State private var hits: [SwitcherHit] = []
    @FocusState private var focused: Bool

    var body: some View {
        VStack(spacing: 0) {
            BottomList {
                if hits.isEmpty && !query.trimmingCharacters(in: .whitespaces).isEmpty {
                    Text("Nothing matches").foregroundStyle(model.theme.muted).padding(16)
                        .testID("switcher-empty")
                }
                // The best match is the lowest (the first hit); the core orders them best first.
                ForEach(Array(hits.enumerated().reversed()), id: \.element.rowKey) { index, hit in
                    Button { Haptics.tap(); choose(hit) } label: {
                        HStack(spacing: 12) {
                            leading(hit)
                            VStack(alignment: .leading, spacing: 2) {
                                Text(hit.label).foregroundStyle(model.theme.text).lineLimit(1)
                                if !hit.detail.isEmpty { Text(hit.detail).font(.footnote).foregroundStyle(model.theme.muted).lineLimit(1) }
                            }
                            Spacer()
                        }
                        .padding(.horizontal, 12)
                        .frame(height: 56)
                        .contentShape(Rectangle())
                        .background(index == 0 ? model.theme.raised.opacity(0.6) : Color.clear, in: RoundedRectangle(cornerRadius: 16, style: .continuous))
                    }
                    .buttonStyle(.plain)
                    .accessibilityValue(index == 0 ? "Best match" : "")
                    .testID("hit-\(hit.label)")
                    .transition(.opacity)
                }
            } empty: { "" }
            // Results come and go as the query changes: a row fades in or out, the others ease to their place, the best match's mark follows (#1029).
            .eases(hits.map(\.rowKey))
            HStack(spacing: 8) {
                Image(systemName: "magnifyingglass").foregroundStyle(model.theme.muted).padding(.leading, 16).accessibilityHidden(true)
                TextField(settings ? "Search settings" : "Search everything", text: $query)
                    .focused($focused)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                    .submitLabel(.go)
                    .onSubmit { if let best = hits.first { choose(best) } }
                    .padding(.vertical, 16)
                    .testID("switcher-input")
            }
            .glassBackground(in: Capsule())
            .padding(.horizontal, 12).padding(.vertical, 8)
        }
        .background(model.theme.background)
        // A container of its own: the page's id went onto the input (it was "switcher", not "switcher-input").
        .accessibilityElement(children: .contain)
        .testID("switcher")
        .task { try? await Task.sleep(for: .milliseconds(50)); focused = true }
        .task(id: query) {
            hits = settings ? switcherSearchSettings(query: query) : model.morpheus.switcherSearch(query: query, recent: [], current: nil, light: model.themeIsLight)
        }
        .onDisappear { focused = false }
    }

    @ViewBuilder
    private func leading(_ hit: SwitcherHit) -> some View {
        switch hit.kind {
        case .server: Avatar(name: hit.label, media: hit.avatar, size: 40, corner: 20)
        case .dm: Avatar(name: hit.label, media: hit.avatar, size: 40)
        case .channel: glyph("number")
        case .setting: glyph("gearshape")
        case .action: glyph(hit.icon == "plus" ? "plus" : hit.icon == "inbox" ? "tray" : hit.icon == "compass" ? "safari" : "magnifyingglass")
        }
    }

    private func glyph(_ name: String) -> some View {
        Image(systemName: name).font(.title3).foregroundStyle(model.theme.muted).frame(width: 40).accessibilityHidden(true)
    }
}

/// Your accounts as a bottom sheet (Android's `AccountSwitcher`), from the core's `account-switcher` definition (#963): the title, the accounts on this
/// phone (the current one marked), Add an account and, in red, Sign out (which asks first).
struct AccountSwitcherSheet: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @State private var accounts: [AccountItem] = []
    @State private var asking: SignOutAsk?

    var body: some View {
        let def = coreScreen("account-switcher")
        let list = def.part("accounts")
        let actions = def.part("account-actions")
        VStack(spacing: 0) {
            List {
            Section(list.title ?? "") {
                ForEach(accounts, id: \.key) { account in
                    accountRow(account)
                }
            }
            .listRowBackground(model.theme.raised)
            Section {
                CoreRow(item: actions.row("account-add")) { run(actions.row("account-add")) }
                CoreRow(item: actions.row("account-sign-out")) { run(actions.row("account-sign-out")) }
            }
            .listRowBackground(model.theme.raised)
        }
        .listStyle(.insetGrouped)
        .scrollContentBackground(.hidden)
        .testID(list.row("account-list").id)
        }
        .background(model.theme.surface)
        .accessibilityElement(children: .contain)
        .presentationDetents([.medium])
        .presentationDragIndicator(.visible)
        .signOutAlert($asking)
        .task {
            let loaded = (try? await model.morpheus.savedAccounts()) ?? []
            withAnimation(Motion.fade) { accounts = loaded }
        }
        .testID("account-sheet")
    }

    /// An account: its picture, its name over its ID, a check on the current one; a tap switches to it.
    private func accountRow(_ account: AccountItem) -> some View {
        Button {
            guard !account.active else { dismiss(); return }
            Haptics.selection()
            dismiss()
            Task { await model.switchTo(account: account.key) }
        } label: {
            HStack(spacing: 16) {
                Avatar(name: account.userId, media: nil, size: 40).testID("account-avatar-\(account.userId)")
                VStack(alignment: .leading, spacing: 2) {
                    Text(account.userId.dropFirst().split(separator: ":").first.map(String.init) ?? account.userId)
                        .foregroundStyle(model.theme.text).testID("account-name-\(account.userId)")
                    Text(account.userId).font(.footnote).foregroundStyle(model.theme.muted)
                }
                Spacer(minLength: 0)
                if account.active { Image(systemName: "checkmark").foregroundStyle(model.theme.accent).accessibilityHidden(true) }
            }
            .contentShape(Rectangle())
        }
        .testID("account-row-\(account.userId)")
        .accessibilityAddTraits(account.active ? .isSelected : [])
    }

    /// What choosing Add an account or Sign out does, as the core says.
    private func run(_ item: ScreenItem) {
        switch item.action {
        case .command: dismiss(); model.addingAccount = true
        case .confirmCommand: Task { asking = await model.signOutQuestion() }
        default: break
        }
    }
}

extension SwitcherHit {
    /// A result's identity as the list keeps it: the same place stays the same row as the query changes, so rows ease instead of swapping their words.
    var rowKey: String { "\(kind)|\(id)" }
}
