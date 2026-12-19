import AuthenticationServices
import UIKit

/// Single sign-on through the system's web authentication sheet (#1009): the homeserver's sign-on page opens in an `ASWebAuthenticationSession`, which
/// returns to the app by the `morpheus` scheme (`morpheus://sso?loginToken=...`), as Android's `morpheus://sso` does. No loopback server is held open: the
/// app was suspended while Safari waited on one, and the sign-on's token expired before the redirect ("compat SSO login expired").
@MainActor
final class SsoSession: NSObject, ASWebAuthenticationPresentationContextProviding {
    static let scheme = "morpheus"
    static let redirect = "morpheus://sso"

    private var session: ASWebAuthenticationSession?

    /// Shows `url` and waits for the redirect; the `loginToken` it carries. `nil` when the person closed the sheet.
    func run(url: URL) async throws -> String? {
        try await withCheckedThrowingContinuation { continuation in
            let session = ASWebAuthenticationSession(url: url, callbackURLScheme: Self.scheme) { callback, error in
                if let error {
                    if (error as? ASWebAuthenticationSessionError)?.code == .canceledLogin { continuation.resume(returning: nil) } else { continuation.resume(throwing: error) }
                    return
                }
                if let token = callback.flatMap(Self.loginToken) { continuation.resume(returning: token) } else { continuation.resume(throwing: SsoError.noToken) }
            }
            session.presentationContextProvider = self
            self.session = session
            if !session.start() { continuation.resume(throwing: SsoError.couldNotOpen) }
        }
    }

    /// The `loginToken` query parameter of a `morpheus://sso` redirect.
    static func loginToken(_ url: URL) -> String? {
        URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems?.first { $0.name == "loginToken" }?.value
    }

    func presentationAnchor(for session: ASWebAuthenticationSession) -> ASPresentationAnchor {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        return scenes.flatMap(\.windows).first { $0.isKeyWindow } ?? scenes.first.flatMap { ASPresentationAnchor(windowScene: $0) } ?? ASPresentationAnchor()
    }
}

enum SsoError: Error {
    case couldNotOpen
    case noToken
}

extension AppModel {
    /// A failure as the person is told it: the core's sentence for one it worded, never the enum's raw description or a URL.
    static func sentence(_ error: Error) -> String {
        switch error {
        case let FfiError.Failed(reason) where !reason.contains("://"): return reason
        case SsoError.couldNotOpen: return "The sign-in page could not be opened."
        case SsoError.noToken: return "The sign-in did not finish. Try again."
        default: return "Signing in did not work. Check your connection and try again."
        }
    }

    /// Single sign-on (#1009): the homeserver's page in the system's sheet, back by `morpheus://sso`, then the core finishes with the `loginToken`.
    func signInWithSso(homeserver: String) async {
        signingIn = true
        error = nil
        let server = homeserver.trimmingCharacters(in: .whitespacesAndNewlines)
        do {
            let link = try await morpheus.ssoUrl(homeserver: server, redirectUrl: SsoSession.redirect)
            if let url = URL(string: link) {
                let sheet = SsoSession()
                if let token = try await sheet.run(url: url) {
                    finishSignIn(try await morpheus.loginToken(homeserver: server, token: token))
                }
            } else {
                error = Self.sentence(SsoError.couldNotOpen)
            }
        } catch {
            self.error = Self.sentence(error)
        }
        signingIn = false
    }
}
