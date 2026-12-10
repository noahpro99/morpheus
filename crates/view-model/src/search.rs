//! The room search panel without a toolkit: what it asks, how long it waits
//! after typing, and what its results area shows for each outcome. It also
//! understands `from:` filters (`from:bob hello`, `from:"Bob Smith"`), names
//! the people it can suggest after one, and which people a result may come
//! from.

use std::collections::HashSet;

use morpheus_core::{Member, SearchHit};

use crate::format::{calendar_date, clock_time};

/// Quiet time after typing before searching, in milliseconds.
pub const DEBOUNCE_MS: u64 = 250;
/// Most results shown.
pub const LIMIT: usize = 50;
/// Most people suggested after `from:`.
pub const SUGGESTIONS: usize = 8;
/// The input's placeholder.
pub const PLACEHOLDER: &str = "Search messages";
/// The note under it.
pub const NOTE: &str = "Searches the messages this device has loaded.";
/// What is shown when nothing matched.
pub const NONE_FOUND: &str = "No messages found.";

/// A picked `from:` person's chip label.
pub fn from_chip_label(name: &str) -> String {
    format!("from: {name}")
}

/// One result as listed: who, when, what.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HitRow {
    pub event_id: String,
    pub sender: String,
    /// `YYYY-MM-DD HH:MM`.
    pub when: String,
    pub body: String,
}

impl HitRow {
    pub fn new(hit: &SearchHit) -> Self {
        Self {
            event_id: hit.event_id.clone(),
            sender: hit.sender_name.clone(),
            when: format!(
                "{} {}",
                calendar_date(hit.timestamp_ms),
                clock_time(hit.timestamp_ms)
            ),
            body: hit.body.clone(),
        }
    }
}

/// A query split into `from:` people and the free text to look for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parsed {
    /// The `from:` values as typed (a display name, `@localpart` or MXID).
    pub senders: Vec<String>,
    /// What is left to search for.
    pub text: String,
}

/// A `from:` word, with its place in the query.
struct Token<'a> {
    start: usize,
    end: usize,
    text: &'a str,
}

/// Split a query into whitespace-separated words; a `"` keeps the spaces
/// inside it in the same word (a display name with spaces).
fn tokens(query: &str) -> Vec<Token<'_>> {
    let bytes = query.as_bytes();
    let mut out = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        while at < bytes.len() && bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        if at >= bytes.len() {
            break;
        }
        let start = at;
        let mut quoted = false;
        while at < bytes.len() {
            match bytes[at] {
                b'"' => quoted = !quoted,
                c if c.is_ascii_whitespace() && !quoted => break,
                _ => {}
            }
            at += 1;
        }
        out.push(Token {
            start,
            end: at,
            text: &query[start..at],
        });
    }
    out
}

/// The value after `from:` in `word` (`None` when the word is not one).
fn from_value(word: &str) -> Option<&str> {
    let (prefix, value) = word.split_at_checked(5)?;
    prefix.eq_ignore_ascii_case("from:").then_some(value)
}

/// A value without the quotes around it.
fn unquote(value: &str) -> &str {
    value
        .trim()
        .trim_start_matches('"')
        .trim_end_matches('"')
        .trim()
}

/// Split `query` into its `from:` people and its free text.
pub fn parse(query: &str) -> Parsed {
    let mut parsed = Parsed::default();
    for token in tokens(query) {
        match from_value(token.text) {
            Some(value) => {
                let value = unquote(value);
                if !value.is_empty() {
                    parsed.senders.push(value.to_owned());
                }
            }
            None => {
                if !parsed.text.is_empty() {
                    parsed.text.push(' ');
                }
                parsed.text.push_str(token.text);
            }
        }
    }
    parsed
}

/// What is typed after the last `from:` word, for the people suggestions
/// (`Some("")` right after `from:`).
pub fn from_prefix(query: &str) -> Option<&str> {
    if query.is_empty() || query.ends_with(char::is_whitespace) {
        return None;
    }
    let last = tokens(query).pop()?;
    let value = from_value(last.text)?;
    Some(unquote(value))
}

/// The query with the last `from:` word (what [`from_prefix`] looks at)
/// replaced by `from:"name" `.
pub fn accept_from(query: &str, name: &str) -> String {
    let clean = name.replace('"', "");
    let token = format!("from:\"{clean}\" ");
    match tokens(query).pop() {
        Some(last) if from_value(last.text).is_some() => {
            format!("{}{token}", &query[..last.start])
        }
        _ if query.is_empty() || query.ends_with(' ') => format!("{query}{token}"),
        _ => format!("{query} {token}"),
    }
}

/// The `from:` word a Backspace at `caret` deletes whole (the one the caret
/// is inside or right after).
pub fn from_token_before_caret(query: &str, caret: usize) -> Option<std::ops::Range<usize>> {
    tokens(query)
        .into_iter()
        .find(|token| {
            from_value(token.text).is_some() && caret > token.start && caret <= token.end
        })
        .map(|token| token.start..token.end)
}

/// Where a hit may come from: no `from:` people means anyone.
pub fn matches_senders(hit: &SearchHit, senders: &[String]) -> bool {
    hit.matches_senders(senders)
}

/// The people to suggest for `typed`, best first: an exact name or localpart,
/// then one that starts with it, then one that contains it; ties by name.
/// Each person appears once.
pub fn from_suggestions(members: &[Member], typed: &str) -> Vec<Member> {
    let wanted = typed.trim().trim_start_matches('@').to_lowercase();
    let mut found: Vec<(u8, String, &Member)> = members
        .iter()
        .filter_map(|member| {
            let name = member.name.to_lowercase();
            let local = member.user_id.localpart().to_lowercase();
            let id = member.user_id.as_str().to_lowercase();
            let score = if wanted.is_empty() {
                0
            } else if name == wanted || local == wanted || id == format!("@{wanted}") {
                0
            } else if name.starts_with(&wanted) || local.starts_with(&wanted) {
                1
            } else if name.contains(&wanted) || local.contains(&wanted) {
                2
            } else {
                return None;
            };
            Some((score, name, member))
        })
        .collect();
    found.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    let mut seen = HashSet::new();
    found
        .into_iter()
        .filter(|(_, _, member)| seen.insert(member.user_id.to_string()))
        .take(SUGGESTIONS)
        .map(|(_, _, member)| member.clone())
        .collect()
}

/// What the area under the box shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Results {
    /// Nothing asked yet (or the box is empty).
    Idle,
    Error(String),
    /// Asked, and nothing matched.
    Empty,
    Hits(Vec<HitRow>),
}

/// The results area for the query last searched (`settled`) and what the
/// search gave back (`None` while it runs).
pub fn results(settled: &str, outcome: Option<&Result<Vec<SearchHit>, String>>) -> Results {
    match outcome {
        None => Results::Idle,
        Some(Err(err)) => Results::Error(err.clone()),
        Some(Ok(hits)) if hits.is_empty() => {
            if !is_query(settled) {
                Results::Idle
            } else {
                Results::Empty
            }
        }
        Some(Ok(hits)) => Results::Hits(hits.iter().map(HitRow::new).collect()),
    }
}

/// Whether a query is worth asking the server or index about (free text, or a
/// `from:` person to list).
pub fn is_query(text: &str) -> bool {
    let parsed = parse(text);
    !parsed.text.trim().is_empty() || !parsed.senders.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use morpheus_core::{MemberRole, OwnedUserId};

    fn hit(id: &str, sender_id: &str, sender_name: &str, body: &str) -> SearchHit {
        SearchHit {
            event_id: id.into(),
            sender_id: sender_id.into(),
            sender_name: sender_name.into(),
            body: body.into(),
            timestamp_ms: 0,
        }
    }

    fn member(name: &str, user_id: &str) -> Member {
        Member {
            user_id: OwnedUserId::try_from(user_id).expect("user id"),
            name: name.into(),
            avatar: None,
            role: MemberRole::Member,
            power_level: 0,
            is_ignored: false,
        }
    }

    #[test]
    fn nothing_is_shown_until_a_search_comes_back() {
        assert_eq!(results("okapi", None), Results::Idle);
        assert_eq!(results("", Some(&Ok(Vec::new()))), Results::Idle);
        assert_eq!(results("  ", Some(&Ok(Vec::new()))), Results::Idle);
    }

    #[test]
    fn no_hits_for_a_real_query_says_so() {
        assert_eq!(results("okapi", Some(&Ok(Vec::new()))), Results::Empty);
    }

    #[test]
    fn a_from_person_alone_is_a_query() {
        assert_eq!(results("from:bob", Some(&Ok(Vec::new()))), Results::Empty);
        assert_eq!(results("from:", Some(&Ok(Vec::new()))), Results::Idle);
    }

    #[test]
    fn errors_are_passed_on() {
        assert_eq!(
            results("okapi", Some(&Err("offline".into()))),
            Results::Error("offline".into())
        );
    }

    #[test]
    fn hits_list_sender_time_and_text() {
        let Results::Hits(rows) = results(
            "okapi",
            Some(&Ok(vec![
                hit("$a", "@alice:localhost", "alice", "an okapi in the forest"),
                hit("$b", "@bob:localhost", "bob", "another okapi"),
            ])),
        ) else {
            panic!("hits expected");
        };
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].event_id, "$a");
        assert_eq!(rows[0].sender, "alice");
        assert_eq!(rows[0].body, "an okapi in the forest");
        assert_eq!(rows[0].when.len(), "1970-01-01 00:00".len());
        assert!(rows[0].when.contains(' '));
    }

    #[test]
    fn blank_queries_are_not_asked() {
        assert!(!is_query("   "));
        assert!(is_query(" a "));
    }

    #[test]
    fn from_takes_a_person_out_of_the_text() {
        assert_eq!(
            parse("from:bob hello"),
            Parsed {
                senders: vec!["bob".into()],
                text: "hello".into()
            }
        );
        assert_eq!(
            parse("hello from:bob"),
            Parsed {
                senders: vec!["bob".into()],
                text: "hello".into()
            }
        );
        assert_eq!(parse("hello").senders, Vec::<String>::new());
        assert_eq!(parse("hello").text, "hello");
    }

    #[test]
    fn from_takes_a_localpart_or_a_whole_user_id() {
        assert_eq!(parse("from:@bob hello").senders, ["@bob"]);
        assert_eq!(
            parse("from:@bob:localhost hello").senders,
            ["@bob:localhost"]
        );
    }

    #[test]
    fn from_takes_a_quoted_display_name_with_spaces() {
        assert_eq!(
            parse("from:\"Bob Smith\" hello"),
            Parsed {
                senders: vec!["Bob Smith".into()],
                text: "hello".into()
            }
        );
        assert_eq!(from_prefix("from:\"Bob Sm"), Some("Bob Sm"));
    }

    #[test]
    fn several_from_people_are_any_of_them() {
        assert_eq!(
            parse("from:bob from:carol hi there"),
            Parsed {
                senders: vec!["bob".into(), "carol".into()],
                text: "hi there".into()
            }
        );
    }

    #[test]
    fn an_empty_from_is_not_a_person() {
        assert_eq!(parse("from:").senders, Vec::<String>::new());
        assert_eq!(from_prefix("from:"), Some(""));
        assert_eq!(from_prefix("bob"), None);
    }

    #[test]
    fn the_prefix_is_only_the_last_from_word() {
        assert_eq!(from_prefix("from:bo"), Some("bo"));
        assert_eq!(from_prefix("hello from:ca"), Some("ca"));
        assert_eq!(from_prefix("from:bob hello"), None);
        assert_eq!(from_prefix("from:bob "), None, "a finished word is not being typed");
        assert_eq!(from_prefix("from:\"bob\" "), None);
    }

    #[test]
    fn accepting_replaces_the_word_being_typed() {
        assert_eq!(accept_from("from:bo", "bob"), "from:\"bob\" ");
        assert_eq!(accept_from("hello from:b", "bob"), "hello from:\"bob\" ");
        assert_eq!(accept_from("hello ", "bob"), "hello from:\"bob\" ");
        assert_eq!(accept_from("hello", "bob"), "hello from:\"bob\" ");
        assert_eq!(accept_from("", "bob"), "from:\"bob\" ");
    }

    #[test]
    fn backspace_deletes_the_from_word_whole() {
        assert_eq!(from_token_before_caret("from:bob", 8), Some(0..8));
        assert_eq!(from_token_before_caret("hello from:bob", 14), Some(6..14));
        assert_eq!(from_token_before_caret("from:bob hello", 8), Some(0..8));
        assert_eq!(from_token_before_caret("from:bob hello", 10), None);
        assert_eq!(from_token_before_caret("bob", 3), None);
    }

    #[test]
    fn a_sender_is_named_by_display_name_localpart_or_user_id() {
        let from_bob = hit("$a", "@bob:localhost", "Bob", "hello");
        assert!(matches_senders(&from_bob, &["Bob".into()]));
        assert!(matches_senders(&from_bob, &["bob".into()]));
        assert!(matches_senders(&from_bob, &["@bob".into()]));
        assert!(matches_senders(&from_bob, &["@bob:localhost".into()]));
        assert!(matches_senders(&from_bob, &["BOB".into()]));
        assert!(!matches_senders(&from_bob, &["carol".into()]));
        assert!(matches_senders(&from_bob, &[]));
    }

    #[test]
    fn people_are_suggested_by_name_or_id_best_first() {
        let people = [
            member("Carol", "@carol:localhost"),
            member("Bobby", "@bobby:localhost"),
            member("Bob", "@bob:localhost"),
        ];
        let names = |list: Vec<Member>| list.into_iter().map(|m| m.name).collect::<Vec<_>>();
        assert_eq!(names(from_suggestions(&people, "bo")), ["Bob", "Bobby"]);
        assert_eq!(
            names(from_suggestions(&people, "@car")),
            ["Carol"],
            "a localpart finds them too"
        );
        assert_eq!(names(from_suggestions(&people, "carol")), ["Carol"]);
        assert_eq!(
            names(from_suggestions(&people, "")),
            ["Bob", "Bobby", "Carol"],
            "with nothing typed everyone, by name"
        );
    }

    #[test]
    fn suggestion_lists_are_deduplicated() {
        let people = [
            member("Bob", "@bob:localhost"),
            member("Bob", "@bob:localhost"),
        ];
        assert_eq!(from_suggestions(&people, "bob").len(), 1);
    }

    #[test]
    fn a_picked_person_is_a_from_chip() {
        assert_eq!(from_chip_label("Bob"), "from: Bob");
    }
}
