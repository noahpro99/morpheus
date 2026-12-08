//! The command palette's actions (Ctrl+K): what the palette offers besides
//! rooms and people, each with an icon and its shortcut as key caps, and the
//! fuzzy match that finds them. Shared by the desktop and mobile apps; what an
//! action does is the app's.

use crate::settings::SettingsPage;

/// What an action asks the app to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaletteAction {
    CreateServer,
    Discover,
    /// Settings on its first page.
    Settings,
    /// Settings on one page.
    SettingsPage(SettingsPage),
    StartDm,
    /// Lists the accounts signed in on this device, to switch to one.
    SwitchAccount,
    /// Signs another account in without signing out of this one.
    AddAccount,
    /// Join by address: a room alias, ID or link.
    Join,
    ToggleTheme,
    ToggleStreamer,
    ToggleMute,
    ToggleDeafen,
    LeaveCall,
    Shortcuts,
    Inbox,
    CheckForUpdates,
    Acknowledgements,
    /// The running version's patch notes.
    WhatsNew,
    /// Close the window; the app goes on in the background (the tray).
    CloseToBackground,
    /// End the app altogether, the background too.
    Quit,
    Restart,
}

/// What the labels depend on.
#[derive(Clone, Copy, Debug, Default)]
pub struct PaletteState {
    pub in_call: bool,
    pub muted: bool,
    pub deafened: bool,
    pub streamer: bool,
    /// The light theme is on (the toggle goes to dark, else to light).
    pub light: bool,
    /// No window of its own (a phone): no Startup page.
    pub no_window: bool,
    /// There is a tray to go on running in: Close to background is offered.
    pub background: bool,
    /// The accounts signed in on this device; with one, the palette offers
    /// adding another instead of switching.
    pub accounts: usize,
}

/// One row of the palette.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaletteEntry {
    pub action: PaletteAction,
    pub label: String,
    pub icon: &'static str,
    /// The shortcut, key by key ("Ctrl", "Shift", "N"); empty when it has none.
    pub keys: Vec<&'static str>,
    /// Other words that find it.
    pub words: &'static str,
}

/// The actions to offer now, in the order shown when nothing is typed.
pub fn actions(state: PaletteState) -> Vec<PaletteEntry> {
    let entry = |action, label: &str, icon, keys: &[&'static str], words| PaletteEntry {
        action,
        label: label.to_owned(),
        icon,
        keys: keys.to_vec(),
        words,
    };
    let mut list = vec![
        entry(PaletteAction::CreateServer, "Create a server", "plus", &["Ctrl", "Shift", "N"], "new community space add make guild"),
        entry(PaletteAction::Discover, "Discover servers", "compass", &[], "browse explore public directory find search"),
        entry(PaletteAction::StartDm, "Start a DM", "message-circle", &[], "dm direct message chat friend person talk"),
    ];
    // One account has nothing to switch to: offer signing another one in.
    list.push(if state.accounts > 1 {
        entry(PaletteAction::SwitchAccount, "Switch account", "users", &[], "switch account accounts profiles users change signed in")
    } else {
        entry(PaletteAction::AddAccount, "Add account", "user-plus", &[], "add account switch accounts profiles users sign in another login")
    });
    list.extend([
        entry(PaletteAction::Join, "Join by address", "log-in", &[], "join room server alias link matrix.to id knock invite enter"),
        entry(PaletteAction::Settings, "Settings", "settings", &["Ctrl", ","], "preferences options"),
    ]);
    list.extend(SettingsPage::listed(!state.no_window).into_iter().map(|page| PaletteEntry {
        action: PaletteAction::SettingsPage(page),
        label: crate::i18n::tf("Settings: %{page}", &[("page", &crate::i18n::t(page.label()))]),
        icon: page.glyph(),
        keys: Vec::new(),
        words: "preferences options",
    }));
    list.push(entry(
        PaletteAction::ToggleTheme,
        if state.light { "Switch to the dark theme" } else { "Switch to the light theme" },
        "palette",
        &[],
        "toggle theme dark light appearance night day mode colour color",
    ));
    list.push(entry(
        PaletteAction::ToggleStreamer,
        if state.streamer { "Turn off streamer mode" } else { "Turn on streamer mode" },
        "eye-off",
        &[],
        "toggle streamer mode hide privacy stream obs twitch recording",
    ));
    list.push(entry(
        PaletteAction::ToggleMute,
        if state.muted || state.deafened { "Unmute" } else { "Mute" },
        if state.muted || state.deafened { "mic-off" } else { "mic" },
        &["Ctrl", "Shift", "M"],
        "microphone mic toggle voice unmute silence",
    ));
    list.push(entry(
        PaletteAction::ToggleDeafen,
        if state.deafened { "Undeafen" } else { "Deafen" },
        "headphones",
        &["Ctrl", "Shift", "D"],
        "headphones sound toggle voice undeafen listen",
    ));
    if state.in_call {
        list.push(entry(PaletteAction::LeaveCall, "Leave call", "phone-off", &[], "hang up hangup disconnect end call leave"));
    }
    list.extend([
        entry(PaletteAction::Inbox, "Inbox", "inbox", &["Ctrl", "I"], "mentions notifications invites"),
        entry(PaletteAction::Shortcuts, "Keyboard shortcuts", "circle-help", &["Ctrl", "/"], "hotkeys keys help keybindings keybinds hotkey"),
        entry(PaletteAction::CheckForUpdates, "Check for updates", "refresh-cw", &[], "update upgrade version updates new release"),
        entry(PaletteAction::Acknowledgements, "Acknowledgements", "heart", &[], "about credits licenses thanks"),
        entry(PaletteAction::WhatsNew, "What's new", "info", &[], "patch notes changelog release notes version updates"),
    ]);
    if state.background {
        list.push(entry(
            PaletteAction::CloseToBackground,
            "Close to background",
            "minus",
            &[],
            "hide tray minimise minimize window keep running background",
        ));
    }
    list.push(entry(PaletteAction::Quit, "Quit Morpheus", "log-out", &["Ctrl", "Q"], "exit close end stop shutdown leave"));
    list.push(entry(PaletteAction::Restart, "Restart Morpheus", "refresh-cw", &[], "reboot relaunch reload reopen refresh"));
    list
}

/// How well `needle` matches `text` as a fuzzy (in-order, not necessarily
/// adjacent) match, case aside: `None` when it does not match; higher is
/// better (prefixes, word starts and runs score more).
pub fn fuzzy_score(needle: &str, text: &str) -> Option<i32> {
    let hay: Vec<char> = text.chars().flat_map(char::to_lowercase).collect();
    let want: Vec<char> = needle
        .chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect();
    if want.is_empty() {
        return Some(0);
    }
    // The best score of matching the first `i + 1` letters with the last one
    // at each place of the text.
    let mut best: Vec<Option<i32>> = vec![None; hay.len()];
    for (i, letter) in want.iter().enumerate() {
        let mut next: Vec<Option<i32>> = vec![None; hay.len()];
        for j in 0..hay.len() {
            if hay[j] != *letter {
                continue;
            }
            let here = 10
                + if j == 0 {
                    30
                } else if !hay[j - 1].is_alphanumeric() {
                    20
                } else {
                    0
                };
            let before = if i == 0 {
                Some(-(j.min(10) as i32))
            } else {
                (0..j)
                    .filter_map(|k| {
                        best[k].map(|score| {
                            score + if k + 1 == j { 15 } else { -((j - k - 1).min(10) as i32) }
                        })
                    })
                    .max()
            };
            next[j] = before.map(|b| b + here);
        }
        best = next;
    }
    best.into_iter().flatten().max()
}

/// The entries matching `needle`, best first (all of them, in order, when it
/// is empty).
pub fn search(entries: Vec<PaletteEntry>, needle: &str) -> Vec<PaletteEntry> {
    if needle.trim().is_empty() {
        return entries;
    }
    let mut scored: Vec<(i32, usize, PaletteEntry)> = entries
        .into_iter()
        .enumerate()
        .filter_map(|(index, entry)| {
            let label = fuzzy_score(needle, &entry.label).map(|s| s + 20);
            let words = fuzzy_score(needle, entry.words);
            label.max(words).map(|score| (score, index, entry))
        })
        .collect();
    scored.sort_by_key(|(score, index, _)| (std::cmp::Reverse(*score), *index));
    scored.into_iter().map(|(_, _, entry)| entry).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(entries: &[PaletteEntry]) -> Vec<&str> {
        entries.iter().map(|e| e.label.as_str()).collect()
    }

    #[test]
    fn the_actions_the_issue_lists_are_there_with_icons() {
        let all = actions(PaletteState::default());
        for want in [
            PaletteAction::CreateServer,
            PaletteAction::Discover,
            PaletteAction::Settings,
            PaletteAction::StartDm,
            PaletteAction::Join,
            PaletteAction::ToggleTheme,
            PaletteAction::ToggleStreamer,
            PaletteAction::ToggleMute,
            PaletteAction::ToggleDeafen,
        ] {
            assert!(all.iter().any(|e| e.action == want), "{want:?} is offered");
        }
        assert!(all.iter().all(|e| !e.icon.is_empty() && !e.label.is_empty()));
        for page in SettingsPage::listed(true) {
            assert!(
                all.iter().any(|e| e.action == PaletteAction::SettingsPage(page)),
                "a row for the {page:?} page"
            );
        }
    }

    #[test]
    fn shortcuts_come_as_key_caps() {
        let all = actions(PaletteState::default());
        let keys = |a| all.iter().find(|e| e.action == a).expect("entry").keys.clone();
        assert_eq!(keys(PaletteAction::CreateServer), ["Ctrl", "Shift", "N"]);
        assert_eq!(keys(PaletteAction::Settings), ["Ctrl", ","]);
        assert_eq!(keys(PaletteAction::ToggleMute), ["Ctrl", "Shift", "M"]);
        assert!(keys(PaletteAction::Discover).is_empty());
    }

    #[test]
    fn one_account_offers_adding_and_several_offer_switching() {
        let one = actions(PaletteState { accounts: 1, ..PaletteState::default() });
        let add = one.iter().find(|e| e.action == PaletteAction::AddAccount).expect("Add account");
        assert_eq!(add.label, "Add account");
        assert!(!one.iter().any(|e| e.action == PaletteAction::SwitchAccount));
        let several = actions(PaletteState { accounts: 2, ..PaletteState::default() });
        assert!(several.iter().any(|e| e.action == PaletteAction::SwitchAccount));
        assert!(!several.iter().any(|e| e.action == PaletteAction::AddAccount));
        // "switch" and "account" both find it first.
        for word in ["switch", "account"] {
            let found = search(several.clone(), word);
            assert_eq!(found.first().map(|e| e.action), Some(PaletteAction::SwitchAccount), "{word}");
        }
        // With one account, "switch" still finds the offer to add another.
        let found = search(one, "switch");
        assert!(found.iter().any(|e| e.action == PaletteAction::AddAccount), "{:?}", labels(&found));
    }

    #[test]
    fn leave_call_is_offered_only_in_a_call_and_labels_follow_the_state() {
        let idle = actions(PaletteState::default());
        assert!(!idle.iter().any(|e| e.action == PaletteAction::LeaveCall));
        assert!(labels(&idle).contains(&"Mute"));
        assert!(labels(&idle).contains(&"Deafen"));
        let busy = actions(PaletteState { in_call: true, muted: true, deafened: true, streamer: true, light: true, no_window: false, background: false, accounts: 2 });
        assert!(busy.iter().any(|e| e.action == PaletteAction::LeaveCall));
        assert!(labels(&busy).contains(&"Unmute"));
        assert!(labels(&busy).contains(&"Undeafen"));
        assert!(labels(&busy).contains(&"Turn off streamer mode"));
        assert!(labels(&busy).contains(&"Switch to the dark theme"));
        assert!(labels(&idle).contains(&"Switch to the light theme"));
    }

    #[test]
    fn fuzzy_matching_finds_in_order_letters_and_ranks_tight_matches_first() {
        assert!(fuzzy_score("crsv", "Create a server").is_some());
        assert!(fuzzy_score("zzz", "Create a server").is_none());
        assert!(fuzzy_score("", "anything").is_some());
        // Letters must come in order.
        assert!(fuzzy_score("revres", "Create a server").is_none());
        // A prefix beats a scattered match; a word start beats the middle of one.
        assert!(fuzzy_score("set", "Settings") > fuzzy_score("set", "Create a server"));
        assert!(fuzzy_score("ser", "Create a server") > fuzzy_score("ser", "Observer"));
    }

    #[test]
    fn searching_finds_actions_by_label_or_other_words_best_first() {
        let all = actions(PaletteState::default());
        let found = search(all.clone(), "dm");
        assert_eq!(found[0].action, PaletteAction::StartDm, "{:?}", labels(&found));
        let found = search(all.clone(), "dark");
        assert!(found.iter().any(|e| e.action == PaletteAction::ToggleTheme), "words find the theme toggle");
        let found = search(all.clone(), "crsv");
        assert_eq!(found[0].action, PaletteAction::CreateServer);
        assert!(search(all.clone(), "qqqqq").is_empty());
        assert_eq!(search(all.clone(), "").len(), all.len());
        let found = search(all, "voice");
        assert!(found.iter().any(|e| e.action == PaletteAction::SettingsPage(SettingsPage::VoiceVideo)));
    }
}

#[cfg(test)]
mod app_actions {
    use super::*;

    #[test]
    fn close_to_background_quit_and_restart_are_offered() {
        let all = actions(PaletteState::default());
        let find = |a| all.iter().find(|e| e.action == a);
        assert_eq!(find(PaletteAction::Quit).expect("quit").label, "Quit Morpheus");
        assert_eq!(find(PaletteAction::Quit).expect("quit").keys, ["Ctrl", "Q"]);
        assert_eq!(find(PaletteAction::Restart).expect("restart").label, "Restart Morpheus");
        // Closing to the background needs somewhere to go (a tray).
        assert!(find(PaletteAction::CloseToBackground).is_none());
        let with_tray = actions(PaletteState { background: true, ..PaletteState::default() });
        assert_eq!(
            with_tray.iter().find(|e| e.action == PaletteAction::CloseToBackground).expect("entry").label,
            "Close to background"
        );
        let found = search(with_tray, "quit");
        assert_eq!(found[0].action, PaletteAction::Quit);
    }

    #[test]
    fn whats_new_is_found_by_patch_notes_and_changelog() {
        let all = actions(PaletteState::default());
        for word in ["what's new", "patch notes", "changelog", "release notes"] {
            let found = search(all.clone(), word);
            assert_eq!(found.first().map(|e| e.action), Some(PaletteAction::WhatsNew), "{word}");
        }
    }
}

/// One action of a right-click menu that applies to where you are, offered by
/// the palette: the menu's own item, named for its target ("Leave #general").
#[derive(Clone, Debug, PartialEq)]
pub struct ContextEntry {
    pub label: String,
    pub icon: &'static str,
    pub action: crate::menu::MenuAction,
}

/// The palette's contextual actions from one menu's `items` (the room's, the
/// server's: built by the same functions that draw the menus, so the two never
/// drift): each item with an action, and the choices of a "Notifications"
/// submenu, labelled for `subject` ("#general", "Projects").
pub fn contextual(items: &[crate::menu::MenuItem], subject: &str) -> Vec<ContextEntry> {
    contextual_where(items, subject, |_| true)
}

/// A DM's menu actions for the palette (`subject` is "@name"): Pin, Close DM,
/// Mute and Mark as read, from `room_menu::dm_menu`; the rest of that menu
/// (block, ignore, friend) is the person's, offered with the member actions.
pub fn contextual_dm(items: &[crate::menu::MenuItem], subject: &str) -> Vec<ContextEntry> {
    use crate::menu::MenuAction as A;
    contextual_where(items, subject, |action| {
        matches!(
            action,
            A::PinDm(..) | A::CloseDm(_) | A::Mute(..) | A::Unmute(_) | A::MarkRead(_) | A::MarkRoomUnread(_) | A::Favorite(..)
        )
    })
}

/// The actions of the call you are in for the palette, from
/// `calls::call_menu` and `calls::call_card_items` (the latter named for the person).
pub fn contextual_call(items: &[crate::menu::MenuItem], subject: &str) -> Vec<ContextEntry> {
    contextual_where(items, subject, |_| true)
}

/// What a palette entry says it does, to what, and for how long (#298): the
/// target is always named and a mute always says how long, so "Mute server" and
/// "Notifications: Mute" never sit side by side meaning the same thing.
fn action_label(item: &crate::menu::MenuItem, action: &crate::menu::MenuAction, prefix: &str, subject: &str) -> String {
    use crate::menu::MenuAction as A;
    use morpheus_core::NotifyMode;
    let server = !subject.starts_with('#') && !subject.starts_with('@');
    match action {
        A::Notify(_, NotifyMode::Mute) if item.label == "Mute server" => {
            format!("Mute the whole server {subject} (no unread dots or notifications)")
        }
        A::Notify(_, NotifyMode::AllMessages) if item.label == "Unmute server" => format!("Unmute the whole server {subject}"),
        A::Notify(_, NotifyMode::Mute) if server => format!("Mute every channel in {subject} until I turn it back on"),
        A::Notify(_, NotifyMode::Mute) => format!("Mute {subject} until I turn it back on"),
        A::Notify(_, NotifyMode::AllMessages) if server => format!("Notify me of every message in the server {subject}"),
        A::Notify(_, NotifyMode::AllMessages) => format!("Notify me of every message in {subject}"),
        A::Notify(_, NotifyMode::MentionsOnly) if server => format!("Notify me only of mentions in the server {subject}"),
        A::Notify(_, NotifyMode::MentionsOnly) => format!("Notify me only of mentions in {subject}"),
        // "For 15 minutes" / "Until I turn it back on": the length reads on after the target.
        A::Mute(..) => {
            let mut length = item.label.chars();
            let length = length.next().map(|c| c.to_lowercase().chain(length).collect::<String>()).unwrap_or_default();
            format!("Mute {subject} {length}")
        }
        _ => match item.label.as_str() {
            "Leave room" => format!("Leave {subject}"),
            "Leave server" => format!("Leave {subject}"),
            other if other.contains(subject) => format!("{prefix}{other}"),
            other => format!("{prefix}{other} ({subject})"),
        },
    }
}

fn contextual_where(
    items: &[crate::menu::MenuItem],
    subject: &str,
    keep: impl Fn(&crate::menu::MenuAction) -> bool,
) -> Vec<ContextEntry> {
    let mut found = Vec::new();
    let mut add = |item: &crate::menu::MenuItem, prefix: &str| {
        let Some(action) = item.action.clone() else {
            return;
        };
        if !keep(&action) {
            return;
        }
        if found.iter().any(|e: &ContextEntry| e.action == action) {
            return; // the same action under two names (the server item and its submenu)
        }
        let label = action_label(item, &action, prefix, subject);
        found.push(ContextEntry { label, icon: item.glyph().unwrap_or("chevron-right"), action });
    };
    for item in items {
        if item.has_submenu() {
            let prefix = if item.label == "Notifications" {
                "Notifications: "
            } else if item.label.starts_with("Mute") {
                "Mute: "
            } else {
                continue;
            };
            for choice in &item.children {
                add(choice, prefix);
            }
        } else {
            add(item, "");
        }
    }
    found
}

#[cfg(test)]
mod context_tests {
    use super::*;
    use crate::menu::MenuAction;

    #[test]
    fn a_dms_menu_gives_pin_close_mute_and_read_named_for_the_person() {
        let mut room = crate::test_room::room("!dm:x", "bob");
        room.is_dm = true;
        let state = crate::room_menu::DmState {
            user: morpheus_core::OwnedUserId::try_from("@bob:x").expect("id"),
            name: "bob".into(),
            pinned: false,
            ignored: false,
            blocked: false,
            muted: false,
            friend: false,
            invite_to: Vec::new(),
        };
        let found = contextual_dm(&crate::room_menu::dm_menu(&room, &state), "@bob");
        let labels: Vec<&str> = found.iter().map(|e| e.label.as_str()).collect();
        assert!(labels.contains(&"Pin (@bob)"), "{labels:?}");
        assert!(labels.contains(&"Close DM (@bob)"), "{labels:?}");
        assert!(labels.contains(&"Mute @bob for 15 minutes"), "{labels:?}");
        assert!(labels.iter().any(|l| l.starts_with("Mark as")), "{labels:?}");
        // The person's own actions (block, friend) are not the DM's.
        assert!(!labels.iter().any(|l| l.starts_with("Block") || l.contains("friend")), "{labels:?}");
    }

    #[test]
    fn a_rooms_menu_gives_its_actions_named_for_the_room() {
        let room = crate::test_room::room("!general:x", "general");
        let menu = crate::room_menu::room_menu(&room, None);
        let found = contextual(&menu, "#general");
        let labels: Vec<&str> = found.iter().map(|e| e.label.as_str()).collect();
        assert!(labels.contains(&"Leave #general"), "{labels:?}");
        assert!(labels.iter().any(|l| l.starts_with("Mark as")), "{labels:?}");
        // Every action of the menu's top level is there, from the same items.
        let top = menu.iter().filter(|i| i.action.is_some() && !i.has_submenu()).count();
        assert!(found.len() >= top);
        assert!(found.iter().any(|e| matches!(e.action, MenuAction::Leave(..))));
    }
}

#[cfg(test)]
mod label_tests {
    use super::*;

    /// Everything the palette offers for a room, a DM and a server together, as shown at once.
    fn shown() -> Vec<ContextEntry> {
        let room = crate::test_room::room("!general:x", "general");
        let mut dm = crate::test_room::room("!dm:x", "bob");
        dm.is_dm = true;
        let state = crate::room_menu::DmState {
            user: morpheus_core::OwnedUserId::try_from("@bob:x").expect("id"),
            name: "bob".into(),
            pinned: false,
            ignored: false,
            blocked: false,
            muted: false,
            friend: false,
            invite_to: Vec::new(),
        };
        let space = crate::test_room::room("!projects:x", "Projects");
        let children = [room.clone(), crate::test_room::room("!news:x", "news")];
        let mut found = contextual(&crate::room_menu::room_menu(&room, None), "#general");
        found.extend(contextual_dm(&crate::room_menu::dm_menu(&dm, &state), "@bob"));
        found.extend(contextual(&crate::room_menu::space_menu(&space, &children, false, &[]), "Projects"));
        found
    }

    /// A label with its punctuation, case and the words that only group it ("Notifications", "Mute:") dropped.
    fn essence(label: &str) -> String {
        label
            .to_lowercase()
            .replace("notifications:", "")
            .replace("mute:", "")
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect()
    }

    #[test]
    fn no_two_actions_shown_at_once_read_alike_or_do_the_same() {
        let found = shown();
        for (i, a) in found.iter().enumerate() {
            for b in &found[i + 1..] {
                assert_ne!(a.action, b.action, "two entries do the same: {:?} and {:?}", a.label, b.label);
                assert_ne!(essence(&a.label), essence(&b.label), "{:?} and {:?} read alike", a.label, b.label);
            }
        }
    }

    #[test]
    fn muting_names_its_target_and_its_length() {
        let labels: Vec<String> = shown().into_iter().map(|e| e.label).collect();
        let has = |text: &str| labels.iter().any(|l| l == text);
        assert!(has("Mute #general until I turn it back on"), "{labels:?}");
        assert!(has("Mute @bob for 15 minutes"), "{labels:?}");
        assert!(has("Mute @bob until I turn it back on"), "{labels:?}");
        assert!(has("Mute the whole server Projects (no unread dots or notifications)"), "{labels:?}");
        assert!(!labels.iter().any(|l| l.starts_with("Mute: ") || l.starts_with("Notifications: ")), "{labels:?}");
    }
}

/// "Join voice: <channel>" for each voice channel of `rooms` (the ones of the
/// open server or list) the person is not in the call of: the open channel
/// first, then the rest in list order (#314).
pub fn join_voice(
    rooms: &[morpheus_core::RoomSummary],
    open: Option<&morpheus_core::OwnedRoomId>,
    in_call: Option<&morpheus_core::OwnedRoomId>,
) -> Vec<ContextEntry> {
    let mut voice: Vec<&morpheus_core::RoomSummary> = rooms
        .iter()
        .filter(|r| r.is_voice && !r.is_space && !r.invited && in_call != Some(&r.id))
        .collect();
    voice.sort_by_key(|r| open != Some(&r.id));
    voice
        .into_iter()
        .map(|r| ContextEntry {
            label: format!("Join voice: {}", r.name),
            icon: "phone",
            action: crate::menu::MenuAction::JoinVoice(r.id.clone()),
        })
        .collect()
}

#[cfg(test)]
mod join_voice_tests {
    use super::*;
    use crate::menu::MenuAction;

    fn channels() -> Vec<morpheus_core::RoomSummary> {
        let mut lounge = crate::test_room::room("!lounge:x", "Lounge");
        lounge.is_voice = true;
        let mut stage = crate::test_room::room("!stage:x", "Stage");
        stage.is_voice = true;
        vec![crate::test_room::room("!general:x", "general"), lounge, stage]
    }

    #[test]
    fn every_voice_channel_has_a_join_entry_named_for_it() {
        let found = join_voice(&channels(), None, None);
        let labels: Vec<&str> = found.iter().map(|e| e.label.as_str()).collect();
        assert_eq!(labels, ["Join voice: Lounge", "Join voice: Stage"]);
        assert_eq!(found[0].action, MenuAction::JoinVoice("!lounge:x".try_into().expect("id")));
    }

    #[test]
    fn the_open_channel_comes_first_and_the_one_in_the_call_is_left_out() {
        let open: morpheus_core::OwnedRoomId = "!stage:x".try_into().expect("id");
        let labels: Vec<String> = join_voice(&channels(), Some(&open), None).into_iter().map(|e| e.label).collect();
        assert_eq!(labels, ["Join voice: Stage", "Join voice: Lounge"]);
        let labels: Vec<String> = join_voice(&channels(), None, Some(&open)).into_iter().map(|e| e.label).collect();
        assert_eq!(labels, ["Join voice: Lounge"]);
    }
}

#[cfg(test)]
mod synonyms {
    use super::*;

    fn first(needle: &str) -> Option<PaletteAction> {
        search(actions(PaletteState { in_call: true, background: true, ..Default::default() }), needle)
            .first()
            .map(|e| e.action)
    }

    #[test]
    fn a_synonym_finds_the_action() {
        for (word, action) in [
            ("reboot", PaletteAction::Restart),
            ("relaunch", PaletteAction::Restart),
            ("exit", PaletteAction::Quit),
            ("preferences", PaletteAction::Settings),
            ("options", PaletteAction::Settings),
            ("unmute", PaletteAction::ToggleMute),
            ("hangup", PaletteAction::LeaveCall),
            ("shutdown", PaletteAction::Quit),
            ("upgrade", PaletteAction::CheckForUpdates),
            ("changelog", PaletteAction::WhatsNew),
            ("tray", PaletteAction::CloseToBackground),
            ("invite", PaletteAction::Join),
            ("night", PaletteAction::ToggleTheme),
        ] {
            assert_eq!(first(word), Some(action), "{word:?}");
        }
    }

    #[test]
    fn a_match_on_the_label_ranks_above_one_on_a_keyword() {
        // "Settings" is a keyword of nothing that outranks the label of Settings itself.
        assert_eq!(first("restart"), Some(PaletteAction::Restart));
        assert_eq!(first("quit"), Some(PaletteAction::Quit));
    }
}
