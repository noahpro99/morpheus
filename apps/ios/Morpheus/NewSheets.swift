import SwiftUI

/// What the list bar's plus makes: a direct message, a room, a server, or a join by address.
enum NewKind: String, Identifiable {
    case dm, room, server, join
    var id: String { rawValue }
}

/// One small form in a sheet with detents: a field resting at the bottom by the keyboard, and what the core suggests above it.
struct NewPage: View {
    @Environment(AppModel.self) private var model
    let kind: NewKind
    @State private var text = ""
    @State private var topic = ""
    @State private var people: [FriendItem] = []
    @State private var failure: String?
    @State private var working = false

    var body: some View {
        VStack(spacing: 0) {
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
                .pullDownRoom()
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
        }
        .task(id: text) {
            guard kind == .dm else { return }
            try? await Task.sleep(for: .milliseconds(200))
            people = (try? await model.morpheus.peopleSuggestions(query: text)) ?? []
        }
        .accessibilityIdentifier("new-\(kind.rawValue)")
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
            model.nav.pop()
            if kind != .server { model.nav.push(.room(id: id, name: name)) }
        } catch { failure = "\(error)" }
    }
}
