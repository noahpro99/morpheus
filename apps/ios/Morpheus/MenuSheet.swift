import SwiftUI

/// The core's long-press menus (a room's, a message's) as a sheet with detents: the rows the desktop's right-click menu has, from
/// `roomMenuRows` / `messageMenuRows`, run with `runMenuItem`. A row with children opens them on a page of their own.
struct MenuSheet: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    let title: String
    let load: () async throws -> [MenuRow]
    /// An outcome only the screen that opened the menu can do (reply, edit, delete, react).
    var outcome: (MenuOutcome) -> Void = { _ in }
    /// A row of emoji above the menu that react at once (a message's sheet has them first).
    var quickReactions: [String] = []
    @State private var rows: [MenuRow]?
    @State private var note: String?

    var body: some View {
        NavigationStack {
            Group {
                if let rows {
                    VStack(spacing: 0) {
                        if !quickReactions.isEmpty {
                            HStack(spacing: 8) {
                                ForEach(quickReactions, id: \.self) { key in
                                    Button { Haptics.tap(); outcome(.react(key: key)); dismiss() } label: {
                                        Text(key).font(.title2).frame(maxWidth: .infinity, minHeight: 48)
                                    }
                                    .glass(in: Capsule(), interactive: true)
                                }
                            }
                            .padding(.horizontal, 16).padding(.vertical, 8)
                        }
                        MenuList(rows: rows, run: run)
                    }
                } else {
                    // Rows' shape while the menu is built, so the sheet does not flash empty.
                    List { ForEach(0..<4, id: \.self) { _ in
                        RoundedRectangle(cornerRadius: 6).fill(model.theme.muted.opacity(0.2)).frame(height: 24)
                            .listRowBackground(model.theme.raised)
                    } }
                    .listStyle(.insetGrouped)
                }
            }
            .scrollContentBackground(.hidden)
            .background(model.theme.surface)
            .navigationTitle(title)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() } } }
            .alert(note ?? "", isPresented: Binding(get: { note != nil }, set: { if !$0 { note = nil } })) { Button("OK") {} }
        }
        .presentationDetents([.medium, .large])
        .presentationDragIndicator(.visible)
        .task { rows = (try? await load()) ?? [] }
        .accessibilityIdentifier("menu-sheet")
    }

    private func run(_ row: MenuRow) {
        Haptics.tap()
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
}

private struct MenuList: View {
    @Environment(AppModel.self) private var model
    let rows: [MenuRow]
    let run: (MenuRow) -> Void

    var body: some View {
        // The sheet lists the rows in the core's order, first row on top (Android's ActionSheet is a plain list, not bottom-first).
        List {
            ForEach(rows, id: \.path) { row in
                if row.children.isEmpty {
                    Button(role: row.danger ? .destructive : nil) { run(row) } label: { label(row) }
                        .listRowBackground(model.theme.raised)
                } else if row.grid {
                    DisclosureGroup {
                        LazyVGrid(columns: [GridItem(.adaptive(minimum: 44))]) {
                            ForEach(row.children, id: \.path) { child in
                                Button(child.label) { run(child) }.font(.title2).buttonStyle(.plain)
                            }
                        }
                    } label: { label(row) }
                    .listRowBackground(model.theme.raised)
                } else {
                    NavigationLink { MenuList(rows: row.children, run: run).navigationTitle(row.label) } label: { label(row) }
                        .listRowBackground(model.theme.raised)
                }
            }
        }
        .listStyle(.insetGrouped)
        .scrollBounceBehavior(.always)
    }

    private func label(_ row: MenuRow) -> some View {
        HStack {
            if let symbol = Self.symbol(row.icon) { Image(systemName: symbol).frame(width: 24).accessibilityHidden(true) }
            Text(row.label)
            Spacer()
            if row.checked { Image(systemName: "checkmark").foregroundStyle(model.theme.accent).accessibilityLabel("Selected") }
        }
        .foregroundStyle(row.danger ? model.theme.danger : model.theme.text)
        .accessibilityIdentifier("menu-\(row.id)")
    }

    private static let symbols: [String: String] = [
        "pin": "pin", "bell": "bell", "bell-ring": "bell", "bell-off": "bell.slash", "check": "checkmark.circle", "check-check": "checkmark.circle",
        "log-out": "rectangle.portrait.and.arrow.right", "trash": "trash", "trash-2": "trash", "copy": "doc.on.doc", "reply": "arrowshape.turn.up.left",
        "pencil": "pencil", "edit": "pencil", "smile": "face.smiling", "smile-plus": "face.smiling", "flag": "flag", "settings": "gearshape",
        "user-plus": "person.badge.plus", "star": "star", "link": "link", "share": "square.and.arrow.up", "message-square": "bubble.left",
        "messages-square": "bubble.left", "eye-off": "eye.slash", "shield": "shield",
    ]

    /// The desktop's Lucide names as SF Symbols.
    static func symbol(_ glyph: String?) -> String? {
        glyph.flatMap { symbols[$0] }
    }
}
