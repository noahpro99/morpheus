//! The Friends page without a toolkit (`apps/desktop/src/friends.rs`):
//! its tabs, the list's heading and rows, and the New Message form's states.
//! Matrix has no friendship, so a friend is a name in a private list and
//! there are no requests or presence tabs: just All and New Message.

use crate::nicknames::{NickMap, shown_name};

/// The page's tabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    All,
    NewMessage,
}

impl Tab {
    pub fn label(self) -> &'static str {
        match self {
            Tab::All => "All",
            Tab::NewMessage => "New Message",
        }
    }
}

/// The tab showing: the one picked, else the friends if there are any,
/// else the way to add someone comes first.
pub fn effective_tab(picked: Option<Tab>, friends: usize) -> Tab {
    picked.unwrap_or(if friends == 0 {
        Tab::NewMessage
    } else {
        Tab::All
    })
}

pub const EMPTY_TITLE: &str = "No friends yet";
pub const EMPTY_HINT: &str =
    "Add someone from their menu: right-click (or press and hold) their name.";
pub const NEW_MESSAGE_TITLE: &str = "New Message";
pub const NEW_MESSAGE_HINT: &str =
    "Message someone by their username, or their full Matrix ID for someone on another server.";
pub const NEW_MESSAGE_PLACEHOLDER: &str = "Username or @name:server";

/// The heading over the list.
pub fn count_heading(count: usize) -> String {
    crate::i18n::tf("All friends — %{count}", &[("count", &crate::i18n::number(count as u64))])
}

/// What a friend's row shows: the name (your nickname for them first), and
/// the line under it (their status, else their Matrix ID).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FriendRow {
    pub name: String,
    pub subtitle: String,
}

/// A friend's row, from what is known of their profile (`None` until it has
/// loaded: the ID's local part stands in).
pub fn friend_row(
    nicknames: &NickMap,
    user_id: &str,
    profile: Option<(&str, Option<&str>)>,
) -> FriendRow {
    let local = user_id
        .trim_start_matches('@')
        .split(':')
        .next()
        .unwrap_or(user_id);
    let (name, status) = match profile {
        Some((name, status)) => (name, status),
        None => (local, None),
    };
    FriendRow {
        name: shown_name(nicknames, user_id, name),
        subtitle: status.map_or(user_id, crate::game::plain).to_owned(),
    }
}

/// The New Message form.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewMessage {
    pub typed: String,
    pub busy: bool,
    pub failed: Option<String>,
}

impl NewMessage {
    /// Typing clears the last refusal.
    pub fn typed(&mut self, text: &str) {
        self.typed = text.to_owned();
        self.failed = None;
    }

    pub fn can_submit(&self) -> bool {
        !self.typed.trim().is_empty() && !self.busy
    }

    pub fn button_label(&self) -> &'static str {
        if self.busy { "Opening…" } else { "Message" }
    }

    /// Submitting: what to look up, or nothing (empty, or already going).
    pub fn begin(&mut self) -> Option<String> {
        if !self.can_submit() {
            return None;
        }
        self.busy = true;
        Some(self.typed.clone())
    }

    /// The outcome: on success the box empties; on failure the reason shows.
    pub fn finish(&mut self, outcome: Result<(), String>) {
        self.busy = false;
        match outcome {
            Ok(()) => self.typed.clear(),
            Err(reason) => self.failed = Some(reason),
        }
    }
}

/// Messaging yourself is refused.
pub fn check_target(own: Option<&str>, found: &str) -> Result<(), String> {
    if own == Some(found) {
        Err("That is you.".to_owned())
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_tab_depends_on_having_friends() {
        assert_eq!(effective_tab(None, 0), Tab::NewMessage);
        assert_eq!(effective_tab(None, 3), Tab::All);
        assert_eq!(effective_tab(Some(Tab::All), 0), Tab::All);
        assert_eq!(effective_tab(Some(Tab::NewMessage), 3), Tab::NewMessage);
    }

    #[test]
    fn the_heading_counts() {
        assert_eq!(count_heading(2), "All friends — 2");
    }

    #[test]
    fn a_row_is_the_name_over_status_or_id() {
        let mut nicks = NickMap::new();
        let loading = friend_row(&nicks, "@bob:x", None);
        assert_eq!(loading.name, "bob");
        assert_eq!(loading.subtitle, "@bob:x");
        let loaded = friend_row(&nicks, "@bob:x", Some(("Bob B", Some("out to lunch"))));
        assert_eq!(loaded.name, "Bob B");
        assert_eq!(loaded.subtitle, "out to lunch");
        let no_status = friend_row(&nicks, "@bob:x", Some(("Bob B", None)));
        assert_eq!(no_status.subtitle, "@bob:x");
        nicks.insert("@bob:x".into(), "Bobby".into());
        assert_eq!(friend_row(&nicks, "@bob:x", Some(("Bob B", None))).name, "Bobby");
    }

    #[test]
    fn the_form_needs_text_and_goes_once() {
        let mut form = NewMessage::default();
        assert!(!form.can_submit());
        assert_eq!(form.begin(), None);
        form.typed("  ");
        assert!(!form.can_submit());
        form.typed("alice");
        assert_eq!(form.button_label(), "Message");
        assert_eq!(form.begin().as_deref(), Some("alice"));
        assert_eq!(form.button_label(), "Opening…");
        assert_eq!(form.begin(), None, "already going");
    }

    #[test]
    fn a_refusal_shows_until_typing_and_success_empties_the_box() {
        let mut form = NewMessage::default();
        form.typed("nobody-here");
        form.begin();
        form.finish(Err("No one is called @nobody-here:x.".into()));
        assert!(!form.busy);
        assert_eq!(form.failed.as_deref(), Some("No one is called @nobody-here:x."));
        form.typed("alice");
        assert_eq!(form.failed, None);
        form.begin();
        form.finish(Ok(()));
        assert_eq!(form.typed, "");
    }

    #[test]
    fn you_cannot_message_yourself() {
        assert!(check_target(Some("@a:x"), "@a:x").is_err());
        assert!(check_target(Some("@a:x"), "@b:x").is_ok());
        assert!(check_target(None, "@b:x").is_ok());
    }
}

/// Whether a friend's row shows under what is typed in an invite list's
/// filter: their name, nickname or Matrix ID has it (any case); an empty
/// filter shows everyone.
pub fn matches_filter(row: &FriendRow, user_id: &str, filter: &str) -> bool {
    let filter = filter.trim().to_lowercase();
    filter.is_empty()
        || row.name.to_lowercase().contains(&filter)
        || user_id.to_lowercase().contains(&filter)
}

#[cfg(test)]
mod filter_tests {
    use super::*;

    #[test]
    fn the_filter_matches_name_or_id_in_any_case() {
        let row = FriendRow { name: "Bobby".into(), subtitle: String::new() };
        assert!(matches_filter(&row, "@bob:localhost", ""));
        assert!(matches_filter(&row, "@bob:localhost", " BOB"));
        assert!(matches_filter(&row, "@robert:localhost", "bobb"));
        assert!(matches_filter(&row, "@bob:localhost", "localhost"));
        assert!(!matches_filter(&row, "@bob:localhost", "carol"));
    }
}

/// Which source a suggested person came from, in priority order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum SuggestionGroup {
    Friend,
    DmContact,
    Other,
}

/// One candidate person passed into `people_suggestions`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersonCandidate {
    pub user_id: String,
    pub name: String,
    /// Latest DM activity timestamp in milliseconds since epoch (0 if none/unknown).
    pub last_activity_ms: u64,
}

/// One ranked suggestion returned by `people_suggestions`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SuggestedPerson {
    pub user_id: String,
    pub name: String,
    pub group: SuggestionGroup,
    pub last_activity_ms: u64,
}

/// Extracts DM contacts from `rooms` (joined DMs with a known `dm_user`,
/// excluding bridged rooms), deduplicated by `user_id` keeping the most
/// recent `latest_ms`.
pub fn dm_contacts_from_rooms(
    rooms: &[morpheus_core::RoomSummary],
    nicknames: &NickMap,
) -> Vec<PersonCandidate> {
    let mut by_user: std::collections::HashMap<String, PersonCandidate> =
        std::collections::HashMap::new();
    for room in rooms {
        if !room.is_dm || room.is_space || room.invited || room.bridge.is_some() {
            continue;
        }
        let Some(user) = &room.dm_user else {
            continue;
        };
        let user_id = user.to_string();
        let name = shown_name(nicknames, &user_id, &room.name);
        by_user
            .entry(user_id.clone())
            .and_modify(|existing| {
                if room.latest_ms > existing.last_activity_ms {
                    existing.last_activity_ms = room.latest_ms;
                    if !name.is_empty() {
                        existing.name = name.clone();
                    }
                }
            })
            .or_insert(PersonCandidate {
                user_id,
                name,
                last_activity_ms: room.latest_ms,
            });
    }
    by_user.into_values().collect()
}

/// Ranks and filters people suggestions for any people picker:
/// 1. Friends come first, then DM contacts, then others.
/// 2. Deduplicated by `user_id` (a friend who is also a DM contact appears once
///    as a `Friend`, keeping the highest `last_activity_ms`).
/// 3. Within each group: most recent activity first (`last_activity_ms`
///    descending), then name ascending (case-insensitive), then `user_id`.
/// 4. `query` filters all groups the same way (case-insensitive substring on
///    `name` or `user_id`, trimmed; empty shows all).
pub fn people_suggestions(
    friends: &[PersonCandidate],
    dm_contacts: &[PersonCandidate],
    others: &[PersonCandidate],
    query: &str,
) -> Vec<SuggestedPerson> {
    let mut merged: std::collections::HashMap<String, SuggestedPerson> =
        std::collections::HashMap::new();

    for (group, list) in [
        (SuggestionGroup::Friend, friends),
        (SuggestionGroup::DmContact, dm_contacts),
        (SuggestionGroup::Other, others),
    ] {
        for c in list {
            merged
                .entry(c.user_id.clone())
                .and_modify(|existing| {
                    if c.last_activity_ms > existing.last_activity_ms {
                        existing.last_activity_ms = c.last_activity_ms;
                    }
                    if existing.name.is_empty() && !c.name.is_empty() {
                        existing.name = c.name.clone();
                    }
                })
                .or_insert_with(|| SuggestedPerson {
                    user_id: c.user_id.clone(),
                    name: c.name.clone(),
                    group,
                    last_activity_ms: c.last_activity_ms,
                });
        }
    }

    let q = query.trim().to_lowercase();
    let mut out: Vec<SuggestedPerson> = merged
        .into_values()
        .filter(|p| {
            q.is_empty()
                || p.name.to_lowercase().contains(&q)
                || p.user_id.to_lowercase().contains(&q)
        })
        .collect();

    out.sort_by(|a, b| {
        a.group
            .cmp(&b.group)
            .then_with(|| b.last_activity_ms.cmp(&a.last_activity_ms))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.user_id.to_lowercase().cmp(&b.user_id.to_lowercase()))
    });
    out
}

#[cfg(test)]
mod people_suggestions_tests {
    use super::*;

    fn cand(id: &str, name: &str, ms: u64) -> PersonCandidate {
        PersonCandidate { user_id: id.into(), name: name.into(), last_activity_ms: ms }
    }

    #[test]
    fn friends_come_first_then_dm_contacts_then_others_with_dedup() {
        let friends = [
            cand("@bob:x", "Bob", 0),
            cand("@alice:x", "Alice", 0),
        ];
        let dms = [
            cand("@bob:x", "Bob", 9000),
            cand("@carol:x", "Carol", 5000),
            cand("@dave:x", "Dave", 10000),
        ];
        let others = [
            cand("@carol:x", "Carol", 0),
            cand("@eve:x", "Eve", 0),
        ];
        let ranked = people_suggestions(&friends, &dms, &others, "");
        let ids: Vec<(&str, SuggestionGroup)> = ranked
            .iter()
            .map(|p| (p.user_id.as_str(), p.group))
            .collect();
        assert_eq!(
            ids,
            [
                ("@bob:x", SuggestionGroup::Friend),
                ("@alice:x", SuggestionGroup::Friend),
                ("@dave:x", SuggestionGroup::DmContact),
                ("@carol:x", SuggestionGroup::DmContact),
                ("@eve:x", SuggestionGroup::Other),
            ]
        );
    }

    #[test]
    fn within_each_group_recent_activity_then_name() {
        let dms = [
            cand("@zoe:x", "Zoe", 0),
            cand("@amy:x", "amy", 0),
            cand("@carol:x", "Carol", 100),
            cand("@dan:x", "Dan", 500),
        ];
        let ranked = people_suggestions(&[], &dms, &[], "");
        let names: Vec<&str> = ranked.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Dan", "Carol", "amy", "Zoe"]);
    }

    #[test]
    fn typing_filters_all_groups_by_name_or_id() {
        let friends = [cand("@bob:x", "Bobby", 0)];
        let dms = [cand("@carol:x", "Carol", 200)];
        let others = [cand("@carl:x", "Carl", 0)];
        let by_name = people_suggestions(&friends, &dms, &others, " CA ");
        let ids: Vec<&str> = by_name.iter().map(|p| p.user_id.as_str()).collect();
        assert_eq!(ids, ["@carol:x", "@carl:x"]);

        let by_id = people_suggestions(&friends, &dms, &others, "@bob");
        assert_eq!(by_id.len(), 1);
        assert_eq!(by_id[0].user_id, "@bob:x");
    }
}
