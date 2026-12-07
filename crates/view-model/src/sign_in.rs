//! The sign-in screen's shared rules (#768): the server pills under the homeserver input, which pill is selected for what is typed,
//! and which sign-in controls show for what the homeserver offers. Every app uses these; none keeps its own copy.

/// The server the sign-in screen starts on: its pill is selected and it fills the homeserver input.
pub const DEFAULT_SERVER: &str = "matrix.org";

/// The pills under the homeserver input, in order: this app's own server, the biggest public one, and a long-running public server
/// with open registration (tchncs.de, run by a German privacy collective).
pub const SERVERS: [&str; 3] = ["morpheuschat.org", DEFAULT_SERVER, "tchncs.de"];

/// The pills, as an owned list for the apps.
pub fn servers() -> Vec<String> {
    SERVERS.iter().map(|s| (*s).to_owned()).collect()
}

/// `input` as a bare lowercase host: no spaces, scheme or trailing slashes.
fn bare(input: &str) -> String {
    let input = input.trim().to_lowercase();
    let input = input.strip_prefix("https://").or_else(|| input.strip_prefix("http://")).unwrap_or(&input);
    input.trim_end_matches('/').to_owned()
}

/// The pill whose server is what the input holds, if any. Typing anything else (a different server, a half-typed name) selects none.
pub fn selected_server(input: &str) -> Option<usize> {
    let host = bare(input);
    SERVERS.iter().position(|server| *server == host)
}

/// Which sign-in controls show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    /// The "Single sign-on" button, the one primary button when the server offers it.
    pub sso_button: bool,
    /// The login flows are not known yet: the single sign-on button shows, disabled, and the password parts stay hidden (#812).
    pub sso_loading: bool,
    /// The greyed "Use username and password" row that expands the fields.
    pub password_toggle: bool,
    /// The username and password fields and their sign-in button.
    pub password_fields: bool,
}

/// What shows for a server that offers `password` and/or `sso`, with the password row `expanded` or not.
/// With single sign-on it is the only button and the fields wait behind the row; without it the fields show at once;
/// with only single sign-on there is no row.
pub fn layout(password: bool, sso: bool, expanded: bool) -> Layout {
    Layout {
        sso_button: sso,
        sso_loading: false,
        password_toggle: sso && password,
        password_fields: password && (!sso || expanded),
    }
}

/// What shows for the typed `server` when its login flows are `flows` (`(password, sso)`), or still unknown (`None`) (#812).
/// Until they are known the single sign-on layout shows, loading, never the password fields (no flash of the wrong form);
/// with no server typed nothing shows.
pub fn flows_layout(server: &str, flows: Option<(bool, bool)>, expanded: bool) -> Layout {
    if bare(server).is_empty() {
        return layout(false, false, expanded);
    }
    match flows {
        Some((password, sso)) => layout(password, sso, expanded),
        None => Layout { sso_button: true, sso_loading: true, password_toggle: false, password_fields: false },
    }
}

/// The homeserver input after the pill for `picked` is clicked: that server, or empty when it is the pill already selected for `input` (#812).
pub fn pill_clicked(input: &str, picked: &str) -> String {
    if bare(input) == picked { String::new() } else { picked.to_owned() }
}

/// The error message for a single sign-on the server turned out not to support: the app then opens the username and password section.
pub fn sso_unsupported_message() -> String {
    morpheus_core::Error::SsoUnsupported.to_string()
}

/// Whether an error message is [`sso_unsupported_message`].
pub fn is_sso_unsupported(message: &str) -> bool {
    message.trim() == sso_unsupported_message()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_server_is_a_pill() {
        assert_eq!(SERVERS.len(), 3);
        assert_eq!(selected_server(DEFAULT_SERVER), Some(1));
        assert_eq!(SERVERS[0], "morpheuschat.org");
    }

    #[test]
    fn a_pill_is_selected_only_for_its_own_server() {
        assert_eq!(selected_server("morpheuschat.org"), Some(0));
        assert_eq!(selected_server("  Matrix.org/ "), Some(1));
        assert_eq!(selected_server("https://tchncs.de"), Some(2));
        assert_eq!(selected_server("matrix.or"), None);
        assert_eq!(selected_server("http://localhost:8008"), None);
        assert_eq!(selected_server(""), None);
    }

    #[test]
    fn single_sign_on_is_the_only_button_until_the_password_row_opens() {
        let closed = layout(true, true, false);
        assert_eq!(closed, Layout { sso_button: true, sso_loading: false, password_toggle: true, password_fields: false });
        let open = layout(true, true, true);
        assert_eq!(open, Layout { sso_button: true, sso_loading: false, password_toggle: true, password_fields: true });
    }

    #[test]
    fn a_password_only_server_shows_the_fields_and_no_row() {
        for expanded in [false, true] {
            assert_eq!(layout(true, false, expanded), Layout { sso_button: false, sso_loading: false, password_toggle: false, password_fields: true });
        }
    }

    #[test]
    fn a_single_sign_on_only_server_has_no_row_and_no_fields() {
        for expanded in [false, true] {
            assert_eq!(layout(false, true, expanded), Layout { sso_button: true, sso_loading: false, password_toggle: false, password_fields: false });
        }
    }

    #[test]
    fn the_single_sign_on_refusal_is_recognised_by_its_message() {
        assert_eq!(sso_unsupported_message(), "This server doesn't support single sign-on");
        assert!(is_sso_unsupported(" This server doesn't support single sign-on\n"));
        assert!(!is_sso_unsupported("Could not reach example.org"));
    }

    #[test]
    fn until_the_flows_are_known_single_sign_on_shows_loading_and_never_the_password_fields() {
        for expanded in [false, true] {
            let loading = flows_layout("example.org", None, expanded);
            assert_eq!(loading, Layout { sso_button: true, sso_loading: true, password_toggle: false, password_fields: false });
        }
        // Once known, the usual layouts: a password-only server shows the fields.
        assert_eq!(flows_layout("example.org", Some((true, false)), false), layout(true, false, false));
        assert!(!flows_layout("example.org", Some((true, false)), false).sso_loading);
        assert_eq!(flows_layout("example.org", Some((true, true)), false), layout(true, true, false));
        // Nothing typed: nothing to load.
        assert_eq!(flows_layout("  ", None, false), layout(false, false, false));
    }

    #[test]
    fn clicking_the_selected_pill_clears_the_input_and_another_pill_fills_it() {
        assert_eq!(pill_clicked("matrix.org", "matrix.org"), "");
        assert_eq!(pill_clicked(" https://Matrix.org/ ", "matrix.org"), "");
        assert_eq!(pill_clicked("", "matrix.org"), "matrix.org");
        assert_eq!(pill_clicked("matrix.org", "tchncs.de"), "tchncs.de");
        assert_eq!(pill_clicked("matrix.or", "matrix.org"), "matrix.org");
    }

    #[test]
    fn a_server_with_nothing_shows_nothing() {
        assert_eq!(layout(false, false, true), Layout { sso_button: false, sso_loading: false, password_toggle: false, password_fields: false });
    }
}
