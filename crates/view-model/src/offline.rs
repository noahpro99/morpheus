//! The offline bar (#580 on Android, the desktop's too): a slim bar at the top of the window while the sync cannot reach the server.
//! The wording and what counts as offline are shared, so both apps say and mean the same.

/// What the bar says.
pub const BAR: &str = "Offline: messages will send when you're back";

/// Whether a sync state (`Session::sync_state`: "running", "offline", "error", ...) puts the bar up.
pub fn is_offline(sync_state: &str) -> bool {
    matches!(sync_state, "offline" | "error")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_is_up_for_offline_and_error_only() {
        assert!(is_offline("offline"));
        assert!(is_offline("error"));
        for state in ["running", "idle", "terminated", ""] {
            assert!(!is_offline(state), "{state}");
        }
    }

    #[test]
    fn the_wording_is_translated() {
        assert_eq!(crate::i18n::t_in("es", BAR), "Sin conexión: los mensajes se enviarán cuando vuelvas");
    }
}
