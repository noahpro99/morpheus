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
    @State private var rows: [MenuRow]?
    @State private var note: String?

    var body: some View {
        NavigationStack {
            Group {
                if let rows {
                    MenuList(rows: rows, run: run)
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
        // Bottom-first: the core lists the likely rows first, so the list is drawn from the bottom up.
        List {
            ForEach(Array(rows.reversed()), id: \.path) { row in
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
        .defaultScrollAnchor(.bottom)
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

    /// The desktop's Lucide names as SF Symbols.
    static func symbol(_ glyph: String?) -> String? {
        switch glyph {
        case "pin": "pin"
        case "bell", "bell-ring": "bell"
        case "bell-off": "bell.slash"
        case "check", "check-check": "checkmark.circle"
        case "log-out": "rectangle.portrait.and.arrow.right"
        case "trash", "trash-2": "trash"
        case "copy": "doc.on.doc"
        case "reply": "arrowshape.turn.up.left"
        case "pencil", "edit": "pencil"
        case "smile", "smile-plus": "face.smiling"
        case "flag": "flag"
        case "settings": "gearshape"
        case "user-plus": "person.badge.plus"
        case "star": "star"
        case "link": "link"
        case "share": "square.and.arrow.up"
        case "message-square", "messages-square": "bubble.left"
        case "eye-off": "eye.slash"
        case "shield": "shield"
        default: nil
        }
    }
}
