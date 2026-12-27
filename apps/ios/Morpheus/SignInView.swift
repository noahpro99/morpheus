import SwiftUI

/// Sign in or create an account, laid out as Android's SignIn.kt: the mark (72 pt, accent), the name and its line, the homeserver field, the
/// server pills under it (wrapping, left to right), single sign-on where the server has it, the username and password fields with their icons,
/// then Sign in and Create account (52 pt, 10 pt corners). What shows (single sign-on, the password row and fields) is the core's `signInLayout`.
/// The form rests low, above the keyboard.
struct SignInView: View {
    @Environment(AppModel.self) private var model
    /// Set when this is a second account added beside the signed-in one: a way back.
    var onCancel: (() -> Void)?
    @State private var homeserver = ""
    @State private var username = ""
    @State private var password = ""
    @State private var passwordOpen = false
    @State private var flows: SignInFlows?
    @FocusState private var focus: Field?

    private enum Field { case homeserver, username, password }
    private let corner: CGFloat = 10

    private var layout: SignInLayout { signInLayout(server: homeserver, flows: flows, expanded: passwordOpen) }
    private var ready: Bool { !model.signingIn && !username.trimmingCharacters(in: .whitespaces).isEmpty && !password.isEmpty }

    var body: some View {
        ScrollView {
            VStack(spacing: 12) {
                Spacer(minLength: 24)
                Image(uiImage: MorpheusLogo.image)
                    .resizable().scaledToFit()
                    .frame(width: 72, height: 72)
                    .foregroundStyle(model.theme.accent)
                    .accessibilityHidden(true)
                    .testID("sign-in-logo")
                Text("Morpheus").font(.title).foregroundStyle(model.theme.text)
                Text("Sign in with your Matrix account")
                    .font(.subheadline).foregroundStyle(model.theme.muted)
                    .padding(.bottom, 12)
                outlined("globe", "Homeserver") {
                    TextField("Homeserver", text: $homeserver)
                        .focused($focus, equals: .homeserver)
                        .textContentType(.URL)
                        .keyboardType(.URL)
                        .submitLabel(.next)
                        .onSubmit { focus = .username }
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                        .testID("sign-in-homeserver")
                }
                pills
                let shown = layout
                if shown.ssoButton {
                    Button { Haptics.tap(); Task { await model.signInWithSso(homeserver: homeserver) } } label: {
                        Label(shown.ssoLoading ? "Checking sign-in options…" : "Single sign-on", systemImage: "key")
                            .frame(maxWidth: .infinity, minHeight: 52)
                    }
                    .buttonStyle(FormButtonStyle(fill: model.theme.accentSolid, text: model.theme.onAccentSolid, corner: corner))
                    .disabled(model.signingIn || shown.ssoLoading)
                    .testID("sign-in-sso")
                }
                if shown.passwordToggle {
                    Button { passwordOpen.toggle() } label: {
                        Label("Use username and password", systemImage: "person")
                        Image(systemName: passwordOpen ? "chevron.up" : "chevron.down").accessibilityHidden(true)
                    }
                    .foregroundStyle(model.theme.muted)
                    .frame(maxWidth: .infinity, minHeight: 44)
                    .accessibilityValue(passwordOpen ? "expanded" : "collapsed")
                    .testID("sign-in-password-toggle")
                }
                if shown.passwordFields {
                    outlined("person", "Username") {
                        TextField("Username", text: $username)
                            .focused($focus, equals: .username)
                            .textContentType(.username)
                            .submitLabel(.next)
                            .onSubmit { focus = .password }
                            .textInputAutocapitalization(.never)
                            .autocorrectionDisabled()
                            .testID("sign-in-username")
                    }
                    outlined("lock", "Password") {
                        SecureField("Password", text: $password)
                            .textContentType(.password)
                            .focused($focus, equals: .password)
                            .submitLabel(.go)
                            .onSubmit(submit)
                            .testID("sign-in-password")
                    }
                }
                QrSignInCard()
                if let error = model.error {
                    Text(error).font(.body).foregroundStyle(model.theme.danger)
                        .testID("sign-in-error")
                }
                if shown.passwordFields {
                    // Primary only when single sign-on is not offered: it is the one primary button where it is.
                    Button(action: submit) {
                        Group {
                            if model.signingIn { ProgressView() } else { Text("Sign in") }
                        }
                        .frame(maxWidth: .infinity, minHeight: 52)
                    }
                    .buttonStyle(shown.ssoButton
                        ? FormButtonStyle(fill: nil, text: model.theme.text, stroke: model.theme.muted.opacity(0.55), corner: corner)
                        : FormButtonStyle(fill: model.theme.accentSolid, text: model.theme.onAccentSolid, corner: corner))
                    .disabled(!ready)
                    .testID("sign-in-submit")
                    Button { register() } label: {
                        Label("Create account", systemImage: "person.badge.plus")
                            .frame(maxWidth: .infinity, minHeight: 52)
                    }
                    .buttonStyle(FormButtonStyle(fill: nil, text: model.theme.text, stroke: model.theme.muted.opacity(0.55), corner: corner))
                    .disabled(!ready)
                    .testID("sign-in-toggle")
                }
            }
            .padding(24)
            .frame(maxWidth: 480)
            // The options the server offers, the fields, the error and the spinner come and go by fading, the rest ease (#1029).
            .eases(layout.ssoButton)
            .eases(layout.passwordToggle)
            .eases(layout.passwordFields)
            .eases(model.error)
            .eases(model.signingIn)
        }
        .defaultScrollAnchor(.bottom)
        .scrollBounceBehavior(.basedOnSize)
        .overlay(alignment: .topTrailing) {
            if let onCancel { Button("Cancel", action: onCancel).padding().testID("sign-in-cancel") }
        }
        .onAppear { if homeserver.isEmpty { homeserver = model.defaultHomeserver } }
        .onChange(of: model.error) { _, error in
            // A single sign-on the server turned out not to support: say so (it is the error) and open the fields.
            if let error, signInIsSsoUnsupported(message: error) { passwordOpen = true }
        }
        .task(id: homeserver) {
            // The QR code for signing in from a device that is signed in (#969): restarted when the server changes, after the address has settled.
            model.startQrSignIn("")
            try? await Task.sleep(for: .milliseconds(600))
            if !Task.isCancelled { model.startQrSignIn(homeserver) }
        }
        .onDisappear { model.stopQrSignIn() }
        .task(id: homeserver) {
            // What the server offers (password, single sign-on), once the address has stopped changing. Unknown until it answers: the
            // single sign-on layout shows meanwhile, never the password fields (Android, #812); a server that does not answer is a password one.
            flows = nil
            guard !homeserver.trimmingCharacters(in: .whitespaces).isEmpty else { return }
            try? await Task.sleep(for: .milliseconds(600))
            guard !Task.isCancelled else { return }
            let found = try? await model.morpheus.loginFlows(homeserver: homeserver.trimmingCharacters(in: .whitespaces))
            guard !Task.isCancelled else { return }
            flows = found ?? SignInFlows(password: true, sso: false)
        }
    }

    /// An outlined field (10 pt corners, a leading icon), the OutlinedTextField of Android.
    private func outlined<Content: View>(_ icon: String, _ label: String, @ViewBuilder content: () -> Content) -> some View {
        HStack(spacing: 12) {
            Image(systemName: icon).foregroundStyle(model.theme.muted).frame(width: 20).accessibilityHidden(true)
            content()
        }
        .padding(.horizontal, 16)
        .frame(maxWidth: .infinity, minHeight: 56)
        .overlay(RoundedRectangle(cornerRadius: corner).stroke(model.theme.muted.opacity(0.55), lineWidth: 1))
    }

    /// The common servers (the core's list): the one typed is selected, tapping one fills the field.
    private var pills: some View {
        let picked = signInSelectedServer(input: homeserver).map(Int.init)
        return FlowLayout(spacing: 8) {
            ForEach(Array(signInServers().enumerated()), id: \.element) { index, server in
                Button {
                    Haptics.selection()
                    homeserver = signInPillClicked(input: homeserver, picked: server)
                    passwordOpen = false
                } label: {
                    HStack(spacing: 8) {
                        ServerFavicon(server: server)
                        Text(server).font(.footnote.weight(.medium))
                    }
                    .padding(.horizontal, 12).frame(height: 32)
                    .foregroundStyle(picked == index ? model.theme.onAccentSolid : model.theme.text)
                    .background(picked == index ? model.theme.accentSolid : Color.clear, in: RoundedRectangle(cornerRadius: 8))
                    .overlay(RoundedRectangle(cornerRadius: 8).stroke(model.theme.muted.opacity(0.55), lineWidth: picked == index ? 0 : 1))
                    .frame(minHeight: 44)
                    .contentShape(Rectangle())
                    .eases(picked)
                }
                .accessibilityLabel("Server \(server)")
                .accessibilityAddTraits(picked == index ? .isSelected : [])
                .testID("server-pill-\(server)")
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func submit() {
        guard !username.isEmpty, !password.isEmpty else {
            model.error = "Enter your username and password."
            return
        }
        Haptics.tap()
        Task { await model.signIn(homeserver: homeserver, username: username, password: password) }
    }

    private func register() {
        Haptics.tap()
        Task { await model.register(homeserver: homeserver, username: username, password: password) }
    }
}

/// Left to right, wrapping to a new line when the next does not fit (Android's FlowRow).
struct FlowLayout: Layout {
    var spacing: CGFloat = 8

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        arrange(proposal.width ?? .infinity, subviews).size
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        for (subview, origin) in zip(subviews, arrange(bounds.width, subviews).origins) {
            subview.place(at: CGPoint(x: bounds.minX + origin.x, y: bounds.minY + origin.y), proposal: .unspecified)
        }
    }

    private func arrange(_ width: CGFloat, _ subviews: Subviews) -> (size: CGSize, origins: [CGPoint]) {
        var origins: [CGPoint] = []
        var x: CGFloat = 0, y: CGFloat = 0, row: CGFloat = 0, widest: CGFloat = 0
        for subview in subviews {
            let size = subview.sizeThatFits(.unspecified)
            if x > 0, x + size.width > width { x = 0; y += row; row = 0 }
            origins.append(CGPoint(x: x, y: y))
            x += size.width + spacing
            row = max(row, size.height)
            widest = max(widest, x - spacing)
        }
        return (CGSize(width: widest, height: y + row), origins)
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
        .eases(image != nil)
        .frame(width: 18, height: 18)
        .accessibilityHidden(true)
        .task {
            if let data = (try? await model.morpheus.serverFavicon(server: server)) ?? nil { image = UIImage(data: data) }
        }
    }
}

/// Android's form buttons: 52 pt high (the label's frame), 10 pt corners, filled (primary) or outlined; dimmed when disabled.
struct FormButtonStyle: ButtonStyle {
    var fill: Color?
    var text: Color
    var stroke: Color?
    var corner: CGFloat
    @Environment(\.isEnabled) private var enabled

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .foregroundStyle(text)
            .background {
                if let fill { RoundedRectangle(cornerRadius: corner).fill(fill) }
                if let stroke { RoundedRectangle(cornerRadius: corner).stroke(stroke, lineWidth: 1) }
            }
            .opacity(enabled ? (configuration.isPressed ? 0.8 : 1) : 0.4)
            .eases(configuration.isPressed)
            .eases(enabled)
    }
}
