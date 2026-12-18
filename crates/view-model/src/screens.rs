//! Screens defined once, for every app (#963): which **surface** a screen is, its sections and items **in order** (the phone's order is bottom-first, the
//! first item the lowest, nearest the thumb), each item's stable id (the apps' `testTag` / `accessibilityIdentifier`), label, semantic icon, kind, value
//! and **action**, the haptic its interaction plays, and the tuned layout tokens the apps must share. The apps only decide how it looks (Material on
//! Android, SwiftUI components and Liquid Glass on iOS); they cannot drift apart in structure because the structure is here.
//!
//! Step 1 is Settings: the home (profile, accounts, the pages, Sign out) and the page list.

use super::settings::SettingsPage;

/// What kind of surface a screen is: a full page that slides in (and swipes away), a bottom sheet, the command palette, or a panel inline in a screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Surface {
    Page,
    Sheet,
    Palette,
    Panel,
}

/// The side a page slides in from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Trailing,
    Leading,
}

/// A semantic icon: Material symbols on Android, SF Symbols on iOS.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    User,
    Shield,
    Bell,
    Palette,
    Mic,
    EyeOff,
    Link,
    Help,
    Logout,
    SwitchAccount,
    Refresh,
    Rocket,
    Settings,
    Phone,
    Search,
    Pin,
    Info,
    Lock,
    LockOpen,
}

/// The haptic an interaction plays (Android's `Haptics`, #485).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Haptic {
    None,
    Tap,
    Commit,
    Tick,
    Grab,
    LongPress,
}

/// What an item is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    Navigation,
    Toggle,
    Choice,
    Action,
    Destructive,
    Info,
}

/// What choosing an item does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    None,
    /// Open this screen as a page.
    Page(String),
    /// Open this screen as a bottom sheet.
    Sheet(String),
    /// Run this command (the app does it).
    Command(String),
    /// Ask first (a second tap, or the core's question), then run this command.
    ConfirmCommand(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// Stable: the apps use it as the test tag / accessibility identifier.
    pub id: String,
    /// English, the i18n key.
    pub label: String,
    pub icon: Option<Icon>,
    pub kind: ItemKind,
    pub action: Action,
    pub haptic: Haptic,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub id: String,
    pub title: Option<String>,
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screen {
    pub id: String,
    pub surface: Surface,
    pub edge: Edge,
    /// The sections and their items are listed from the bottom up: the first is the lowest, and the screen rests at its end.
    pub bottom_first: bool,
    /// Half a page of room above the first item, so a pull brings the top item to the middle (#868).
    pub pull_room: bool,
    pub sections: Vec<Section>,
}

fn item(id: &str, label: &str, icon: Option<Icon>, kind: ItemKind, action: Action) -> Item {
    Item { id: id.to_owned(), label: label.to_owned(), icon, kind, action, haptic: Haptic::Tap }
}

fn page_icon(page: SettingsPage) -> Icon {
    match page {
        SettingsPage::Account => Icon::User,
        SettingsPage::Security => Icon::Shield,
        SettingsPage::Notifications => Icon::Bell,
        SettingsPage::Appearance => Icon::Palette,
        SettingsPage::VoiceVideo => Icon::Mic,
        SettingsPage::StreamerMode => Icon::EyeOff,
        SettingsPage::Bridges => Icon::Link,
        SettingsPage::Startup => Icon::Rocket,
        SettingsPage::Help => Icon::Help,
    }
}

/// The id a Settings page's row has on the phone (`settings-group-appearance`).
pub fn settings_group_id(page: SettingsPage) -> String {
    format!("settings-group-{}", format!("{page:?}").to_lowercase())
}

/// The id of the screen a Settings page is (`settings:Appearance`).
pub fn settings_page_screen(page: SettingsPage) -> String {
    format!("settings:{page:?}")
}

/// Settings home on the phone (#902, #911): a page, bottom-first. From the bottom up: the profile (a tap edits it) with Switch account under it, an
/// update notice when there is one, the pages from Appearance (the most used) up to Help & Feedback, and at the top, far from the hand, Sign out in a
/// group of its own.
pub fn settings_home(update_available: bool) -> Screen {
    let mut sections = vec![Section {
        id: "home-profile".into(),
        title: None,
        items: vec![
            item("profile-row", "My Account", Some(Icon::User), ItemKind::Navigation, Action::Page(settings_page_screen(SettingsPage::Account))),
            item("account-switch", "Switch account", Some(Icon::SwitchAccount), ItemKind::Action, Action::Sheet("account-switcher".into())),
        ],
    }];
    if update_available {
        sections.push(Section {
            id: "home-update".into(),
            title: None,
            items: vec![item("update-notice", "Update available", Some(Icon::Refresh), ItemKind::Action, Action::Command("open-update".into()))],
        });
    }
    sections.push(Section {
        id: "home".into(),
        title: None,
        items: SettingsPage::on_the_phone()
            .into_iter()
            .filter(|page| *page != SettingsPage::Account)
            .map(|page| {
                item(&settings_group_id(page), page.label(), Some(page_icon(page)), ItemKind::Navigation, Action::Page(settings_page_screen(page)))
            })
            .collect(),
    });
    sections.push(Section {
        id: "home-signout".into(),
        title: None,
        items: vec![item("sign-out", "Sign out", Some(Icon::Logout), ItemKind::Destructive, Action::ConfirmCommand("sign-out".into()))],
    });
    Screen { id: "settings".into(), surface: Surface::Page, edge: Edge::Trailing, bottom_first: true, pull_room: true, sections }
}

/// The chips under the composer (RoomScreen.kt `ChatActions`, #502, #870, #888): Call, Search, Pins and Info, left to right. The Info chip's icon is the
/// room's lock, closed when it is end-to-end encrypted and open when it is not (#966); the core decides it, both apps draw it. A panel, not
/// bottom-first: the row reads left to right.
pub fn chat_chips(encrypted: bool) -> Screen {
    let chip = |id: &str, label: &str, icon: Icon, screen: &str| item(id, label, Some(icon), ItemKind::Action, Action::Command(screen.to_owned()));
    Screen {
        id: "chat-actions".into(),
        surface: Surface::Panel,
        edge: Edge::Trailing,
        bottom_first: false,
        pull_room: false,
        sections: vec![Section {
            id: "chat-actions".into(),
            title: None,
            items: vec![
                chip("call-button", "Call", Icon::Phone, "call"),
                chip("search-button", "Search", Icon::Search, "search"),
                chip("pinned-button", "Pins", Icon::Pin, "pins"),
                chip("room-info-button", "Info", if encrypted { Icon::Lock } else { Icon::LockOpen }, "info"),
            ],
        }],
    }
}

/// The tuned layout tokens the apps share (dp on Android, pt on iOS), in one table so a value tuned once is the same everywhere.
pub struct Tokens;

impl Tokens {
    /// The reaction pill (#920): 28 tall, 8 apart, 12 by 4 inside, a 20 emoji, 2 under the message.
    pub const REACTION_HEIGHT: f32 = 28.0;
    pub const REACTION_GAP: f32 = 8.0;
    pub const REACTION_PAD_X: f32 = 12.0;
    pub const REACTION_PAD_Y: f32 = 4.0;
    pub const REACTION_EMOJI: f32 = 20.0;
    pub const REACTION_UNDER_TEXT: f32 = 2.0;
    /// A list row (#551, #570, #620).
    pub const ROW_HEIGHT: f32 = 56.0;
    /// The rail (#862, #884): 48 icons, a 4 wide mark that is 40 tall selected, 8 tall for news, the corner radius of the join.
    pub const RAIL_ICON: f32 = 48.0;
    pub const RAIL_MARK_WIDTH: f32 = 4.0;
    pub const RAIL_MARK_SELECTED: f32 = 40.0;
    pub const RAIL_MARK_NEWS: f32 = 8.0;
    pub const RAIL_CORNER: f32 = 16.0;
    /// The search bar pill at a list's foot.
    pub const SEARCH_BAR_HEIGHT: f32 = 56.0;
    /// The message row's columns, which the composer's pill is aligned to (#761): the gutter, the avatar and the gap after it, the touch target, the pill's radius.
    pub const SPACE_LG: f32 = 16.0;
    pub const SPACE_MD: f32 = 12.0;
    pub const AVATAR: f32 = 40.0;
    pub const TARGET: f32 = 48.0;
    pub const PILL_RADIUS: f32 = 28.0;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(screen: &Screen) -> Vec<&str> {
        screen.sections.iter().flat_map(|s| s.items.iter().map(|i| i.id.as_str())).collect()
    }

    #[test]
    fn settings_home_is_a_bottom_first_page_with_the_profile_lowest_and_sign_out_highest() {
        let home = settings_home(false);
        assert_eq!(home.surface, Surface::Page);
        assert!(home.bottom_first && home.pull_room);
        let order = ids(&home);
        assert_eq!(order.first(), Some(&"profile-row"), "the profile is the lowest row");
        assert_eq!(order[1], "account-switch", "Switch account is under the profile's group");
        assert_eq!(order.last(), Some(&"sign-out"), "Sign out is the highest row");
    }

    #[test]
    fn the_pages_follow_the_phone_order_with_appearance_lowest() {
        let home = settings_home(false);
        let order = ids(&home);
        let pages: Vec<&&str> = order.iter().filter(|id| id.starts_with("settings-group-")).collect();
        assert_eq!(pages.first(), Some(&&"settings-group-appearance"));
        assert_eq!(pages.last(), Some(&&"settings-group-help"));
        assert!(!order.contains(&"settings-group-account"), "My Account is the profile row, not a page row");
    }

    #[test]
    fn an_update_notice_sits_between_the_profile_and_the_pages() {
        let home = settings_home(true);
        let order = ids(&home);
        let notice = order.iter().position(|id| *id == "update-notice").expect("the notice");
        assert!(notice > order.iter().position(|id| *id == "account-switch").unwrap());
        assert!(notice < order.iter().position(|id| *id == "settings-group-appearance").unwrap());
        assert!(!ids(&settings_home(false)).contains(&"update-notice"));
    }

    #[test]
    fn sign_out_asks_first_and_every_row_taps() {
        let home = settings_home(false);
        let sign_out = home.sections.iter().flat_map(|s| &s.items).find(|i| i.id == "sign-out").unwrap();
        assert_eq!(sign_out.kind, ItemKind::Destructive);
        assert_eq!(sign_out.action, Action::ConfirmCommand("sign-out".into()));
        assert!(home.sections.iter().flat_map(|s| &s.items).all(|i| i.haptic == Haptic::Tap));
    }

    #[test]
    fn the_chat_chips_are_call_search_pins_info_with_the_rooms_lock_on_info() {
        let chips = chat_chips(true);
        let ids: Vec<&str> = chips.sections[0].items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, ["call-button", "search-button", "pinned-button", "room-info-button"]);
        assert_eq!(chips.sections[0].items[3].icon, Some(Icon::Lock));
        assert_eq!(chat_chips(false).sections[0].items[3].icon, Some(Icon::LockOpen));
        assert_eq!(chips.surface, Surface::Panel);
    }

    #[test]
    fn item_ids_are_unique() {
        let home = settings_home(true);
        let order = ids(&home);
        let mut seen = std::collections::HashSet::new();
        assert!(order.iter().all(|id| seen.insert(*id)), "no two items share an id");
    }
}
