//! Password locks on rooms and direct messages, kept on this device only.
//! A lock is a privacy screen, not encryption: the room's messages stay
//! where they are, and the app does not show them (or announce them) until
//! the password is entered. Only a salted Argon2 hash of each password is
//! kept (`locks.json` in the data directory), never the password.
//!
//! The rules: a room with a lock starts locked every time the app starts.
//! Once unlocked it stays so while you look at it; when you are not (you are
//! in another room, or the window is not the one in front) a clock runs, and
//! at the timeout (a setting, 5 minutes unless changed) it locks again. Coming
//! back before that stops the clock. "Lock now" locks at once.

use std::{
    collections::{BTreeMap, HashMap},
    path::Path,
    time::{Duration, Instant},
};

use serde_json::{Value, json};

/// How long an unlocked room that is not being looked at stays unlocked.
pub const DEFAULT_TIMEOUT_SECS: u64 = 300;

/// What the setting offers: seconds, and its words.
pub const TIMEOUT_CHOICES: [(u64, &str); 7] = [
    (60, "1 minute"),
    (300, "5 minutes"),
    (900, "15 minutes"),
    (3600, "1 hour"),
    (14400, "4 hours"),
    (28800, "8 hours"),
    (86400, "1 day"),
];

/// The shortest custom auto-lock time, in seconds.
pub const MIN_CUSTOM_SECS: u64 = 10;
/// The longest custom auto-lock time: 24 hours.
pub const MAX_CUSTOM_SECS: u64 = 24 * 3600;

/// What the custom time's box says when the time is out of range.
pub const CUSTOM_RANGE: &str = "Choose a time of at least 10 seconds and at most 24 hours.";

/// When an unlocked chat that is not looked at locks again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoLock {
    /// As soon as you leave the chat.
    Immediately,
    /// After this many seconds away.
    After(u64),
    /// Only on restart or a manual lock.
    Never,
}

impl AutoLock {
    /// An `After` that is not one of the fixed choices.
    pub fn is_custom(self) -> bool {
        matches!(self, Self::After(secs) if !TIMEOUT_CHOICES.iter().any(|(s, _)| *s == secs))
    }
}

/// The unit of a custom time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeUnit {
    Seconds,
    Minutes,
    Hours,
}

impl TimeUnit {
    pub const ALL: [TimeUnit; 3] = [Self::Seconds, Self::Minutes, Self::Hours];

    pub fn label(self) -> &'static str {
        match self {
            Self::Seconds => "seconds",
            Self::Minutes => "minutes",
            Self::Hours => "hours",
        }
    }

    fn secs(self) -> f64 {
        match self {
            Self::Seconds => 1.0,
            Self::Minutes => 60.0,
            Self::Hours => 3600.0,
        }
    }
}

/// A custom time typed as `number` of `unit`, in seconds, or the message to show.
pub fn parse_custom(number: &str, unit: TimeUnit) -> Result<u64, String> {
    let value: f64 = number
        .trim()
        .parse()
        .ok()
        .filter(|v: &f64| v.is_finite() && *v >= 0.0)
        .ok_or_else(|| "Type a number, like 30.".to_owned())?;
    let secs = (value * unit.secs()).round();
    if secs < MIN_CUSTOM_SECS as f64 || secs > MAX_CUSTOM_SECS as f64 {
        return Err(CUSTOM_RANGE.to_owned());
    }
    Ok(secs as u64)
}

/// A time in words, in the biggest unit that holds it whole.
pub fn describe_secs(secs: u64) -> String {
    use crate::i18n::tn;
    if secs >= 86400 && secs % 86400 == 0 {
        tn("1 day", "%{count} days", secs / 86400)
    } else if secs >= 3600 && secs % 3600 == 0 {
        tn("1 hour", "%{count} hours", secs / 3600)
    } else if secs >= 60 && secs % 60 == 0 {
        tn("1 minute", "%{count} minutes", secs / 60)
    } else {
        tn("1 second", "%{count} seconds", secs)
    }
}


/// The shortest password a lock accepts.
pub const MIN_PASSWORD: usize = 4;

const FILE: &str = "locks.json";

/// What the "set a password" form says a lock is.
pub const LOCK_BLURB: &str = "This chat will open only with the password, on this device: its messages are hidden from the list, notifications, the inbox and search while it is locked. Locks hide this chat in Morpheus on this device; they don't encrypt it further, and other devices are not affected.";

/// What to do about a forgotten password.
pub const FORGOT: &str = "Forgot the password? Removing a forgotten lock means signing out and back in, which clears every lock on this device.";

/// Under a lock screen's password box.
pub const LOCKED_TITLE: &str = "This chat is locked";

/// A notification for a locked room says only this.
pub const NOTIFICATION: &str = "New message in a locked chat";

/// A salted Argon2id hash (in the PHC string form) of `password`.
pub fn hash_password(password: &str) -> Result<String, String> {
    use argon2::{
        Argon2,
        password_hash::{PasswordHasher, SaltString, rand_core::OsRng},
    };
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|err| err.to_string())
}

/// Whether `password` is the one `hash` was made from.
pub fn verify_password(hash: &str, password: &str) -> bool {
    use argon2::{
        Argon2,
        password_hash::{PasswordHash, PasswordVerifier},
    };
    PasswordHash::new(hash)
        .is_ok_and(|parsed| Argon2::default().verify_password(password.as_bytes(), &parsed).is_ok())
}

/// What the "set a password" form says about what was typed, if it is not
/// acceptable.
pub fn password_problem(password: &str, again: &str) -> Option<&'static str> {
    if password.chars().count() < MIN_PASSWORD {
        Some("Use at least 4 characters.")
    } else if password != again {
        Some("The two passwords are different.")
    } else {
        None
    }
}

/// The locks of this device and which of them are open now.
#[derive(Debug, Default)]
pub struct Locks {
    /// Room ID to the hash of its password.
    hashes: BTreeMap<String, String>,
    timeout_secs: Option<u64>,
    never: bool,
    /// A timeout of the tests' choosing (not kept).
    timeout_override: Option<Duration>,
    /// The rooms open now.
    unlocked: std::collections::BTreeSet<String>,
    /// Since when each open room has not been looked at.
    away: HashMap<String, Instant>,
}

impl Locks {
    /// Read from `dir` (no locks where missing or unreadable). Every lock
    /// starts locked.
    pub fn load(dir: &Path) -> Self {
        let kept: Value = std::fs::read_to_string(dir.join(FILE))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or(Value::Null);
        let hashes = kept
            .get("rooms")
            .and_then(Value::as_object)
            .map(|rooms| {
                rooms
                    .iter()
                    .filter_map(|(room, hash)| Some((room.clone(), hash.as_str()?.to_owned())))
                    .collect()
            })
            .unwrap_or_default();
        let timeout_secs = kept.get("timeout_secs").and_then(Value::as_u64);
        let never = kept.get("never").and_then(Value::as_bool).unwrap_or(false);
        Self { hashes, timeout_secs, never, ..Self::default() }
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        let json = json!({ "timeout_secs": self.timeout_secs, "never": self.never, "rooms": self.hashes });
        std::fs::write(dir.join(FILE), json.to_string())
    }

    pub fn timeout(&self) -> Duration {
        self.timeout_override
            .unwrap_or_else(|| Duration::from_secs(self.timeout_secs.unwrap_or(DEFAULT_TIMEOUT_SECS)))
    }

    /// The timeout in seconds, as the setting shows it.
    pub fn timeout_secs(&self) -> u64 {
        self.timeout_secs.unwrap_or(DEFAULT_TIMEOUT_SECS)
    }

    pub fn auto_lock(&self) -> AutoLock {
        match self.timeout_secs() {
            _ if self.never => AutoLock::Never,
            0 => AutoLock::Immediately,
            secs => AutoLock::After(secs),
        }
    }

    pub fn set_auto_lock(&mut self, choice: AutoLock) {
        self.never = choice == AutoLock::Never;
        match choice {
            AutoLock::Immediately => self.timeout_secs = Some(0),
            AutoLock::After(secs) => self.timeout_secs = Some(secs),
            AutoLock::Never => {}
        }
    }

    pub fn set_timeout_secs(&mut self, secs: u64) {
        self.set_auto_lock(AutoLock::After(secs));
    }

    /// For tests: a timeout that is not kept.
    pub fn override_timeout(&mut self, timeout: Duration) {
        self.timeout_override = Some(timeout);
    }

    /// Whether the room has a lock at all.
    pub fn has_lock(&self, room: &str) -> bool {
        self.hashes.contains_key(room)
    }

    /// Whether the room has a lock that is closed now.
    pub fn is_locked(&self, room: &str) -> bool {
        self.has_lock(room) && !self.unlocked.contains(room)
    }

    pub fn hash_of(&self, room: &str) -> Option<&str> {
        self.hashes.get(room).map(String::as_str)
    }

    /// Put a lock on the room (closed at once), made with `hash`.
    pub fn add(&mut self, room: &str, hash: String) {
        self.hashes.insert(room.to_owned(), hash);
        self.unlocked.remove(room);
        self.away.remove(room);
    }

    /// Put a lock on the room that has no app password: on Android the phone's own screen lock
    /// opens it (through the system's BiometricPrompt), so the lock only has to be kept closed
    /// like any other.
    pub fn add_without_password(&mut self, room: &str) {
        self.add(room, String::new());
    }

    /// Take the lock off.
    pub fn remove(&mut self, room: &str) {
        self.hashes.remove(room);
        self.unlocked.remove(room);
        self.away.remove(room);
    }

    /// Drop every lock (signing out).
    pub fn clear(&mut self) {
        self.hashes.clear();
        self.unlocked.clear();
        self.away.clear();
    }

    /// Open the room (its password was right).
    pub fn unlock(&mut self, room: &str) {
        if self.has_lock(room) {
            self.unlocked.insert(room.to_owned());
            self.away.remove(room);
        }
    }

    /// Close the room again.
    pub fn lock(&mut self, room: &str) {
        self.unlocked.remove(room);
        self.away.remove(room);
    }

    /// Whether any lock is open (unlocked), i.e. whether time passing can close one: nothing needs ticking while none is.
    pub fn has_open(&self) -> bool {
        !self.unlocked.is_empty()
    }

    /// Time passes. `watching` is the room being looked at (its window in
    /// front), if any. Returns the rooms that locked now.
    pub fn tick(&mut self, now: Instant, watching: Option<&str>) -> Vec<String> {
        let timeout = self.timeout();
        let never = self.never && self.timeout_override.is_none();
        let mut closed = Vec::new();
        for room in &self.unlocked {
            if Some(room.as_str()) == watching {
                self.away.remove(room);
                continue;
            }
            let since = *self.away.entry(room.clone()).or_insert(now);
            if !never && now.duration_since(since) >= timeout {
                closed.push(room.clone());
            }
        }
        for room in &closed {
            self.lock(room);
        }
        closed
    }
}

/// One row of the auto-lock choices (the Security page's Locked chats): a key to send back, its words, and whether it is the one in use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeoutChoice {
    pub key: String,
    pub label: String,
    pub selected: bool,
}

/// The auto-lock choices as the desktop lists them: Immediately, the fixed times, Never, then Custom (named with its time when one is set).
pub fn timeout_choices(now: AutoLock) -> Vec<TimeoutChoice> {
    use crate::i18n::{t, tf};
    let mut rows = vec![TimeoutChoice { key: "now".into(), label: t("Immediately (when you leave the chat)"), selected: now == AutoLock::Immediately }];
    for (secs, _) in TIMEOUT_CHOICES {
        rows.push(TimeoutChoice { key: secs.to_string(), label: describe_secs(secs), selected: now == AutoLock::After(secs) });
    }
    rows.push(TimeoutChoice { key: "never".into(), label: t("Never (only on restart or Lock now)"), selected: now == AutoLock::Never });
    let custom = match now {
        AutoLock::After(secs) if now.is_custom() => tf("Custom (%{time})", &[("time", &describe_secs(secs))]),
        _ => t("Custom"),
    };
    rows.push(TimeoutChoice { key: "custom".into(), label: custom, selected: now.is_custom() });
    rows
}

/// What a choice's key means (`custom` is not one: it asks for a number and a unit, see `parse_custom`).
pub fn timeout_from_key(key: &str) -> Option<AutoLock> {
    match key {
        "now" => Some(AutoLock::Immediately),
        "never" => Some(AutoLock::Never),
        other => other.parse::<u64>().ok().filter(|s| TIMEOUT_CHOICES.iter().any(|(c, _)| c == s)).map(AutoLock::After),
    }
}

/// The unit named by its label (`seconds`, `minutes`, `hours`).
pub fn unit_from_label(label: &str) -> Option<TimeUnit> {
    TimeUnit::ALL.into_iter().find(|u| u.label() == label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_timeout_choices_mark_the_one_in_use_and_keys_map_back() {
        let picked = |now| timeout_choices(now).into_iter().filter(|c| c.selected).map(|c| c.key).collect::<Vec<_>>();
        assert_eq!(picked(AutoLock::After(300)), ["300"]);
        assert_eq!(picked(AutoLock::Immediately), ["now"]);
        assert_eq!(picked(AutoLock::Never), ["never"]);
        assert_eq!(picked(AutoLock::After(45)), ["custom"]);
        assert_eq!(timeout_from_key("900"), Some(AutoLock::After(900)));
        assert_eq!(timeout_from_key("now"), Some(AutoLock::Immediately));
        assert_eq!(timeout_from_key("custom"), None);
        assert_eq!(timeout_from_key("77"), None);
        assert_eq!(unit_from_label("minutes"), Some(TimeUnit::Minutes));
    }

    #[test]
    fn the_lock_form_says_a_lock_does_not_encrypt() {
        assert!(
            LOCK_BLURB.contains("Locks hide this chat in Morpheus on this device; they don't encrypt it further"),
            "{LOCK_BLURB}"
        );
    }

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("morpheus-locks-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    #[test]
    fn locks_json_holds_a_hash_and_never_the_password() {
        let dir = temp_dir("file");
        let mut locks = Locks::default();
        let hash = hash_password("correct horse").expect("hash");
        locks.add("!dm:server", hash);
        locks.save(&dir).expect("save");
        let text = std::fs::read_to_string(dir.join("locks.json")).expect("read");
        assert!(!text.contains("correct horse"), "the password is not in the file: {text}");
        assert!(text.contains("$argon2"), "an Argon2 hash is: {text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_same_password_gets_different_hashes_and_both_verify() {
        let (a, b) = (hash_password("same").expect("a"), hash_password("same").expect("b"));
        assert_ne!(a, b, "random salt");
        assert!(verify_password(&a, "same") && verify_password(&b, "same"));
        assert!(!verify_password(&a, "other"));
        assert!(!verify_password("not a hash", "same"));
    }

    #[test]
    fn a_lock_without_a_password_keeps_the_chat_locked_and_survives_a_restart() {
        let dir = temp_dir("no-password");
        let mut locks = Locks::default();
        locks.add_without_password("!r:s");
        assert!(locks.has_lock("!r:s") && locks.is_locked("!r:s"), "closed as soon as it is put on");
        locks.unlock("!r:s");
        assert!(!locks.is_locked("!r:s"), "the phone's prompt opened it");
        locks.save(&dir).expect("save");
        let again = Locks::load(&dir);
        assert!(again.has_lock("!r:s") && again.is_locked("!r:s"), "closed after a restart");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_lock_survives_a_restart_closed() {
        let dir = temp_dir("restart");
        let mut locks = Locks::default();
        locks.add("!r:s", hash_password("secret").expect("hash"));
        locks.unlock("!r:s");
        assert!(!locks.is_locked("!r:s"));
        locks.set_timeout_secs(900);
        locks.save(&dir).expect("save");
        let again = Locks::load(&dir);
        assert!(again.has_lock("!r:s") && again.is_locked("!r:s"), "closed after a restart");
        assert_eq!(again.timeout_secs(), 900);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_open_room_locks_after_the_timeout_when_not_looked_at() {
        let mut locks = Locks::default();
        locks.add("!r:s", "hash".into());
        assert!(locks.is_locked("!r:s"), "closed when put on");
        locks.unlock("!r:s");
        let t0 = Instant::now();
        assert!(locks.tick(t0, Some("!r:s")).is_empty(), "looked at: stays");
        assert!(locks.tick(t0 + Duration::from_secs(1000), Some("!r:s")).is_empty(), "looked at for long: stays");
        // Away from t0+1000.
        let away = t0 + Duration::from_secs(1000);
        assert!(locks.tick(away, None).is_empty());
        assert!(locks.tick(away + Duration::from_secs(299), None).is_empty(), "inside the timeout");
        assert!(!locks.is_locked("!r:s"));
        assert_eq!(locks.tick(away + Duration::from_secs(300), None), vec!["!r:s".to_owned()]);
        assert!(locks.is_locked("!r:s"));
    }

    #[test]
    fn coming_back_in_time_stops_the_clock() {
        let mut locks = Locks::default();
        locks.add("!r:s", "hash".into());
        locks.unlock("!r:s");
        let t0 = Instant::now();
        locks.tick(t0, None);
        locks.tick(t0 + Duration::from_secs(200), Some("!r:s"));
        // Gone again: the clock starts over.
        locks.tick(t0 + Duration::from_secs(210), None);
        assert!(locks.tick(t0 + Duration::from_secs(400), None).is_empty());
        assert_eq!(locks.tick(t0 + Duration::from_secs(510), None).len(), 1);
    }

    #[test]
    fn the_timeout_can_be_shortened_for_tests_and_chosen() {
        let mut locks = Locks::default();
        assert_eq!(locks.timeout(), Duration::from_secs(300));
        locks.set_timeout_secs(60);
        assert_eq!(locks.timeout(), Duration::from_secs(60));
        locks.override_timeout(Duration::from_millis(500));
        assert_eq!(locks.timeout(), Duration::from_millis(500));
    }

    #[test]
    fn removing_and_clearing_take_locks_away() {
        let mut locks = Locks::default();
        locks.add("!a:s", "h".into());
        locks.add("!b:s", "h".into());
        locks.remove("!a:s");
        assert!(!locks.has_lock("!a:s") && !locks.is_locked("!a:s"));
        locks.clear();
        assert!(!locks.has_lock("!b:s"));
    }

    #[test]
    fn a_new_password_must_be_long_enough_and_typed_twice() {
        assert!(password_problem("abc", "abc").is_some());
        assert!(password_problem("abcd", "abce").is_some());
        assert!(password_problem("abcd", "abcd").is_none());
    }

    #[test]
    fn a_custom_time_is_a_number_and_a_unit() {
        assert_eq!(parse_custom("30", TimeUnit::Seconds), Ok(30));
        assert_eq!(parse_custom(" 45 ", TimeUnit::Minutes), Ok(2700));
        assert_eq!(parse_custom("2", TimeUnit::Hours), Ok(7200));
        assert_eq!(parse_custom("1.5", TimeUnit::Hours), Ok(5400));
        assert_eq!(parse_custom("24", TimeUnit::Hours), Ok(86_400));
        assert_eq!(parse_custom("10", TimeUnit::Seconds), Ok(10));
    }

    #[test]
    fn out_of_range_or_unreadable_times_are_refused_with_a_message() {
        for (text, unit) in [
            ("9", TimeUnit::Seconds),
            ("0", TimeUnit::Minutes),
            ("25", TimeUnit::Hours),
            ("1441", TimeUnit::Minutes),
            ("86401", TimeUnit::Seconds),
        ] {
            let err = parse_custom(text, unit).expect_err(text);
            assert!(err.contains("10 seconds") && err.contains("24 hours"), "{text}: {err}");
        }
        for text in ["", "abc", "-5", "NaN", "inf"] {
            let err = parse_custom(text, TimeUnit::Minutes).expect_err(text);
            assert!(err.contains("number"), "{text}: {err}");
        }
    }

    #[test]
    fn times_are_worded_in_the_biggest_whole_unit() {
        assert_eq!(describe_secs(10), "10 seconds");
        assert_eq!(describe_secs(60), "1 minute");
        assert_eq!(describe_secs(90), "90 seconds");
        assert_eq!(describe_secs(7200), "2 hours");
        assert_eq!(describe_secs(5400), "90 minutes");
    }

    #[test]
    fn immediately_and_never_are_choices_and_are_kept() {
        let dir = temp_dir("modes");
        let mut locks = Locks::default();
        assert_eq!(locks.auto_lock(), AutoLock::After(300));
        locks.set_auto_lock(AutoLock::Never);
        locks.save(&dir).expect("save");
        assert_eq!(Locks::load(&dir).auto_lock(), AutoLock::Never);
        locks.set_auto_lock(AutoLock::Immediately);
        locks.save(&dir).expect("save");
        assert_eq!(Locks::load(&dir).auto_lock(), AutoLock::Immediately);
        locks.set_auto_lock(AutoLock::After(90));
        locks.save(&dir).expect("save");
        assert_eq!(Locks::load(&dir).auto_lock(), AutoLock::After(90));
        assert!(!AutoLock::After(900).is_custom() && AutoLock::After(90).is_custom());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn never_does_not_lock_and_immediately_locks_on_leaving() {
        let t0 = Instant::now();
        let mut locks = Locks::default();
        locks.add("!r:s", "h".into());
        locks.unlock("!r:s");
        locks.set_auto_lock(AutoLock::Never);
        locks.tick(t0, None);
        assert!(locks.tick(t0 + Duration::from_secs(100_000), None).is_empty());
        assert!(!locks.is_locked("!r:s"));
        locks.set_auto_lock(AutoLock::Immediately);
        assert!(locks.tick(t0, Some("!r:s")).is_empty(), "looked at: stays");
        assert_eq!(locks.tick(t0, None), vec!["!r:s".to_owned()]);
    }
}
