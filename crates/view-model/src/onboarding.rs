//! First-run onboarding (#934): the steps a person sets up once per device after the first
//! sign-in. The phone and the desktop show the same steps, in the same order, so they live
//! here rather than in either app; each app draws a step with the rows its Settings already
//! has. The "seen" state is the device's, not the account's: later sign-ins and added accounts
//! do not bring the flow back (Settings > Help can reopen it on purpose).

use std::path::Path;

/// The file that marks this device as set up (a JSON object; see [`mark_seen`]).
pub const FILE: &str = "onboarding.json";

/// What the flow is called where it is shown.
pub const TITLE: &str = "Set up Morpheus";

/// The button that finishes it on any step.
pub const SKIP: &str = "Set up later";

/// The step buttons.
pub const BACK: &str = "Back";
pub const NEXT: &str = "Next";
pub const DONE: &str = "Done";

/// One step of the flow, in the order the flow shows them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Step {
    /// Appearance's theme tiles (Material You, the built-in themes, the custom colour).
    Theme,
    /// Appearance's layout: chat bubbles, the left rail or bottom-first lists, the zoom.
    Layout,
    /// My Account's display name and picture.
    Profile,
    /// Notifications: the device's notifications and what they show (and, on the phone, push).
    Notifications,
}

impl Step {
    /// Every step, in order.
    pub const ALL: [Step; 4] = [
        Step::Theme,
        Step::Layout,
        Step::Profile,
        Step::Notifications,
    ];

    /// A stable name for the step (the e2e tags and the saved state).
    pub fn key(self) -> &'static str {
        match self {
            Step::Theme => "theme",
            Step::Layout => "layout",
            Step::Profile => "profile",
            Step::Notifications => "notifications",
        }
    }

    /// The step's name on screen, translated in the language in use.
    pub fn title(self) -> &'static str {
        match self {
            Step::Theme => crate::i18n::ts("Theme"),
            Step::Layout => crate::i18n::ts("Layout"),
            Step::Profile => crate::i18n::ts("Your profile"),
            Step::Notifications => crate::i18n::ts("Notifications"),
        }
    }

    /// Where it is in the flow (0-based).
    pub fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|step| *step == self)
            .unwrap_or_default()
    }

    /// The step after this one; none after the last (the flow is done).
    pub fn next(self) -> Option<Step> {
        Self::ALL.get(self.index() + 1).copied()
    }

    /// The step before this one; none on the first.
    pub fn previous(self) -> Option<Step> {
        self.index()
            .checked_sub(1)
            .and_then(|index| Self::ALL.get(index))
            .copied()
    }
}

/// Whether the flow was already finished (or skipped) on this device.
pub fn seen(dir: &Path) -> bool {
    dir.join(FILE).exists()
}

/// Whether the flow should open after this sign-in: only on a device that has never seen it.
pub fn due(dir: &Path) -> bool {
    !seen(dir)
}

/// Keeps that this device has seen the flow. Written as JSON so a later format can grow.
pub fn mark_seen(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join(FILE), serde_json::json!({ "seen": true }).to_string())
}

/// Brings the flow back (Settings > Help asks for it): the device is no longer marked.
pub fn reopen(dir: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(dir.join(FILE)) {
        Err(err) if err.kind() != std::io::ErrorKind::NotFound => Err(err),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "morpheus-onboarding-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    #[test]
    fn a_device_that_never_finished_the_flow_is_due_once() {
        let dir = temp_dir("due");
        assert!(due(&dir), "a fresh device shows the flow");
        mark_seen(&dir).expect("mark");
        assert!(seen(&dir));
        assert!(!due(&dir), "a device that has seen it does not show it again");
        reopen(&dir).expect("reopen");
        assert!(due(&dir), "Help can bring it back");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_steps_run_theme_then_layout_then_profile_then_notifications() {
        assert_eq!(
            Step::ALL.map(Step::key),
            ["theme", "layout", "profile", "notifications"]
        );
        assert_eq!(Step::Theme.index(), 0);
        assert_eq!(Step::Theme.next(), Some(Step::Layout));
        assert_eq!(Step::Notifications.previous(), Some(Step::Profile));
        assert_eq!(Step::Notifications.next(), None, "the last step finishes the flow");
        assert_eq!(Step::Theme.previous(), None, "there is no Back from the first step");
    }
}
