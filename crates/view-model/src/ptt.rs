//! Push to talk (#804): in this input mode the microphone is open only while
//! the talk key is held, and for a short release delay after it, so the end of
//! the last word is not clipped. Mute and deafen always win. Every front end
//! (the global shortcut, `morpheus ptt press|release|toggle`, the call
//! controls' button) feeds the same state machine; time is passed in (ms) so
//! the machine has no clock of its own.

use crate::calls::VoiceFlags;

/// File in the data directory with the mode, delay and shortcut.
pub const PTT_PREFS: &str = "ptt.json";
/// The app id the shortcut portal knows Morpheus by (what `Registry.Register`
/// is given, and what precedes `:push-to-talk` in `hyprland.conf`): reverse-DNS,
/// as the portal requires, and the data directory's name.
pub const PORTAL_APP_ID: &str = "dev.morpheus.Morpheus";
/// How long the microphone stays open after the key is let go.
pub const DEFAULT_RELEASE_DELAY_MS: u64 = 200;
/// The delay slider's range.
pub const MAX_RELEASE_DELAY_MS: u64 = 2000;

/// Settings > Voice > Input mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InputMode {
    #[default]
    VoiceActivity,
    PushToTalk,
}

/// A `ptt` command: from the CLI, the shortcut or the button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Press,
    Release,
    Toggle,
}

impl Action {
    pub fn parse(word: &str) -> Option<Action> {
        match word.trim() {
            "press" => Some(Action::Press),
            "release" => Some(Action::Release),
            "toggle" => Some(Action::Toggle),
            _ => None,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Action::Press => "press",
            Action::Release => "release",
            Action::Toggle => "toggle",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ptt {
    pub mode: InputMode,
    pub release_delay_ms: u64,
    held: bool,
    /// When the delay after a release ends.
    open_until: Option<u64>,
}

impl Default for Ptt {
    fn default() -> Self {
        Self {
            mode: InputMode::VoiceActivity,
            release_delay_ms: DEFAULT_RELEASE_DELAY_MS,
            held: false,
            open_until: None,
        }
    }
}

impl Ptt {
    pub fn apply(&mut self, action: Action, now_ms: u64) {
        match action {
            Action::Press => self.press(),
            Action::Release => self.release(now_ms),
            Action::Toggle => {
                if self.held {
                    self.release(now_ms)
                } else {
                    self.press()
                }
            }
        }
    }

    pub fn press(&mut self) {
        self.held = true;
        self.open_until = None;
    }

    pub fn release(&mut self, now_ms: u64) {
        if self.held {
            self.held = false;
            self.open_until = Some(now_ms + self.release_delay_ms);
        }
    }

    pub fn held(&self) -> bool {
        self.held
    }

    /// The key is down, or was let go less than the delay ago.
    pub fn transmitting(&self, now_ms: u64) -> bool {
        self.held || self.open_until.is_some_and(|end| now_ms < end)
    }

    /// When the microphone closes if nothing else happens (to be woken then).
    pub fn closes_at(&self) -> Option<u64> {
        if self.held { None } else { self.open_until }
    }

    /// Whether the microphone sends: never while muted or deafened; in push
    /// to talk only while transmitting.
    pub fn mic_open(&self, flags: VoiceFlags, now_ms: u64) -> bool {
        !flags.mic_off() && (self.mode == InputMode::VoiceActivity || self.transmitting(now_ms))
    }

    /// Leaving push to talk (or a call ending) forgets a held key.
    pub fn reset(&mut self) {
        self.held = false;
        self.open_until = None;
    }
}

/// Whether the session is Hyprland (it sets this variable for its clients).
pub fn is_hyprland(signature: Option<&str>) -> bool {
    signature.is_some_and(|s| !s.is_empty())
}

/// The lines for `hyprland.conf` that bind `key` (a key name, or `mouse:276`)
/// to push to talk: through the portal when it is there, else the command,
/// which needs both lines (`bindr` fires on release). `command` is the program to run: the
/// path of the running binary, since it is `morpheus-desktop` and not always on PATH.
pub fn hyprland_snippet(portal: bool, key: &str, command: &str) -> String {
    if portal {
        format!(
            "# via the portal (Morpheus registers the \"{PORTAL_APP_ID}:push-to-talk\" shortcut):\nbind  = , {key}, global, {PORTAL_APP_ID}:push-to-talk\n"
        )
    } else {
        format!(
            "# via the command (works with any portal setup):\nbind  = , {key}, exec, {command} ptt press\nbindr = , {key}, exec, {command} ptt release\n"
        )
    }
}

/// What Settings > Voice keeps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PttPrefs {
    pub mode: InputMode,
    pub release_delay_ms: u64,
    /// The shortcut as its owner names it (a key or `mouse:276`); none by default.
    pub shortcut: Option<String>,
}

impl Default for PttPrefs {
    fn default() -> Self {
        Self {
            mode: InputMode::VoiceActivity,
            release_delay_ms: DEFAULT_RELEASE_DELAY_MS,
            shortcut: None,
        }
    }
}

pub fn read_prefs(data_dir: &std::path::Path) -> PttPrefs {
    let saved: serde_json::Value = std::fs::read(data_dir.join(PTT_PREFS))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    PttPrefs {
        mode: match saved.get("mode").and_then(|v| v.as_str()) {
            Some("push-to-talk") => InputMode::PushToTalk,
            _ => InputMode::VoiceActivity,
        },
        release_delay_ms: saved
            .get("release_delay_ms")
            .and_then(|v| v.as_u64())
            .unwrap_or(DEFAULT_RELEASE_DELAY_MS)
            .min(MAX_RELEASE_DELAY_MS),
        shortcut: saved
            .get("shortcut")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
    }
}

pub fn write_prefs(data_dir: &std::path::Path, prefs: &PttPrefs) -> std::io::Result<()> {
    let json = serde_json::json!({
        "mode": match prefs.mode {
            InputMode::VoiceActivity => "voice-activity",
            InputMode::PushToTalk => "push-to-talk",
        },
        "release_delay_ms": prefs.release_delay_ms,
        "shortcut": prefs.shortcut,
    });
    std::fs::write(data_dir.join(PTT_PREFS), json.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ptt() -> Ptt {
        Ptt {
            mode: InputMode::PushToTalk,
            ..Ptt::default()
        }
    }

    #[test]
    fn voice_activity_ignores_the_key() {
        let p = Ptt::default();
        assert!(p.mic_open(VoiceFlags::default(), 0));
    }

    #[test]
    fn push_to_talk_is_silent_until_pressed() {
        let mut p = ptt();
        assert!(!p.mic_open(VoiceFlags::default(), 0));
        p.press();
        assert!(p.mic_open(VoiceFlags::default(), 5));
        assert!(p.mic_open(VoiceFlags::default(), 99_999), "held means transmit");
    }

    #[test]
    fn it_stays_open_for_the_release_delay_then_closes() {
        let mut p = ptt();
        p.press();
        p.release(1000);
        assert!(p.mic_open(VoiceFlags::default(), 1199));
        assert!(!p.mic_open(VoiceFlags::default(), 1200));
        assert_eq!(p.closes_at(), Some(1200));
    }

    #[test]
    fn pressing_again_in_the_delay_keeps_it_open() {
        let mut p = ptt();
        p.press();
        p.release(1000);
        p.press();
        assert!(p.mic_open(VoiceFlags::default(), 5000));
        assert_eq!(p.closes_at(), None);
    }

    #[test]
    fn a_zero_delay_closes_at_the_release() {
        let mut p = ptt();
        p.release_delay_ms = 0;
        p.press();
        p.release(10);
        assert!(!p.transmitting(10));
    }

    #[test]
    fn mute_and_deafen_win_over_the_key() {
        let mut p = ptt();
        p.press();
        let muted = VoiceFlags { muted: true, deafened: false };
        let deaf = VoiceFlags { muted: false, deafened: true };
        assert!(!p.mic_open(muted, 0));
        assert!(!p.mic_open(deaf, 0));
    }

    #[test]
    fn toggle_flips_between_talking_and_not() {
        let mut p = ptt();
        p.apply(Action::Toggle, 0);
        assert!(p.held());
        p.apply(Action::Toggle, 100);
        assert!(!p.held());
        assert!(p.transmitting(150) && !p.transmitting(300));
    }

    #[test]
    fn a_release_without_a_press_does_nothing() {
        let mut p = ptt();
        p.release(10);
        assert!(!p.transmitting(11));
    }

    #[test]
    fn the_hyprland_instructions_match_the_way_chosen() {
        assert!(is_hyprland(Some("abc")) && !is_hyprland(Some("")) && !is_hyprland(None));
        let portal = hyprland_snippet(true, "mouse:276", "morpheus-desktop");
        assert!(portal.contains("bind  = , mouse:276, global, dev.morpheus.Morpheus:push-to-talk"));
        assert!(!portal.contains("exec"));
        let cli = hyprland_snippet(false, "F13", "/nix/store/x/bin/morpheus-desktop");
        assert!(cli.contains("bind  = , F13, exec, /nix/store/x/bin/morpheus-desktop ptt press"));
        assert!(cli.contains("bindr = , F13, exec, /nix/store/x/bin/morpheus-desktop ptt release"));
    }

    #[test]
    fn actions_parse() {
        for a in [Action::Press, Action::Release, Action::Toggle] {
            assert_eq!(Action::parse(a.word()), Some(a));
        }
        assert_eq!(Action::parse("jump"), None);
    }

    #[test]
    fn prefs_round_trip_and_default() {
        let dir = std::env::temp_dir().join(format!("ptt-prefs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(read_prefs(&dir), PttPrefs::default());
        let prefs = PttPrefs {
            mode: InputMode::PushToTalk,
            release_delay_ms: 350,
            shortcut: Some("mouse:276".into()),
        };
        write_prefs(&dir, &prefs).unwrap();
        assert_eq!(read_prefs(&dir), prefs);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
