//! The offline bar (#580 on Android, the desktop's too): a slim bar at the top of the window while the sync cannot reach the server.
//! The wording and the rule are shared, so both apps say and mean the same.
//!
//! The rule (#605): a sync that fails is not yet "offline". The long poll is cut whenever an app is in the background (and a phone puts
//! the radio to sleep), so every switch away and back used to flash the bar. The bar comes up only after the sync has failed for
//! [`GRACE_MS`] in a row **while the app was in front**; coming back to the app starts that wait again, and the first good state clears it.

/// What the bar says.
pub const BAR: &str = "Offline: messages will send when you're back";

/// How long the sync has to keep failing, with the app in front, before the bar comes up.
pub const GRACE_MS: u64 = 3_000;

/// Whether a sync state (`Session::sync_state`: "running", "offline", "error", ...) is a failing one.
pub fn is_offline(sync_state: &str) -> bool {
    matches!(sync_state, "offline" | "error")
}

/// The bar's state: fed the sync state now and then (only while the app is in front), it says whether the bar is up.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Watch {
    /// Since when (ms, any clock the caller keeps) the sync has been failing with the app in front.
    failing_since: Option<u64>,
}

impl Watch {
    pub fn new() -> Self {
        Self::default()
    }

    /// The app came to the front: whatever failed meanwhile is not held against the connection, and the wait starts again.
    pub fn resumed(&mut self, now_ms: u64) {
        if self.failing_since.is_some() {
            self.failing_since = Some(now_ms);
        }
    }

    /// Look at the sync state at `now_ms`; whether the bar is up.
    pub fn sample(&mut self, sync_state: &str, now_ms: u64) -> bool {
        if !is_offline(sync_state) {
            self.failing_since = None;
            return false;
        }
        let since = *self.failing_since.get_or_insert(now_ms);
        now_ms.saturating_sub(since) >= GRACE_MS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rule_knows_failing_states() {
        assert!(is_offline("offline"));
        assert!(is_offline("error"));
        for state in ["running", "idle", "terminated", ""] {
            assert!(!is_offline(state), "{state}");
        }
    }

    #[test]
    fn a_failure_shorter_than_the_grace_never_shows_the_bar() {
        let mut watch = Watch::new();
        assert!(!watch.sample("running", 0));
        assert!(!watch.sample("offline", 1_000));
        assert!(!watch.sample("offline", 1_000 + GRACE_MS - 1));
        assert!(!watch.sample("running", 1_000 + GRACE_MS), "the first good state clears it");
        assert!(!watch.sample("offline", 10_000));
        assert!(watch.sample("offline", 10_000 + GRACE_MS), "a failure that goes on shows it");
        assert!(watch.sample("error", 20_000), "and it stays up");
        assert!(!watch.sample("running", 20_001));
    }

    #[test]
    fn coming_back_to_the_app_starts_the_wait_again() {
        let mut watch = Watch::new();
        assert!(!watch.sample("offline", 0));
        // The app was in the background for 30 s with the sync cut: nothing was sampled. It comes back.
        watch.resumed(30_000);
        assert!(!watch.sample("offline", 30_100), "no bar the moment the app is back");
        assert!(!watch.sample("offline", 30_000 + GRACE_MS - 1));
        assert!(watch.sample("offline", 30_000 + GRACE_MS), "a failure that goes on in front shows it");
        // Resuming while the bar is up starts the wait again too.
        watch.resumed(40_000);
        assert!(!watch.sample("offline", 40_100));
        // Resuming with nothing failing changes nothing.
        let mut ok = Watch::new();
        ok.resumed(5);
        assert!(!ok.sample("offline", 6));
    }

    #[test]
    fn the_wording_is_translated() {
        assert_eq!(crate::i18n::t_in("es", BAR), "Sin conexión: los mensajes se enviarán cuando vuelvas");
    }
}
