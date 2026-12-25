//! Screens defined once, for every app (#963): which **surface** a screen is, its sections and items **in order** (the phone's order is bottom-first, the
//! first item the lowest, nearest the thumb), each item's stable id (the apps' `testTag` / `accessibilityIdentifier`), label, semantic icon, kind, value
//! and **action**, the haptic its interaction plays, and the tuned layout tokens the apps must share. The apps only decide how it looks (Material on
//! Android, SwiftUI components and Liquid Glass on iOS); they cannot drift apart in structure because the structure is here. Nothing here says how a
//! screen looks (no colours, fonts, shapes or component choices): only the logical UI, and the tuned measurements in [`Tokens`].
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
    Zoom,
    Add,
    Remove,
    Copy,
    Forum,
    Star,
    Heart,
    Bug,
    Forward,
    Login,
    ManageAccounts,
    Image,
    Delete,
    Edit,
    Mood,
    Video,
    VideoOff,
    MicOff,
    Key,
    Verified,
    Person,
    Devices,
    Folder,
    NoEncryption,
    PinOff,
    Send,
    More,
    Headphones,
    ScreenShare,
    VolumeUp,
    CallEnd,
    PersonAdd,
    Chat,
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
    /// A place the app fills with live content it alone has (the language list, the theme tiles, the devices); its id says which.
    Slot,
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
    /// English, the i18n key of the line under the label.
    pub supporting: Option<String>,
    /// English, the i18n key of the label a destructive row takes after its first tap, while it waits for the second (Leave room: "Tap again to leave").
    pub confirm: Option<String>,
}

impl Item {
    fn confirm(mut self, text: &str) -> Item {
        self.confirm = Some(text.to_owned());
        self
    }

    fn supporting(mut self, text: &str) -> Item {
        self.supporting = Some(text.to_owned());
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub id: String,
    pub title: Option<String>,
    /// English, the i18n key of the explanation under the section.
    pub note: Option<String>,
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
    Item { id: id.to_owned(), label: label.to_owned(), icon, kind, action, haptic: Haptic::Tap, supporting: None, confirm: None }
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

/// Settings home on the phone (#902, #911): a page, bottom-first. From the bottom up: Switch account, the profile row above it (a tap edits it), an
/// update notice when there is one, the pages from Appearance (the most used) up to Help & Feedback, and at the top, far from the hand, Sign out in a
/// group of its own.
pub fn settings_home(update_available: bool) -> Screen {
    let mut sections = vec![Section {
        id: "home-profile".into(),
        title: None,
        note: None,
        items: vec![
            item("account-switch", "Switch account", Some(Icon::SwitchAccount), ItemKind::Action, Action::Sheet("account-switcher".into())),
            item("profile-row", "My Account", Some(Icon::User), ItemKind::Navigation, Action::Page(settings_page_screen(SettingsPage::Account))),
        ],
    }];
    if update_available {
        sections.push(Section {
            id: "home-update".into(),
            title: None,
            note: None,
            items: vec![item("update-notice", "Update available", Some(Icon::Refresh), ItemKind::Action, Action::Command("open-update".into()))],
        });
    }
    sections.push(Section {
        id: "home".into(),
        title: None,
        note: None,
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
        note: None,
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
            note: None,
            items: vec![
                chip("call-button", "Call", Icon::Phone, "call"),
                chip("search-button", "Search", Icon::Search, "search"),
                chip("pinned-button", "Pins", Icon::Pin, "pins"),
                chip("room-info-button", "Info", if encrypted { Icon::Lock } else { Icon::LockOpen }, "info"),
            ],
        }],
    }
}

/// The bar at the foot of the Rooms lists (ListBar.kt `ListSearchBar`, #500): the search pill that opens the quick switcher over every room, DM, server and command, the bell (the inbox) and, at its
/// end, your picture on the DMs or the server's own picture on Servers (`servers` flag). A panel: the bar reads left to right. The ids are the e2e tags both apps carry.
pub fn lists_bar(servers: bool) -> Screen {
    let mut items = vec![
        item("list-search", "Search", Some(Icon::Search), ItemKind::Action, Action::Command("palette".into())),
        item("bell", "Inbox", Some(Icon::Bell), ItemKind::Action, Action::Command("inbox".into())),
    ];
    if servers {
        items.push(item("server-button", "", None, ItemKind::Action, Action::Command("server-menu".into())));
    } else {
        items.push(item("me-button", "", None, ItemKind::Action, Action::Command("settings".into())));
    }
    Screen { id: "lists-bar".into(), surface: Surface::Panel, edge: Edge::Trailing, bottom_first: false, pull_room: false, sections: vec![part("list-bar", None, None, items)] }
}

/// The buttons of the composer pill (RoomScreen.kt `Composer`, #502): Attach at its start, Emoji and Send at its end. The ids are the e2e tags both apps carry. (The mic
/// that takes Send's place with an empty draft belongs to voice messages, #957, which are not built yet.)
pub fn composer_bar() -> Screen {
    let button = |id: &str, label: &str, icon: Icon| item(id, label, Some(icon), ItemKind::Action, Action::Command(id.to_owned()));
    Screen {
        id: "composer-bar".into(),
        surface: Surface::Panel,
        edge: Edge::Trailing,
        bottom_first: false,
        pull_room: false,
        sections: vec![part("composer-bar", None, None, vec![button("attach", "Attach a file", Icon::Add), button("emoji-button", "Emoji", Icon::Mood), button("send", "Send", Icon::Send)])],
    }
}

/// The people sheet both "Seen by" (#601, `seen`) and a message's reactions (#602, who reacted) open (PeopleSheet.kt): a sheet read top down, its title, a tab per
/// group (a slot: an emoji and its count, only with more than one group), then the people (a slot: one row each with the picture and name, a tap opens
/// their profile). Its ids are `<id>-title`, `<id>-tab-<group>`, `<id>-list`, and the rows `reaction-by-<user>` / `read-by-<user>`.
pub fn people_sheet(seen: bool) -> Screen {
    let (id, title, rows) = if seen { ("read-by-sheet", "Seen by", "read-by") } else { ("reactions-sheet", "Reactions", "reaction-by") };
    Screen {
        id: id.into(),
        surface: Surface::Sheet,
        edge: Edge::Trailing,
        bottom_first: false,
        pull_room: false,
        sections: vec![
            part("people-title", None, None, vec![row(&format!("{id}-title"), title, Icon::Person, ItemKind::Info, Action::None)]),
            part("people-tabs", None, None, vec![slot(&format!("{id}-tab"))]),
            part("people-list", None, None, vec![slot(&format!("{id}-list")), Item { action: Action::Command("open-profile".into()), ..slot(rows) }]),
        ],
    }
}

/// A person's profile card (ProfileSheet in RoomInfo.kt, #431, #808): a sheet read top down. The header (the picture, the name and the ID, each a tap that
/// copies it), then for yourself the way to change your name and picture and to the account's settings, for anyone else More (their menu); the role and
/// status when there are some, the mutual rooms, then Message, the friend and ignore buttons, Mod view (opened from a room) and your private note.
/// `flags` are what only the app knows: `me`, `room` (opened from a room), `friend` (they are one), `ignored`, `note` (the note has loaded).
pub fn profile_card(flags: &[&str]) -> Screen {
    let has = |flag: &str| flags.contains(&flag);
    let me = has("me");
    let mut sections = vec![part("card-header", None, None, vec![slot("card-avatar"), item("card-name", "", None, ItemKind::Action, Action::Command("copy-name".into())), item("card-id", "", None, ItemKind::Action, Action::Command("copy-id".into()))])];
    if me {
        sections.push(part(
            "card-own",
            None,
            None,
            vec![
                labelled_slot("card-own-name", "Display name"),
                item("card-own-name-save", "Save", None, ItemKind::Action, Action::Command("save-name".into())),
                item("card-own-picture", "Change picture", None, ItemKind::Action, Action::Command("change-picture".into())),
                item("card-manage-account", "Manage account", None, ItemKind::Navigation, Action::Page("settings:Account".into())),
            ],
        ));
    } else {
        sections.push(part("card-more", None, None, vec![row("card-more", "More", Icon::More, ItemKind::Action, Action::Command("more".into()))]));
    }
    sections.push(part("card-about", None, None, vec![slot("card-role"), slot("card-status"), slot("card-mutual"), slot("card-mutual-rooms")]));
    if !me {
        let ignored = has("ignored");
        sections.push(part(
            "card-actions",
            None,
            None,
            vec![
                item("card-message", "Message", None, ItemKind::Action, Action::Command("message".into())),
                item("card-friend", if has("friend") { "Remove friend" } else { "Add friend" }, None, ItemKind::Action, Action::Command("friend".into())),
                item("card-ignore", if ignored { "Unignore" } else { "Ignore" }, None, ItemKind::Action, Action::Command("ignore".into())),
            ],
        ));
        if has("room") {
            sections.push(part("card-mod", None, None, vec![item("card-mod-view", "Mod view", None, ItemKind::Navigation, Action::Page("mod-view".into()))]));
        }
        if has("note") {
            sections.push(part("card-note", None, None, vec![Item { supporting: Some("Only you can see this".into()), ..labelled_slot("card-note", "Note") }]));
        }
    }
    Screen { id: "profile-card".into(), surface: Surface::Sheet, edge: Edge::Trailing, bottom_first: false, pull_room: false, sections }
}

/// The call screen's controls (CallScreen.kt `CallControls`, #899, #932, #945): the peek bar that is always on screen, left to right, Mute, Deafen, Camera and Share
/// screen when the call can send them, Speaker and, as a pill of its own at the end, Hang up; and what a swipe up on the sheet's handle reveals, top down: the
/// call's duration, Call settings, Invite to call, Open chat, Flip camera while the camera is on, and the connection's quality. `flags` are the facts only the app knows:
/// `can-video`, `can-share`, `camera-on`, `can-flip-camera`. A control that cannot work yet is greyed out by the app, never missing.
pub fn call_screen(flags: &[&str]) -> Screen {
    let has = |flag: &str| flags.contains(&flag);
    let toggle_button = |id: &str, label: &str, icon: Icon| Item { haptic: Haptic::Tick, ..row(id, label, icon, ItemKind::Toggle, Action::Command(id.to_owned())) };
    let mut bar = vec![toggle_button("call-mute", "Mute", Icon::Mic), toggle_button("call-deafen", "Deafen", Icon::Headphones)];
    if has("can-video") {
        bar.push(toggle_button("call-camera", "Camera", Icon::Video));
    }
    if has("can-share") {
        bar.push(toggle_button("call-share", "Share screen", Icon::ScreenShare));
    }
    bar.push(toggle_button("call-speaker", "Speaker", Icon::VolumeUp));
    bar.push(Item { haptic: Haptic::Commit, ..row("call-hangup", "Hang up", Icon::CallEnd, ItemKind::Destructive, Action::Command("call-hangup".into())) });
    let mut more = vec![
        item("call-vc-timer", "", None, ItemKind::Slot, Action::None),
        command("call-settings", "Call settings", Icon::Settings),
        command("call-invite-button", "Invite to call", Icon::PersonAdd),
        command("call-chat", "Open chat", Icon::Chat),
    ];
    if has("camera-on") && has("can-flip-camera") {
        more.push(command("call-camera-flip", "Flip camera", Icon::Refresh));
    }
    more.push(row("call-signal", "Connection", Icon::Info, ItemKind::Info, Action::None));
    Screen {
        id: "call".into(),
        surface: Surface::Sheet,
        edge: Edge::Trailing,
        bottom_first: false,
        pull_room: false,
        sections: vec![part("call-controls", None, None, bar), part("call-more", None, None, more)],
    }
}

/// The account switcher sheet (AccountSwitcher.kt, #628, #911): a sheet read top down, "Accounts" over the list of the accounts on this phone (a slot: each
/// one a row with its picture, name over ID, the current one selected; its rows are `account-row-<id>`), then Add an account and, in red, Sign out (which asks).
pub fn account_switcher() -> Screen {
    Screen {
        id: "account-switcher".into(),
        surface: Surface::Sheet,
        edge: Edge::Trailing,
        bottom_first: false,
        pull_room: false,
        sections: vec![
            part("accounts", Some("Accounts"), None, vec![slot("account-list")]),
            part(
                "account-actions",
                None,
                None,
                vec![
                    row("account-add", "Add an account", Icon::Add, ItemKind::Action, Action::Command("add-account".into())),
                    row("account-sign-out", "Sign out", Icon::Logout, ItemKind::Destructive, Action::ConfirmCommand("sign-out".into())),
                ],
            ),
        ],
    }
}

fn part(id: &str, title: Option<&str>, note: Option<&str>, items: Vec<Item>) -> Section {
    Section { id: id.to_owned(), title: title.map(str::to_owned), note: note.map(str::to_owned), items }
}

fn row(id: &str, label: &str, icon: Icon, kind: ItemKind, action: Action) -> Item {
    item(id, label, Some(icon), kind, action)
}

fn toggle(id: &str, label: &str) -> Item {
    Item { haptic: Haptic::Tick, ..item(id, label, None, ItemKind::Toggle, Action::Command(id.to_owned())) }
}

fn command(id: &str, label: &str, icon: Icon) -> Item {
    row(id, label, icon, ItemKind::Action, Action::Command(id.to_owned()))
}

fn labelled_slot(id: &str, label: &str) -> Item {
    item(id, label, None, ItemKind::Slot, Action::None)
}

fn slot(id: &str) -> Item {
    item(id, "", None, ItemKind::Slot, Action::None)
}

fn page_screen(page: SettingsPage, sections: Vec<Section>) -> Screen {
    Screen { id: settings_page_screen(page), surface: Surface::Page, edge: Edge::Trailing, bottom_first: true, pull_room: true, sections }
}

/// A Settings page of the phone (#963): a bottom-first page whose sections and rows are listed from the lowest up, as Android draws them (the
/// thumb's order, #902). `flags` are the facts only the app knows and the structure depends on: `has-picture`, `manage-url`, `update`, `in-call`,
/// `camera-on`, `can-flip-camera`, `can-lock`. A [`ItemKind::Slot`] is where the app puts content it alone has (the languages, the theme tiles,
/// the devices, the people with a kept volume); its id says which. The page keys are `SettingsPage`'s names: `settings:Appearance`.
pub fn settings_page(page: SettingsPage, flags: &[&str]) -> Option<Screen> {
    let has = |flag: &str| flags.contains(&flag);
    Some(match page {
        // Theme is lowest, then the layout, the zoom, the chat bubbles, the time format and the language at the top.
        SettingsPage::Appearance => page_screen(
            page,
            vec![
                part(
                    "theme",
                    Some("Theme"),
                    None,
                    vec![command("theme-share", "Share theme", Icon::Forward), slot("setting-theme")],
                ),
                part("layout", Some("Layout"), None, vec![toggle("left-rail", "Left rail and top-down lists")]),
                part(
                    "zoom",
                    Some("Zoom"),
                    None,
                    vec![command("zoom-reset", "Reset", Icon::Refresh), item("zoom-value", "", Some(Icon::Zoom), ItemKind::Slot, Action::None)],
                ),
                part(
                    "bubbles",
                    Some("Chat bubbles"),
                    None,
                    vec![toggle("chat-bubbles", "Chat bubbles")
                        .supporting("Messages sit in bubbles, yours on the right and everyone else's on the left.")],
                ),
                part("time", Some("Time format"), None, vec![toggle("clock-24-hour", "24-hour time")]),
                part("language", Some("Language"), None, vec![slot("language")]),
            ],
        ),
        SettingsPage::Notifications => page_screen(
            page,
            vec![
                part(
                    "notifications",
                    Some("Notifications"),
                    None,
                    {
                        // iPhone only (flags the app raises; Android pushes through UnifiedPush and has neither): the system's question not yet answered, and the honest limit.
                        let mut rows = Vec::new();
                        if has("notify-limited") {
                            rows.push(command("notify-donate", "Donate $100 to the developer so iOS gets real push notifications", Icon::Heart).supporting("About what the Apple Developer account costs. Opens the sponsor page."));
                            rows.push(row("notify-limited", "Background delivery is limited", Icon::Info, ItemKind::Info, Action::None).supporting("Without push, messages notify while Morpheus is open or just after you leave it. iOS decides when Morpheus may check for more in the background, so some arrive late or only when you open the app."));
                        }
                        if has("notify-ask") {
                            rows.push(command("notify-allow", "Allow notifications", Icon::Bell));
                        }
                        rows.extend([
                        row("notify-system", "System notification settings", Icon::Settings, ItemKind::Navigation, Action::Command("notify-system".into())),
                        toggle("notify-sounds", "Message sounds"),
                        toggle("notify-device", "Notifications on this device"),
                        ]);
                        rows
                    },
                ),
                part("notify-content", Some("What a notification shows"), None, vec![slot("notify-content")]),
                part(
                    "previews",
                    Some("Link previews"),
                    None,
                    vec![
                        toggle("previews-encrypted", "Also in encrypted rooms (the homeserver is told the link)"),
                        toggle("previews-enabled", "Show a card under messages with a link"),
                    ],
                ),
                part("notify-dms", Some("Direct messages"), None, vec![slot("notify-dms")]),
                part("notify-rooms", Some("Group rooms"), None, vec![slot("notify-rooms")]),
            ],
        ),
        SettingsPage::VoiceVideo => {
            let mut camera = Vec::new();
            if has("in-call") {
                camera.push(row("camera-preview-busy", "The camera is the call's while you are in one.", Icon::VideoOff, ItemKind::Info, Action::None));
            } else {
                if has("camera-on") && has("can-flip-camera") {
                    camera.push(command("camera-preview-flip", "Flip camera", Icon::Refresh));
                }
                camera.push(command("camera-preview", if has("camera-on") { "Stop checking" } else { "Check camera" }, Icon::Video));
            }
            let mut microphone = vec![];
            if has("in-call") {
                microphone.push(row("mic-test-busy", "The microphone is the call's while you are in one.", Icon::MicOff, ItemKind::Info, Action::None));
            } else {
                microphone.push(labelled_slot("mic-test-meter", "Microphone level").supporting("Shows how loud you are. Nothing is played back."));
                microphone.push(command("mic-test", if has("mic-on") { "Stop testing" } else { "Test microphone" }, Icon::Mic));
            }
            microphone.push(labelled_slot("input-volume", "Microphone volume"));
            page_screen(
                page,
                vec![
                    part("microphone", Some("Microphone"), None, microphone),
                    part("noise", Some("Noise suppression"), None, vec![slot("noise")]),
                    part(
                        "sensitivity",
                        Some("Input sensitivity"),
                        None,
                        vec![
                            labelled_slot("gate-meter", "Input level").supporting("Test your microphone above to see your level."),
                            labelled_slot("gate-threshold", "Sensitivity"),
                            toggle("gate-auto", "Automatically determine sensitivity").supporting("Your voice is let through above the room's noise."),
                        ],
                    ),
                    part("camera", Some("Camera"), None, camera),
                    part("share-fps", Some("Screen share frame rate"), None, vec![slot("share-fps")]),
                    part("share-size", Some("Screen share resolution"), None, vec![slot("share-size")]),
                    part("kept-people", None, None, vec![slot("kept-people")]),
                ],
            )
        }
        SettingsPage::Security => page_screen(
            page,
            vec![
                part("security-actions", None, None, vec![slot("security-actions")]),
                part("encryption", Some("Encryption"), None, vec![slot("settings-security-row")]),
                part("devices", Some("Devices signed into Matrix"), None, vec![slot("device-list")]),
                part(
                    "locked",
                    Some("Locked chats"),
                    Some(if has("can-lock") {
                        "A chat locked with your fingerprint or screen lock (its menu, Lock with fingerprint) opens again with your fingerprint or screen lock only. Unlocked, it locks itself when you have not been looking at it for:"
                    } else {
                        "To lock a chat, set a screen lock (PIN, pattern, password or biometrics) on this phone first."
                    }),
                    vec![row("lock-timeout-selector", "Lock after", Icon::Lock, ItemKind::Choice, Action::Command("lock-timeout".into()))],
                ),
                part("scan", None, None, vec![command("scan-desktop-qr-security", "Scan Desktop QR Code", Icon::Login)]),
            ],
        ),
        SettingsPage::StreamerMode => page_screen(
            page,
            vec![part(
                "streamer",
                Some("Streamer mode"),
                None,
                vec![
                    toggle("streamer-notifications", "Quiet notifications").supporting("Notifications say nothing of who or what."),
                    toggle("streamer-ids", "Hide IDs and links")
                        .supporting("User, room and device IDs, e-mail addresses, phone numbers and links show as dots."),
                    toggle("streamer-names", "Abbreviate names").supporting("Alice shows as A•••."),
                    toggle("streamer-auto", "Turn on while I share my screen"),
                    toggle("streamer-now", "Turn on now").supporting("Hides what could give people away."),
                ],
            )],
        ),
        SettingsPage::Bridges => page_screen(
            page,
            vec![part(
                "bridges",
                Some("Bridges"),
                None,
                vec![row("settings-bridges", "Connect a network", Icon::Link, ItemKind::Navigation, Action::Command("bridges".into()))],
            )],
        ),
        SettingsPage::Account => {
            let mut profile = vec![
                command("own-status-row", "Set status", Icon::Mood),
                command("own-name-row", "Display name", Icon::Edit),
            ];
            if has("has-picture") {
                profile.push(command("own-picture-remove", "Remove picture", Icon::Delete));
            }
            profile.push(command("own-picture", "Choose a picture…", Icon::Image));
            let mut account = Vec::new();
            if has("manage-url") {
                account.push(command("manage-account", "Manage account", Icon::ManageAccounts));
            }
            account.push(command("scan-desktop-qr", "Scan Desktop QR Code", Icon::Login));
            account.push(row("settings-account-row", "", Icon::Person, ItemKind::Info, Action::None));
            page_screen(
                page,
                vec![part("account", Some("Account"), None, account), part("profile", Some("Edit profile"), None, profile)],
            )
        }
        SettingsPage::Help => {
            let mut help = vec![
                command("help-report-bug", "Report a bug", Icon::Bug).supporting("Opens a report with the diagnostics below filled in"),
                command("help-onboarding", "Set up your app again", Icon::Palette)
                    .supporting("Theme, layout, profile and notifications, as when you first signed in"),
                command("help-whats-new", "What's new", Icon::Star).supporting("See what changed in this version"),
            ];
            if has("update") {
                help.push(command("update-notice", "Update available", Icon::Refresh));
            }
            help.push(row("help-version-row", "", Icon::Info, ItemKind::Info, Action::None));
            page_screen(
                page,
                vec![
                    part("help", Some("Help & Feedback"), None, help),
                    part(
                        "help-community",
                        None,
                        None,
                        vec![row("help-get-help", "Get help", Icon::Forum, ItemKind::Navigation, Action::Command("get-help".into()))],
                    ),
                    part(
                        "diagnostics",
                        Some("Diagnostics"),
                        None,
                        vec![command("help-diag-copy", "Copy all", Icon::Copy), row("help-diagnostics-row", "", Icon::Info, ItemKind::Info, Action::None)],
                    ),
                ],
            )
        }
        SettingsPage::Startup => return None,
    })
}

/// Room Info (RoomInfo.kt, #891, #951): a bottom-first page, from the lowest up: the room's header (its picture, name and topic, under its encryption
/// line), Leave (the least used and dangerous, asking again), Files, Privacy & encryption, Notifications and, at the very top, the people (a slot: one
/// group per kind). `encrypted` is the room's: it decides the encryption line's words and lock.
pub fn room_info(encrypted: bool) -> Screen {
    let (words, lock) = if encrypted { ("End-to-end encrypted", Icon::Lock) } else { ("Not encrypted", Icon::NoEncryption) };
    let choice = |key: &str, label: &str| {
        let id = format!("room-notify-{key}");
        row(&id, label, Icon::Bell, ItemKind::Choice, Action::Command(id.clone()))
    };
    Screen {
        id: "room-info".into(),
        surface: Surface::Page,
        edge: Edge::Trailing,
        bottom_first: true,
        pull_room: true,
        sections: vec![
            part(
                "info-header",
                None,
                None,
                vec![row("info-encryption-row", words, lock, ItemKind::Info, Action::None), row("info-header-row", "", Icon::Info, ItemKind::Info, Action::None)],
            ),
            part(
                "info-leave",
                None,
                None,
                vec![Item { haptic: Haptic::Commit, ..row("leave-room", "Leave room", Icon::Logout, ItemKind::Destructive, Action::ConfirmCommand("leave-room".into())).confirm("Tap again to leave") }],
            ),
            part("info-files", Some("Files"), None, vec![row("info-files-row", "Files shared in this room are in the chat.", Icon::Folder, ItemKind::Info, Action::None)]),
            part(
                "info-privacy",
                Some("Privacy & encryption"),
                None,
                vec![row("info-privacy-row", "Who can join", Icon::Lock, ItemKind::Navigation, Action::Page("privacy".into())).supporting("History for new members")],
            ),
            part(
                "info-notify",
                Some("Notifications"),
                None,
                vec![choice("mute", "Muted"), choice("mentions", "Only mentions"), choice("all", "All messages")],
            ),
            part("info-members", Some("Members"), None, vec![slot("info-members")]),
        ],
    }
}

/// Search this room's messages (SearchPanel.kt, #891): the field at the very bottom by the keyboard, a hint over it while nothing is typed, and the
/// results above filling upward (a slot: the sender's picture, who and when, and the message with the match marked), or the empty state.
pub fn search_panel() -> Screen {
    Screen {
        id: "search".into(),
        surface: Surface::Page,
        edge: Edge::Trailing,
        bottom_first: true,
        pull_room: false,
        sections: vec![
            part("search-field", None, None, vec![labelled_slot("search-input", "Search messages")]),
            part("search-hint", None, None, vec![row("search-hint", "Searches the messages this device has loaded.", Icon::Info, ItemKind::Info, Action::None)]),
            part(
                "search-results",
                None,
                None,
                vec![
                    row("search-none", "No messages found.", Icon::Search, ItemKind::Info, Action::None).supporting("Searches the messages this device has loaded."),
                    slot("search-hit"),
                ],
            ),
        ],
    }
}

/// A room's pinned messages (the pinned page, #413, #891): a bottom-first page of one group of pins (a slot: the picture, who, when and the message,
/// with a button that unpins it), or, with nothing pinned, the shared empty state.
pub fn pins() -> Screen {
    Screen {
        id: "pins".into(),
        surface: Surface::Page,
        edge: Edge::Trailing,
        bottom_first: true,
        pull_room: true,
        sections: vec![
            part("pinned-group", Some("Pinned messages"), None, vec![row("unpin", "Unpin", Icon::PinOff, ItemKind::Action, Action::Command("unpin".into())), slot("pinned-item")]),
            part(
                "pinned-empty",
                None,
                None,
                vec![row("pinned-empty", "All caught up", Icon::Pin, ItemKind::Info, Action::None).supporting("Nothing pinned yet. Long-press a message to pin it.")],
            ),
        ],
    }
}

/// Every screen of the phone that is not Settings home or a Settings page, in each of its variants: what the translation and the drift tests walk.
pub fn phone_screens() -> Vec<Screen> {
    vec![composer_bar(), lists_bar(true), lists_bar(false), room_info(true), room_info(false), search_panel(), pins(), account_switcher(), people_sheet(false), people_sheet(true), profile_card(&[]), profile_card(&["me"]), profile_card(&["room", "friend", "ignored", "note"]), call_screen(&[]), call_screen(&["can-video", "can-share", "camera-on", "can-flip-camera"])]
}

/// A screen by its id, for the apps: `settings` and `settings:<Page>` (the others come with their own steps).
pub fn screen(id: &str, flags: &[&str]) -> Option<Screen> {
    if id == "settings" {
        return Some(settings_home(flags.contains(&"update")));
    }
    match id {
        "room-info" => return Some(room_info(flags.contains(&"encrypted"))),
        "search" => return Some(search_panel()),
        "pins" => return Some(pins()),
        "composer-bar" => return Some(composer_bar()),
        "lists-bar" => return Some(lists_bar(flags.contains(&"servers"))),
        "account-switcher" => return Some(account_switcher()),
        "call" => return Some(call_screen(flags)),
        "profile-card" => return Some(profile_card(flags)),
        "reactions-sheet" => return Some(people_sheet(false)),
        "read-by-sheet" => return Some(people_sheet(true)),
        _ => {}
    }
    let key = id.strip_prefix("settings:")?;
    let page = SettingsPage::ALL.into_iter().find(|page| format!("{page:?}") == key)?;
    settings_page(page, flags)
}

/// Every label, title, note and supporting line the screens carry, for the translation tests (they reach `t` from the apps, not from a literal).
pub fn translatable_labels() -> Vec<String> {
    let flag_sets: [&[&str]; 3] = [&[], &["has-picture", "manage-url", "update", "can-lock", "camera-on", "can-flip-camera", "mic-on"], &["in-call"]];
    let mut out = Vec::new();
    for flags in flag_sets {
        let mut screens = vec![settings_home(flags.contains(&"update")), chat_chips(true)];
        screens.extend(phone_screens());
        screens.extend(SettingsPage::ALL.into_iter().filter_map(|page| settings_page(page, flags)));
        for screen in screens {
            for section in screen.sections {
                out.extend(section.title);
                out.extend(section.note);
                for item in section.items {
                    if !item.label.is_empty() {
                        out.push(item.label);
                    }
                    out.extend(item.supporting);
                    out.extend(item.confirm);
                }
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

/// The quick reactions at the top of a message's sheet on the phone, in order (RoomScreen.kt, #995): thumbs up, heart, laughing, party, surprised.
pub const MESSAGE_QUICK_REACTIONS: [&str; 5] = ["\u{1F44D}", "\u{2764}\u{FE0F}", "\u{1F602}", "\u{1F389}", "\u{1F62E}"];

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
    fn settings_home_is_a_bottom_first_page_with_the_profile_group_lowest_and_sign_out_highest() {
        let home = settings_home(false);
        assert_eq!(home.surface, Surface::Page);
        assert!(home.bottom_first && home.pull_room);
        let order = ids(&home);
        assert_eq!(order.first(), Some(&"account-switch"), "Switch account is the lowest row, under the profile row");
        assert_eq!(order[1], "profile-row", "the profile row is just above it");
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

    fn page(page: SettingsPage, flags: &[&str]) -> Screen {
        settings_page(page, flags).expect("a page")
    }

    #[test]
    fn every_phone_page_is_a_bottom_first_page_with_unique_ids() {
        let all = ["has-picture", "manage-url", "update", "can-lock", "camera-on", "can-flip-camera"];
        for p in SettingsPage::on_the_phone() {
            let screen = page(p, &all);
            assert_eq!(screen.id, settings_page_screen(p));
            assert!(screen.surface == Surface::Page && screen.bottom_first && screen.pull_room);
            let order = ids(&screen);
            let mut seen = std::collections::HashSet::new();
            assert!(order.iter().all(|id| seen.insert(*id)), "ids of {p:?} are unique");
            assert!(screen.sections.iter().all(|s| !s.items.is_empty()), "{p:?} has no empty section");
        }
        assert!(settings_page(SettingsPage::Startup, &[]).is_none(), "Startup is for a window only");
    }

    #[test]
    fn appearance_has_the_theme_lowest_and_the_language_highest() {
        let screen = page(SettingsPage::Appearance, &[]);
        let sections: Vec<&str> = screen.sections.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(sections, ["theme", "layout", "zoom", "bubbles", "time", "language"]);
        assert_eq!(ids(&screen).first(), Some(&"theme-share"));
    }

    #[test]
    fn toggles_tick_and_every_toggle_has_a_command_of_its_id() {
        for p in SettingsPage::on_the_phone() {
            let screen = page(p, &["update"]);
            for item in screen.sections.iter().flat_map(|s| &s.items).filter(|i| i.kind == ItemKind::Toggle) {
                assert_eq!(item.haptic, Haptic::Tick);
                assert_eq!(item.action, Action::Command(item.id.clone()));
            }
        }
    }

    #[test]
    fn conditional_rows_follow_the_flags() {
        let bare = page(SettingsPage::Account, &[]);
        let none = ids(&bare);
        assert!(!none.contains(&"own-picture-remove") && !none.contains(&"manage-account"));
        let full = page(SettingsPage::Account, &["has-picture", "manage-url"]);
        let some = ids(&full);
        assert!(some.contains(&"own-picture-remove") && some.contains(&"manage-account"));
        assert!(!ids(&page(SettingsPage::Help, &[])).contains(&"update-notice"));
        assert!(ids(&page(SettingsPage::Help, &["update"])).contains(&"update-notice"));
        let busy = page(SettingsPage::VoiceVideo, &["in-call"]);
        let calling = ids(&busy);
        assert!(calling.contains(&"camera-preview-busy") && !calling.contains(&"camera-preview") && !calling.contains(&"mic-test"));
    }

    #[test]
    fn the_iphone_notification_rows_follow_their_flags() {
        let ids_of = |flags: &[&str]| ids(&page(SettingsPage::Notifications, flags)).iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let bare = ids_of(&[]);
        assert!(!bare.contains(&"notify-limited".to_string()) && !bare.contains(&"notify-allow".to_string()), "Android raises neither");
        let iphone = ids_of(&["notify-limited", "notify-ask"]);
        assert!(iphone.contains(&"notify-limited".to_string()) && iphone.contains(&"notify-allow".to_string()));
    }

    #[test]
    fn the_profile_page_keeps_picture_remove_name_status_from_the_top() {
        let screen = page(SettingsPage::Account, &["has-picture", "manage-url"]);
        let profile = screen.sections.iter().find(|s| s.id == "profile").expect("the profile group");
        let top_down: Vec<&str> = profile.items.iter().rev().map(|i| i.id.as_str()).collect();
        assert_eq!(top_down, ["own-picture", "own-picture-remove", "own-name-row", "own-status-row"]);
        let account = screen.sections.iter().find(|s| s.id == "account").expect("the account group");
        let top_down: Vec<&str> = account.items.iter().rev().map(|i| i.id.as_str()).collect();
        assert_eq!(top_down, ["settings-account-row", "scan-desktop-qr", "manage-account"]);
    }

    /// Rows an app draws without naming their id in its source, because it draws a whole list of the core's rows alike (the home's pages), or that an app
    /// does not have yet, with why. A new row an app does not draw fails the test below until it is drawn or listed here on purpose.
    const NOT_IN_ANDROID: &[&str] = &["room-notify-mute", "room-notify-mentions", "room-notify-all"]; // (drawn from the core's list, the id after the prefix)
    const NOT_IN_IOS: &[(&str, &str)] = &[
        ("scan-desktop-qr", "no QR scanner on iPhone yet"),
        ("scan-desktop-qr-security", "no QR scanner on iPhone yet"),
        ("camera-preview", "the camera check is not on iPhone yet"),
        ("camera-preview-flip", "the camera check is not on iPhone yet"),
        ("camera-preview-busy", "the camera check is not on iPhone yet"),
        ("room-notify-mute", "drawn from the core's list, the id after the prefix"),
        ("room-notify-mentions", "drawn from the core's list, the id after the prefix"),
        ("room-notify-all", "drawn from the core's list, the id after the prefix"),
        ("update-notice", "the home's update notice waits for an update check on iPhone"),
        ("card-mod-view", "Mod view is not on iPhone yet"),
        ("call-share", "screen sharing is not on iPhone yet"),
        ("call-chat", "the call is not a sheet over the chat on iPhone yet"),
        ("streamer-now", "Streamer mode is not on iPhone yet"),
        ("streamer-auto", "Streamer mode is not on iPhone yet"),
        ("streamer-names", "Streamer mode is not on iPhone yet"),
        ("streamer-ids", "Streamer mode is not on iPhone yet"),
        ("streamer-notifications", "Streamer mode is not on iPhone yet"),
        ("settings-bridges", "Bridges are not on iPhone yet"),
        ("device-list", "iOS tags each device row (device-row-<id>) inside the section"),
        ("settings-security-row", "iOS tags the state and the backup line (settings-security-state, settings-security-backup)"),
        ("help-diagnostics-row", "iOS tags the diagnostics text (help-diagnostics)"),
    ];

    /// Screens whose rows an app draws from the core's list by id (the home's pages, a sheet's title and slots): the test checks the screen's own id is named by
    /// both apps, which is where they open it.
    const GENERIC_SCREENS: &[&str] = &["settings", "reactions-sheet", "read-by-sheet"];

    fn source_files(dir: &std::path::Path, extension: &str, out: &mut String) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if !["build", ".build", "xtool", ".gradle"].contains(&path.file_name().and_then(|n| n.to_str()).unwrap_or("")) {
                    source_files(&path, extension, out);
                }
            } else if path.extension().and_then(|e| e.to_str()) == Some(extension) {
                out.push_str(&std::fs::read_to_string(&path).unwrap_or_default());
            }
        }
    }

    #[test]
    fn every_row_of_every_settings_screen_is_drawn_by_both_apps() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let (mut kotlin, mut swift) = (String::new(), String::new());
        source_files(&root.join("apps/android/app/src/main"), "kt", &mut kotlin);
        source_files(&root.join("apps/ios/Morpheus"), "swift", &mut swift);
        let all = ["has-picture", "manage-url", "update", "can-lock", "camera-on", "can-flip-camera", "mic-on"];
        let mut screens = vec![settings_home(true)];
        screens.extend(phone_screens());
        screens.extend(SettingsPage::on_the_phone().into_iter().filter_map(|p| settings_page(p, &all)));
        let mut missing = Vec::new();
        for screen in screens {
            for item in screen.sections.iter().flat_map(|s| &s.items) {
                // The home's page rows and the rows the apps draw from the list alike (`for row in section.items`) are drawn by the loop.
                let generic = GENERIC_SCREENS.contains(&screen.id.as_str());
                let quoted = format!("\"{}\"", item.id);
                if !generic && !NOT_IN_ANDROID.contains(&item.id.as_str()) {
                    if !kotlin.contains(&quoted) {
                        missing.push(format!("Android does not draw {} of {}", item.id, screen.id));
                    }
                }
                if !generic && !NOT_IN_IOS.iter().any(|(id, _)| *id == item.id) {
                    if !swift.contains(&quoted) {
                        missing.push(format!("iOS does not draw {} of {}", item.id, screen.id));
                    }
                }
            }
        }
        for id in GENERIC_SCREENS {
            let quoted = format!("\"{id}\"");
            if *id != "settings" {
                if !kotlin.contains(&quoted) {
                    missing.push(format!("Android never names the screen {id}"));
                }
                if !swift.contains(&quoted) {
                    missing.push(format!("iOS never names the screen {id}"));
                }
            }
        }
        assert!(missing.is_empty(), "{missing:#?}");
    }

    #[test]
    fn the_account_switcher_is_a_sheet_of_the_accounts_then_add_then_sign_out() {
        let sheet = account_switcher();
        assert_eq!(sheet.surface, Surface::Sheet);
        assert!(!sheet.bottom_first, "read top down, as Android draws it");
        assert_eq!(sheet.sections[0].title.as_deref(), Some("Accounts"));
        assert_eq!(ids(&sheet), ["account-list", "account-add", "account-sign-out"]);
        let sign_out = sheet.sections[1].items.last().unwrap();
        assert_eq!((sign_out.kind, &sign_out.action), (ItemKind::Destructive, &Action::ConfirmCommand("sign-out".into())));
        assert_eq!(settings_home(false).sections.iter().flat_map(|s| &s.items).find(|i| i.id == "account-switch").unwrap().action, Action::Sheet(sheet.id.clone()));
        assert!(screen("account-switcher", &[]).is_some());
    }

    #[test]
    fn the_people_sheets_are_a_title_tabs_and_the_people_for_both_reactions_and_seen_by() {
        for (seen, id, title, rows) in [(false, "reactions-sheet", "Reactions", "reaction-by"), (true, "read-by-sheet", "Seen by", "read-by")] {
            let sheet = people_sheet(seen);
            assert_eq!((sheet.id.as_str(), sheet.surface, sheet.bottom_first), (id, Surface::Sheet, false));
            assert_eq!(sheet.sections[0].items[0].label, title);
            let want = [format!("{id}-title"), format!("{id}-tab"), format!("{id}-list"), rows.to_owned()];
            assert_eq!(ids(&sheet), want.iter().map(String::as_str).collect::<Vec<_>>());
            assert_eq!(screen(id, &[]).map(|s| s.id), Some(sheet.id));
        }
    }

    #[test]
    fn the_profile_card_is_a_sheet_that_differs_for_yourself_and_follows_the_flags() {
        let other = profile_card(&[]);
        assert_eq!((other.id.as_str(), other.surface, other.bottom_first), ("profile-card", Surface::Sheet, false));
        assert_eq!(ids(&other), ["card-avatar", "card-name", "card-id", "card-more", "card-role", "card-status", "card-mutual", "card-mutual-rooms", "card-message", "card-friend", "card-ignore"]);
        let all = profile_card(&["room", "friend", "ignored", "note"]);
        let labels: Vec<&str> = all.sections.iter().flat_map(|s| &s.items).map(|i| i.label.as_str()).collect();
        assert!(labels.contains(&"Remove friend") && labels.contains(&"Unignore") && labels.contains(&"Mod view") && labels.contains(&"Note"));
        assert!(ids(&other).iter().all(|id| !id.starts_with("card-own")));
        let me = profile_card(&["me", "room", "note"]);
        assert_eq!(ids(&me), ["card-avatar", "card-name", "card-id", "card-own-name", "card-own-name-save", "card-own-picture", "card-manage-account", "card-role", "card-status", "card-mutual", "card-mutual-rooms"]);
    }

    #[test]
    fn the_call_screen_has_the_bar_left_to_right_with_hang_up_last_and_the_more_part_top_down() {
        let plain = call_screen(&[]);
        assert_eq!(ids(&plain), ["call-mute", "call-deafen", "call-speaker", "call-hangup", "call-vc-timer", "call-settings", "call-invite-button", "call-chat", "call-signal"]);
        let full = call_screen(&["can-video", "can-share", "camera-on", "can-flip-camera"]);
        assert_eq!(ids(&full), ["call-mute", "call-deafen", "call-camera", "call-share", "call-speaker", "call-hangup", "call-vc-timer", "call-settings", "call-invite-button", "call-chat", "call-camera-flip", "call-signal"]);
        let hang_up = full.sections[0].items.last().unwrap();
        assert_eq!((hang_up.kind, hang_up.haptic, hang_up.icon), (ItemKind::Destructive, Haptic::Commit, Some(Icon::CallEnd)));
        assert!(full.sections[0].items.iter().filter(|i| i.kind == ItemKind::Toggle).all(|i| i.haptic == Haptic::Tick));
        assert!(!ids(&call_screen(&["can-flip-camera"])).contains(&"call-camera-flip"), "flipping needs the camera on");
        assert!(screen("call", &[]).is_some());
    }

    #[test]
    fn the_message_sheet_offers_five_quick_reactions() {
        assert_eq!(MESSAGE_QUICK_REACTIONS.len(), 5);
        assert_eq!(MESSAGE_QUICK_REACTIONS[4], "\u{1F62E}");
    }

    #[test]
    fn both_apps_draw_the_rails_marks_from_the_tokens() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let (mut kotlin, mut swift) = (String::new(), String::new());
        source_files(&root.join("apps/android/app/src/main"), "kt", &mut kotlin);
        source_files(&root.join("apps/ios/Morpheus"), "swift", &mut swift);
        for token in ["railMarkWidth", "railMarkSelected", "railMarkNews"] {
            assert!(kotlin.contains(token), "Android reads {token} from the core");
            assert!(swift.contains(token), "iOS reads {token} from the core");
        }
    }

    #[test]
    fn room_info_rests_on_its_header_with_leave_above_and_the_people_on_top() {
        let info = room_info(true);
        let sections: Vec<&str> = info.sections.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(sections, ["info-header", "info-leave", "info-files", "info-privacy", "info-notify", "info-members"]);
        assert!(info.bottom_first && info.surface == Surface::Page);
        let leave = info.sections[1].items.first().unwrap();
        assert_eq!((leave.kind, &leave.action), (ItemKind::Destructive, &Action::ConfirmCommand("leave-room".into())));
        assert_eq!(leave.confirm.as_deref(), Some("Tap again to leave"));
        let notify: Vec<&str> = info.sections[4].items.iter().rev().map(|i| i.id.as_str()).collect();
        assert_eq!(notify, ["room-notify-all", "room-notify-mentions", "room-notify-mute"], "All messages at the top");
        assert_eq!(info.sections[0].items[0].icon, Some(Icon::Lock));
        assert_eq!(room_info(false).sections[0].items[0].icon, Some(Icon::NoEncryption));
        assert_eq!(room_info(false).sections[0].items[0].label, "Not encrypted");
    }

    #[test]
    fn search_has_its_field_lowest_then_the_hint_then_the_results() {
        let search = search_panel();
        assert_eq!(ids(&search), ["search-input", "search-hint", "search-none", "search-hit"]);
        assert_eq!(ids(&pins()), ["unpin", "pinned-item", "pinned-empty"]);
        for screen in [room_info(true), search, pins()] {
            let order = ids(&screen);
            let mut seen = std::collections::HashSet::new();
            assert!(order.iter().all(|id| seen.insert(*id)), "ids of {} are unique", screen.id);
        }
    }

    #[test]
    fn the_home_pages_open_screens_that_exist() {
        for item in settings_home(true).sections.iter().flat_map(|s| &s.items) {
            if let Action::Page(id) = &item.action {
                assert!(screen(id, &[]).is_some(), "{id} is a screen");
            }
        }
        assert!(screen("settings", &[]).is_some() && screen("nonsense", &[]).is_none());
    }
}
