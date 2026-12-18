import SwiftUI

/// Sign in or create an account: homeserver pills, the form, single sign-on where the server has it. The form rests low, above the keyboard.
struct SignInView: View {
    @Environment(AppModel.self) private var model
    /// Set when this is a second account added beside the signed-in one: a way back.
    var onCancel: (() -> Void)?
    @State private var homeserver = ""
    @State private var username = ""
    @State private var password = ""
    @State private var registering = false
    @State private var flows: SignInFlows?
    @FocusState private var focus: Field?

    private enum Field { case homeserver, username, password }
    private let suggested = ["matrix.org", "mozilla.org", "tchncs.de"]

    var body: some View {
        ScrollView {
            VStack(spacing: 16) {
                Spacer(minLength: 24)
                Image(systemName: "bubble.left.and.bubble.right.fill")
                    .font(.largeTitle)
                    .foregroundStyle(model.theme.accent)
                    .accessibilityHidden(true)
                Text("Morpheus").font(.largeTitle.bold()).foregroundStyle(model.theme.text)
                pills
                field("Homeserver", text: $homeserver, id: "sign-in-homeserver")
                    .focused($focus, equals: .homeserver)
                    .textContentType(.URL)
                    .keyboardType(.URL)
                    .submitLabel(.next)
                    .onSubmit { focus = .username }
                if flows?.sso == true, !registering {
                    Button { Haptics.tap(); Task { await model.signInWithSso(homeserver: homeserver) } } label: {
                        Label("Continue with single sign-on", systemImage: "person.badge.key")
                            .frame(maxWidth: .infinity, minHeight: 44)
                    }
                    .buttonStyle(.bordered)
                    .accessibilityIdentifier("sign-in-sso")
                }
                if flows?.password != false || registering {
                    field("Username", text: $username, id: "sign-in-username")
                        .focused($focus, equals: .username)
                        .textContentType(.username)
                        .submitLabel(.next)
                        .onSubmit { focus = .password }
                    SecureField("Password", text: $password)
                        .textFieldStyle(.roundedBorder)
                        .textContentType(registering ? .newPassword : .password)
                        .focused($focus, equals: .password)
                        .submitLabel(.go)
                        .onSubmit(submit)
                        .accessibilityIdentifier("sign-in-password")
                }
                if let error = model.error {
                    Text(error).font(.footnote).foregroundStyle(model.theme.danger)
                        .accessibilityIdentifier("sign-in-error")
                }
                if flows?.password != false || registering {
                    Button(action: submit) {
                        Group {
                            if model.signingIn { ProgressView() } else { Text(registering ? "Create account" : "Sign in") }
                        }
                        .frame(maxWidth: .infinity, minHeight: 44)
                    }
                    .buttonStyle(.borderedProminent)
                    .foregroundStyle(model.theme.onAccentSolid)
                    .disabled(model.signingIn)
                    .accessibilityIdentifier("sign-in-submit")
                }
                Button(registering ? "I have an account" : "Create an account") {
                    registering.toggle()
                    model.error = nil
                }
                .frame(minHeight: 44)
                .accessibilityIdentifier("sign-in-toggle")
            }
            .padding(24)
            .frame(maxWidth: 480)
        }
        .defaultScrollAnchor(.bottom)
        .scrollBounceBehavior(.basedOnSize)
        .overlay(alignment: .topTrailing) {
            if let onCancel { Button("Cancel", action: onCancel).padding().accessibilityIdentifier("sign-in-cancel") }
        }
        .onAppear { if homeserver.isEmpty { homeserver = model.defaultHomeserver } }
        .task(id: homeserver) {
            // What the server offers (password, single sign-on), once the address has stopped changing.
            try? await Task.sleep(for: .milliseconds(600))
            guard !Task.isCancelled, homeserver.contains(".") else { return }
            flows = try? await model.morpheus.loginFlows(homeserver: homeserver)
        }
    }

    private var pills: some View {
        LazyVGrid(columns: [GridItem(.adaptive(minimum: 140), spacing: 8)], spacing: 8) {
                ForEach(suggested, id: \.self) { server in
                    Button { Haptics.selection(); homeserver = server } label: {
                        HStack(spacing: 6) {
                            ServerFavicon(server: server)
                            Text(server).font(.subheadline)
                        }
                        .padding(.horizontal, 12).frame(minHeight: 44)
                        .foregroundStyle(homeserver == server ? model.theme.onAccentSolid : model.theme.text)
                        .background(homeserver == server ? model.theme.accentSolid : model.theme.raised, in: Capsule())
                    }
                    .accessibilityLabel("Server \(server)")
                    .accessibilityIdentifier("server-pill-\(server)")
                }
        }
    }

    private func field(_ title: String, text: Binding<String>, id: String) -> some View {
        TextField(title, text: text)
            .textFieldStyle(.roundedBorder)
            .textInputAutocapitalization(.never)
            .autocorrectionDisabled()
            .accessibilityIdentifier(id)
    }

    private func submit() {
        guard !username.isEmpty, !password.isEmpty else {
            model.error = "Enter your username and password."
            return
        }
        Haptics.tap()
        Task {
            if registering {
                await model.register(homeserver: homeserver, username: username, password: password)
            } else {
                await model.signIn(homeserver: homeserver, username: username, password: password)
            }
        }
    }
}

/// A server's own icon (its favicon, from the core), a globe until it is there; the size is fixed so nothing moves when it arrives.
struct ServerFavicon: View {
    @Environment(AppModel.self) private var model
    let server: String
    @State private var image: UIImage?

    var body: some View {
        Group {
            if let image { Image(uiImage: image).resizable().scaledToFit() } else { Image(systemName: "globe").foregroundStyle(model.theme.muted) }
        }
        .frame(width: 18, height: 18)
        .accessibilityHidden(true)
        .task {
            if let data = (try? await model.morpheus.serverFavicon(server: server)) ?? nil { image = UIImage(data: data) }
        }
    }
}
