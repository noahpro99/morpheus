import SwiftUI

/// The core's long-press menus (a room's, a server's, a message's, a person's) as a bottom sheet, as Android's `ActionSheet` draws them: a handle,
/// a title row (the menu's name, or the submenu's), the rows in the core's order with their icon at the start and a check or a chevron at the end, a
/// submenu replacing the rows in place (Back goes up a level), quick reactions on top of a message's, emoji cells in a grid, and a delete that takes
/// a second tap. The rows are the desktop's right-click menu; `runMenuItem` does what one does.
struct MenuSheet: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    let title: String
    /// What the rows were read from: a change (a server's rooms arriving after the sheet opened) reads them again.
    var refresh = ""
    let load: () async throws -> [MenuRow]
    /// An outcome only the screen that opened the menu can do (reply, edit, delete, react).
    var outcome: (MenuOutcome) -> Void = { _ in }
    /// A row of emoji above the menu that react at once (a message's sheet has them first).
    var quickReactions: [String] = []
    @State private var rows: [MenuRow]?
    @State private var failure: String?
    @State private var trail: [MenuRow] = []
    @State private var note: String?
    @State private var sure: String?

    private var shown: [MenuRow] { trail.last?.children ?? rows ?? [] }

    var body: some View {
        VStack(spacing: 0) {
            header
            if let failure {
                VStack(spacing: 12) {
                    Text(failure).font(.body).foregroundStyle(model.theme.muted).multilineTextAlignment(.center)
                        .testID("menu-error")
                    Button("Retry") { Haptics.tap(); Task { await reload() } }
                        .buttonStyle(.borderedProminent).testID("menu-retry")
                    Spacer(minLength: 0)
                }
                .padding(.horizontal, 24).padding(.top, 24)
            } else if rows == nil {
                // Rows' shape while the menu is built, so the sheet does not flash empty.
                VStack(spacing: 0) {
                    ForEach(0..<5, id: \.self) { _ in
                        RoundedRectangle(cornerRadius: 6).fill(model.theme.muted.opacity(0.15)).frame(height: 24)
                            .frame(maxWidth: .infinity, minHeight: 56, alignment: .leading).padding(.horizontal, 16)
                    }
                    Spacer(minLength: 0)
                }
                .accessibilityElement(children: .ignore).accessibilityLabel("Loading").testID("menu-loading")
            } else {
                ScrollView {
                    LazyVStack(spacing: 0) {
                        if trail.isEmpty, !quickReactions.isEmpty { quick }
                        if trail.last?.grid == true { grid } else { ForEach(shown, id: \.path) { row in rowView(row) } }
                    }
                    .padding(.bottom, 32)
                }
                .scrollBounceBehavior(.always)
            }
        }
        // The skeleton, the error and the rows swap by fading; a submenu and its Back button fade, going back as well as going in (#1029).
        .eases(failure)
        .eases(rows == nil)
        .eases(trail.count)
        .background(model.theme.surface)
        .presentationDetents([.medium, .large])
        .presentationDragIndicator(.visible)
        .task(id: refresh) { await reload() }
        .alert(note ?? "", isPresented: Binding(get: { note != nil }, set: { if !$0 { note = nil } })) { Button("OK") {} }
        .testID("menu-sheet")
    }

    /// Reads the rows: placeholders show until they come (a re-read keeps the rows up), a failure or an empty menu says so in words with Retry.
    private func reload() async {
        do {
            let loaded = try await load()
            rows = loaded
            failure = loaded.isEmpty ? "There is nothing in this menu yet." : nil
        } catch {
            failure = "Could not load this menu. Check your connection and try again."
        }
    }

    private var header: some View {
        HStack(spacing: 8) {
            if !trail.isEmpty {
                Button { Haptics.tap(); trail.removeLast() } label: {
                    Image(systemName: "chevron.backward").font(.body.weight(.semibold)).frame(width: 44, height: 44).contentShape(Rectangle())
                        .accessibilityHidden(true)
                }
                .accessibilityLabel("Back")
            }
            Text(trail.last?.label ?? title).font(.headline).foregroundStyle(model.theme.text).lineLimit(1)
                .accessibilityAddTraits(.isHeader)
            Spacer(minLength: 0)
        }
        .padding(.horizontal, trail.isEmpty ? 16 : 8)
        .frame(minHeight: 48)
        .padding(.top, 16)
    }

    private var quick: some View {
        HStack(spacing: 8) {
            ForEach(quickReactions, id: \.self) { key in
                Button { Haptics.tap(); outcome(.react(key: key)); dismiss() } label: {
                    Text(key).font(.title3).frame(width: 48, height: 48).background(model.theme.raised, in: Circle())
                }
                .accessibilityLabel(key)
                .testID("react-\(key)")
            }
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 16).padding(.vertical, 8)
    }

    private var grid: some View {
        LazyVGrid(columns: [GridItem(.adaptive(minimum: 48), spacing: 8)], spacing: 8) {
            ForEach(shown, id: \.path) { cell in
                Button { Haptics.tap(); run(cell) } label: {
                    Text(cell.label).font(.title3).frame(width: 48, height: 48).background(model.theme.raised, in: Circle())
                }
                .accessibilityLabel(cell.label)
            }
        }
        .padding(.horizontal, 16).padding(.vertical, 8)
    }

    private func rowView(_ row: MenuRow) -> some View {
        let tapAgain = sure == row.path
        return Button {
            Haptics.tap()
            // A delete takes a second tap, as it always has on the phone.
            if row.danger, row.id.hasPrefix("Delete"), !tapAgain {
                sure = row.path
            } else if !row.children.isEmpty {
                withAnimation(.snappy) { trail.append(row) }
            } else {
                run(row)
            }
        } label: {
            HStack(spacing: 16) {
                Group {
                    if let name = row.avatar { Avatar(name: name, media: nil, size: 28) } else if let symbol = MenuSheet.symbol(row.icon) {
                        Image(systemName: symbol).font(.title3).frame(width: 28).accessibilityHidden(true)
                    } else {
                        Color.clear.frame(width: 28, height: 24)
                    }
                }
                Text(tapAgain ? "Tap again to delete" : row.label).font(.body).lineLimit(1)
                Spacer(minLength: 8)
                if row.checked { Image(systemName: "checkmark").foregroundStyle(model.theme.accent).accessibilityLabel("Selected") }
                if !row.children.isEmpty { Image(systemName: "chevron.right").font(.footnote.bold()).foregroundStyle(model.theme.muted).accessibilityHidden(true) }
            }
            .foregroundStyle(row.danger ? model.theme.danger : model.theme.text)
            .padding(.horizontal, 16)
            .frame(maxWidth: .infinity, minHeight: 56, alignment: .leading)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .testID("menu-\(row.id)")
    }

    private func run(_ row: MenuRow) {
        Task {
            guard let result = try? await model.morpheus.runMenuItem(path: row.path) else { return }
            switch result {
            case .reply, .edit, .delete, .react, .thread, .mention, .openRoom, .viewReactions, .report, .copyImage:
                outcome(result)
                dismiss()
            case .done, .switched:
                dismiss()
            default:
                if let text = await model.handle(result) { note = text } else { dismiss() }
            }
        }
    }

    private static let symbols: [String: String] = [
        "pin": "pin", "bell": "bell", "bell-ring": "bell", "bell-off": "bell.slash", "check": "checkmark.circle", "check-check": "checkmark.circle",
        "log-out": "rectangle.portrait.and.arrow.right", "trash": "trash", "trash-2": "trash", "copy": "doc.on.doc", "reply": "arrowshape.turn.up.left",
        "pencil": "pencil", "edit": "pencil", "smile": "face.smiling", "smile-plus": "face.smiling", "flag": "flag", "settings": "gearshape",
        "user-plus": "person.badge.plus", "star": "star", "link": "link", "share": "square.and.arrow.up", "message-square": "bubble.left",
        "messages-square": "bubble.left", "eye-off": "eye.slash", "shield": "shield", "move": "arrow.up.arrow.down", "folder": "folder",
        "user": "person", "users": "person.2", "ban": "nosign", "volume-x": "speaker.slash", "at-sign": "at", "plus": "plus",
        "lock": "lock", "lock-open": "lock.open", "text-select": "text.cursor", "hash": "number", "palette": "paintpalette", "eye": "eye",
        "circle-minus": "minus.circle", "forward": "arrowshape.turn.up.right", "pin-off": "pin.slash", "mail": "envelope", "share-2": "square.and.arrow.up",
        "user-x": "person.badge.minus", "user-cog": "person.badge.key", "message-circle": "bubble.left", "x": "xmark", "info": "info.circle",
        "video-off": "video.slash", "folder-plus": "folder.badge.plus",
    ]

    /// The desktop's Lucide names as SF Symbols.
    static func symbol(_ glyph: String?) -> String? {
        glyph.flatMap { symbols[$0] }
    }
}
