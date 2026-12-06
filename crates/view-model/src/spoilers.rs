//! Spoiler pictures (#670): the `SPOILER_` file-name convention Matrix
//! clients share (a picture whose name starts with it is a spoiler), and the
//! reveal state (which spoilers this session has uncovered), kept per account
//! and room so desktop and the phones behave the same.

/// A file whose name starts with this is a spoiler.
pub const SPOILER_PREFIX: &str = "SPOILER_";

/// Whether a file name marks a spoiler.
pub fn is_spoiler_name(name: &str) -> bool {
    name.starts_with(SPOILER_PREFIX)
}

/// The name with the spoiler mark on (`on`) or off, never doubled.
pub fn with_spoiler(name: &str, on: bool) -> String {
    if on {
        if is_spoiler_name(name) {
            name.to_owned()
        } else {
            format!("{SPOILER_PREFIX}{name}")
        }
    } else {
        name.strip_prefix(SPOILER_PREFIX).unwrap_or(name).to_owned()
    }
}

/// The spoilers uncovered so far this session, by account, room and the
/// row's key. Uncovered spoilers stay uncovered while the app runs; they are
/// never saved.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SpoilerReveals {
    uncovered: Vec<(String, String, String)>,
}

impl SpoilerReveals {
    pub const fn new() -> Self {
        Self {
            uncovered: Vec::new(),
        }
    }

    pub fn is_revealed(&self, account: &str, room: &str, key: &str) -> bool {
        self.uncovered
            .iter()
            .any(|(a, r, k)| a == account && r == room && k == key)
    }

    /// Uncovers a spoiler. Uncovering one twice changes nothing.
    pub fn reveal(&mut self, account: &str, room: &str, key: &str) {
        if !self.is_revealed(account, room, key) {
            self.uncovered
                .push((account.to_owned(), room.to_owned(), key.to_owned()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_prefix_marks_and_unmarks_a_name_without_doubling() {
        assert!(is_spoiler_name("SPOILER_cat.png"));
        assert!(!is_spoiler_name("cat.png"));
        assert!(!is_spoiler_name("my_SPOILER_cat.png"));
        assert_eq!(with_spoiler("cat.png", true), "SPOILER_cat.png");
        assert_eq!(with_spoiler("SPOILER_cat.png", true), "SPOILER_cat.png");
        assert_eq!(with_spoiler("SPOILER_cat.png", false), "cat.png");
        assert_eq!(with_spoiler("cat.png", false), "cat.png");
    }

    #[test]
    fn a_reveal_is_kept_per_account_and_room() {
        let mut reveals = SpoilerReveals::default();
        assert!(!reveals.is_revealed("@a:x", "!r:x", "msg-1"));
        reveals.reveal("@a:x", "!r:x", "msg-1");
        reveals.reveal("@a:x", "!r:x", "msg-1");
        assert!(reveals.is_revealed("@a:x", "!r:x", "msg-1"));
        assert!(!reveals.is_revealed("@b:x", "!r:x", "msg-1"));
        assert!(!reveals.is_revealed("@a:x", "!other:x", "msg-1"));
        assert!(!reveals.is_revealed("@a:x", "!r:x", "msg-2"));
        assert_eq!(reveals.uncovered.len(), 1);
    }
}
