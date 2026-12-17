import SwiftUI

/// What the list bar's plus makes: a direct message, a room, a server, or a join by address.
enum NewKind: String, Identifiable {
    case dm, room, server, join
    var id: String { rawValue }
}

/// One small form in a sheet with detents: a field resting at the bottom by the keyboard, and what the core suggests above it.
struct NewSheet: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    let kind: NewKind
    /// A room was made or found: open it.
    let open: (String, String) -> Void
    @State private var text = ""
    @State private var topic = ""
    @State private var people: [FriendItem] = []
    @State private var failure: String?
    @State private var working = false

    var body: some View {
        NavigationStack {
            VStack(spacing: 0) {
                List {
                    if let failure { Text(failure).font(.footnote).foregroundStyle(model.theme.danger).listRowBackground(Color.clear) }
                    if kind == .dm {
                        ForEach(Array(people.reversed()), id: \.userId) { person in
                            Button { Task { await go(person.userId, name: person.name) } } label: {
                                HStack(spacing: 12) {
                                    Avatar(name: person.name, media: person.avatar, size: 40)
                                    VStack(alignment: .leading) {
                                        Text(person.name).foregroundStyle(model.theme.text)
                                        Text(person.subtitle).font(.footnote).foregroundStyle(model.theme.muted)
                                    }
                                }
                            }
                            .listRowBackground(model.theme.raised)
                        }
                    }
                    if kind == .room {
                        TextField("Topic (optional)", text: $topic).listRowBackground(model.theme.raised)
                    }
                }
                .listStyle(.insetGrouped)
                .scrollContentBackground(.hidden)
                .defaultScrollAnchor(.bottom)
                HStack(spacing: 8) {
                    TextField(prompt, text: $text)
                        .textInputAutocapitalization(kind == .dm || kind == .join ? .never : .words)
                        .autocorrectionDisabled()
                        .submitLabel(.go)
                        .onSubmit { Task { await go(text, name: text) } }
                        .padding(.leading, 16).padding(.vertical, 12)
                        .accessibilityIdentifier("new-field")
                    Button { Task { await go(text, name: text) } } label: {
                        Image(systemName: "arrow.up").font(.body.bold()).frame(width: 36, height: 36)
                            .foregroundStyle(model.theme.onAccentSolid)
                            .background(model.theme.accentSolid.opacity(text.isEmpty ? 0.35 : 1), in: Circle())
                            .frame(width: 44, height: 44).contentShape(Rectangle())
                    }
                    .disabled(text.isEmpty || working)
                    .accessibilityLabel("Go")
                    .accessibilityIdentifier("new-go")
                }
                .padding(.trailing, 4)
                .glass(in: Capsule(), interactive: true)
                .padding(.horizontal, 16).padding(.vertical, 8)
            }
            .background(model.theme.surface)
            .navigationTitle(title)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Cancel") { dismiss() } } }
        }
        .presentationDetents([.medium, .large])
        .presentationDragIndicator(.visible)
        .task(id: text) {
            guard kind == .dm else { return }
            try? await Task.sleep(for: .milliseconds(200))
            people = (try? await model.morpheus.peopleSuggestions(query: text)) ?? []
        }
        .accessibilityIdentifier("new-\(kind.rawValue)")
    }

    private var title: String {
        switch kind {
        case .dm: "New message"
        case .room: "New room"
        case .server: "New server"
        case .join: "Join a room"
        }
    }

    private var prompt: String {
        switch kind {
        case .dm: "Username or @user:server"
        case .room, .server: "Name"
        case .join: "#room:server or a link"
        }
    }

    private func go(_ value: String, name: String) async {
        guard !value.isEmpty, !working else { return }
        working = true
        defer { working = false }
        do {
            let id: String
            switch kind {
            case .dm: id = try await model.morpheus.startDm(typed: value)
            case .room: id = try await model.morpheus.createRoom(name: value, topic: topic)
            case .server: id = try await model.morpheus.createServer(name: value)
            case .join: id = try await model.morpheus.joinAddress(text: value)
            }
            Haptics.tap()
            dismiss()
            open(id, name)
        } catch { failure = "\(error)" }
    }
}

/// What the search finds across every room (the core's quick switcher), over the lists while something is typed: the best match is the lowest.
struct SwitcherResults: View {
    @Environment(AppModel.self) private var model
    let query: String
    let choose: (SwitcherHit) -> Void

    var body: some View {
        let hits = model.morpheus.switcherSearch(query: query, recent: [], current: nil, light: !model.dark)
        BottomList {
            ForEach(Array(hits.enumerated().reversed()), id: \.offset) { _, hit in
                Button { Haptics.tap(); choose(hit) } label: {
                    HStack(spacing: 12) {
                        if hit.kind == .dm || hit.kind == .server { Avatar(name: hit.label, media: hit.avatar, size: 40) }
                        else {
                            Image(systemName: hit.kind == .channel ? "number" : hit.kind == .setting ? "gearshape" : "bolt")
                                .font(.title3).foregroundStyle(model.theme.muted).frame(width: 40).accessibilityHidden(true)
                        }
                        VStack(alignment: .leading, spacing: 2) {
                            Text(hit.label).foregroundStyle(model.theme.text).lineLimit(1)
                            Text(hit.detail).font(.footnote).foregroundStyle(model.theme.muted).lineLimit(1)
                        }
                        Spacer()
                    }
                    .frame(height: 56)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityIdentifier("hit-\(hit.label)")
            }
        } empty: { "Nothing found" }
        .accessibilityIdentifier("switcher")
    }
}
