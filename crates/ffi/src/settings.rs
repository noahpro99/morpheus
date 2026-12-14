//! Settings: the look (a theme or a custom colour, shared as a code), the
//! language, and what notifies by default. The choices of the look and the
//! language are this device's, kept in the app's folder; the palettes, the
//! theme codes and the wording are `morpheus-view-model` (`theme`,
//! `theme_share`, `i18n`, `settings`).

use std::path::PathBuf;

use morpheus_core::NotifyMode;
use morpheus_view_model::{
    format,
    i18n,
    settings::{self, Theme, notify_default_kind},
    theme::{self, Palette},
    theme_share::SharedTheme,
};

use crate::{FfiError, Morpheus};

const FILE: &str = "appearance.txt";

/// The colours a screen draws with, `0xRRGGBB`.
#[derive(Debug, Clone, uniffi::Record)]
pub struct PaletteItem {
    /// The rail and the bars.
    pub background: u32,
    /// The chat.
    pub surface: u32,
    /// Cards, menus, the composer.
    pub raised: u32,
    pub text: u32,
    pub muted: u32,
    /// The accent colour for text (mentions, links).
    pub accent: u32,
    /// Text on the accent.
    pub on_accent: u32,
    /// The accent colour for fills (buttons, avatars).
    pub accent_solid: u32,
    /// Text on the accent fill.
    pub on_accent_solid: u32,
    pub danger: u32,
    /// Text on the danger colour (a mention pill, an unread badge).
    pub on_danger: u32,
    /// The Material 3 roles of this palette.
    pub material: MaterialItem,
    /// Dark text on light surfaces: the system bars flip with it.
    pub is_light: bool,
}

/// A look: a base theme and maybe a custom colour over it.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Appearance {
    /// `dark`, `midnight` or `light`.
    pub theme: String,
    /// A custom colour as six hex digits.
    pub colour: Option<String>,
    pub palette: PaletteItem,
}

/// A theme to pick.
#[derive(Debug, Clone, uniffi::Record)]
pub struct ThemeChoice {
    pub key: String,
    pub label: String,
    pub sidebar: u32,
    pub chat: u32,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct LanguageChoice {
    /// `system` or a language code.
    pub code: String,
    pub name: String,
}

/// What notifies by default: `all` or `mentions`.
#[derive(Debug, Clone, uniffi::Record)]
pub struct NotifyDefaults {
    pub dms: String,
    pub rooms: String,
}

/// `preferred` when it reads on `fill` (4.5:1), else black or white (`theme::readable_on`).
#[uniffi::export]
pub fn readable_on(preferred: u32, fill: u32) -> u32 {
    theme::readable_on(preferred, fill)
}

/// Your own chat bubble's fill (#894): `primary_container` moved towards `primary` until it
/// stands clearly apart from `other_fill` (everyone else's bubble, `surface_container_high`),
/// at least 3:1 (`theme::own_bubble_fill`).
#[uniffi::export]
pub fn own_bubble_fill(primary_container: u32, primary: u32, other_fill: u32) -> u32 {
    theme::own_bubble_fill(primary_container, primary, other_fill)
}

/// Black or white, whichever reads on `rgb` (`theme::on_colour`): the text on any fill a screen draws.
#[uniffi::export]
pub fn on_colour(rgb: u32) -> u32 {
    theme::on_colour(rgb)
}

/// Height of the one-line room state event, in dp.
#[uniffi::export]
pub fn state_row_height() -> f32 {
    theme::STATE_ROW_HEIGHT
}

fn palette_item(p: &Palette) -> PaletteItem {
    let m = p.material();
    let accent = theme::readable_on(p.accent, p.bg_chat);
    let danger = theme::readable_on(p.danger, p.bg_chat);
    // Plain 0xRRGGBB, as Android reads them (it adds the alpha); Swift reads both 0xRRGGBB and 0xRRGGBBAA.
    let rgba = |c: u32| c;
    PaletteItem {
        background: rgba(p.bg_rail),
        surface: rgba(p.bg_chat),
        raised: rgba(p.bg_elevated),
        text: rgba(m.on_surface),
        muted: rgba(m.on_surface_variant),
        accent: rgba(accent),
        on_accent: rgba(theme::on_colour(accent)),
        accent_solid: rgba(p.accent_solid),
        on_accent_solid: rgba(p.on_accent_solid()),
        danger: rgba(danger),
        on_danger: rgba(theme::on_colour(danger)),
        material: material_item(&m),
        is_light: theme::contrast(p.bg_chat, 0x000000) > theme::contrast(p.bg_chat, 0xffffff),
    }
}

/// The Material 3 colour roles (`theme::MaterialScheme`), `0xRRGGBB`: every on-colour picked by contrast.
#[derive(Debug, Clone, uniffi::Record)]
pub struct MaterialItem {
    pub primary: u32,
    pub on_primary: u32,
    pub primary_container: u32,
    pub on_primary_container: u32,
    pub secondary: u32,
    pub on_secondary: u32,
    pub secondary_container: u32,
    pub on_secondary_container: u32,
    pub tertiary: u32,
    pub on_tertiary: u32,
    pub tertiary_container: u32,
    pub on_tertiary_container: u32,
    pub error: u32,
    pub on_error: u32,
    pub error_container: u32,
    pub on_error_container: u32,
    pub background: u32,
    pub on_background: u32,
    pub surface: u32,
    pub on_surface: u32,
    pub surface_variant: u32,
    pub on_surface_variant: u32,
    pub surface_container_lowest: u32,
    pub surface_container_low: u32,
    pub surface_container: u32,
    pub surface_container_high: u32,
    pub surface_container_highest: u32,
    pub inverse_surface: u32,
    pub inverse_on_surface: u32,
    pub inverse_primary: u32,
    pub outline: u32,
    pub outline_variant: u32,
    pub scrim: u32,
}

fn material_item(m: &theme::MaterialScheme) -> MaterialItem {
    // Plain 0xRRGGBB, as Android reads them (it adds the alpha); Swift reads both 0xRRGGBB and 0xRRGGBBAA.
    let rgba = |c: u32| c;
    MaterialItem {
        primary: rgba(m.primary),
        on_primary: rgba(m.on_primary),
        primary_container: rgba(m.primary_container),
        on_primary_container: rgba(m.on_primary_container),
        secondary: rgba(m.secondary),
        on_secondary: rgba(m.on_secondary),
        secondary_container: rgba(m.secondary_container),
        on_secondary_container: rgba(m.on_secondary_container),
        tertiary: rgba(m.tertiary),
        on_tertiary: rgba(m.on_tertiary),
        tertiary_container: rgba(m.tertiary_container),
        on_tertiary_container: rgba(m.on_tertiary_container),
        error: rgba(m.error),
        on_error: rgba(m.on_error),
        error_container: rgba(m.error_container),
        on_error_container: rgba(m.on_error_container),
        background: rgba(m.background),
        on_background: rgba(m.on_background),
        surface: rgba(m.surface),
        on_surface: rgba(m.on_surface),
        surface_variant: rgba(m.surface_variant),
        on_surface_variant: rgba(m.on_surface_variant),
        surface_container_lowest: rgba(m.surface_container_lowest),
        surface_container_low: rgba(m.surface_container_low),
        surface_container: rgba(m.surface_container),
        surface_container_high: rgba(m.surface_container_high),
        surface_container_highest: rgba(m.surface_container_highest),
        inverse_surface: rgba(m.inverse_surface),
        inverse_on_surface: rgba(m.inverse_on_surface),
        inverse_primary: rgba(m.inverse_primary),
        outline: rgba(m.outline),
        outline_variant: rgba(m.outline_variant),
        scrim: rgba(m.scrim),
    }
}

fn appearance_of(shared: SharedTheme) -> Appearance {
    Appearance {
        theme: shared.theme.key().to_owned(),
        colour: shared.colour.map(|c| format!("{c:06x}")),
        palette: palette_item(&shared.palette()),
    }
}

pub(crate) fn shared_in(dir: &PathBuf) -> SharedTheme {
    let kept = std::fs::read_to_string(dir.join(FILE)).unwrap_or_default();
    let value = |name: &str| {
        kept.lines().find_map(|line| line.strip_prefix(name).and_then(|rest| rest.strip_prefix('=')))
    };
    SharedTheme {
        theme: Theme::from_key(value("theme").unwrap_or_default()),
        colour: value("colour").and_then(theme::parse_hex),
        glass: Default::default(),
    }
}

pub(crate) fn save(dir: &PathBuf, shared: &SharedTheme) -> Result<(), FfiError> {
    // A custom colour in use goes in the history of looks (the theme row and the Custom panel show it, #490).
    if let Some(colour) = shared.colour {
        let mut history = crate::theme_row::history_in(dir);
        history.record(morpheus_view_model::theme_history::Look { theme: shared.theme, colour: Some(colour) });
        crate::theme_row::keep_history(dir, &history);
    }
    let mut text = format!("theme={}\n", shared.theme.key());
    if let Some(colour) = shared.colour {
        text.push_str(&format!("colour={colour:06x}\n"));
    }
    std::fs::create_dir_all(dir)
        .and_then(|()| std::fs::write(dir.join(FILE), text))
        .map_err(|err| FfiError::Failed { reason: format!("could not save the look: {err}") })
}

fn mode_key(mode: NotifyMode) -> &'static str {
    match mode {
        NotifyMode::AllMessages => "all",
        _ => "mentions",
    }
}

#[uniffi::export]
impl Morpheus {
    /// The look in use.
    pub fn appearance(&self) -> Appearance {
        appearance_of(shared_in(&self.dir))
    }

    /// The themes to pick from.
    pub fn themes(&self) -> Vec<ThemeChoice> {
        Theme::ALL
            .into_iter()
            .map(|t| {
                let (sidebar, chat) = theme::swatch(t);
                ThemeChoice { key: t.key().into(), label: t.label().into(), sidebar, chat }
            })
            .collect()
    }

    /// Use a base theme (the custom colour goes).
    pub fn set_theme(&self, key: String) -> Result<Appearance, FfiError> {
        let shared = SharedTheme { theme: Theme::from_key(&key), colour: None, glass: Default::default() };
        save(&self.dir, &shared)?;
        Ok(appearance_of(shared))
    }

    /// Colour everything from one colour (six hex digits, `#` optional).
    pub fn set_custom_colour(&self, hex: String) -> Result<Appearance, FfiError> {
        let colour = theme::parse_hex(&hex).ok_or_else(|| FfiError::Failed {
            reason: format!("\"{}\" is not a colour (six hex digits, like 2a4d8f).", hex.trim()),
        })?;
        let shared = SharedTheme { colour: Some(colour), ..shared_in(&self.dir) };
        save(&self.dir, &shared)?;
        Ok(appearance_of(shared))
    }

    /// The code to give someone to get this look.
    pub fn theme_code(&self) -> String {
        shared_in(&self.dir).encode()
    }

    /// Use the look a code (as pasted) holds.
    pub fn apply_theme_code(&self, text: String) -> Result<Appearance, FfiError> {
        let shared = SharedTheme::decode(&text).map_err(|err| FfiError::Failed { reason: err.message() })?;
        save(&self.dir, &shared)?;
        Ok(appearance_of(shared))
    }

    /// The languages to pick from, the system's first.
    pub fn languages(&self) -> Vec<LanguageChoice> {
        let mut all = vec![LanguageChoice { code: "system".into(), name: i18n::t("System default") }];
        all.extend(i18n::LANGUAGES.iter().map(|l| LanguageChoice { code: l.code.into(), name: l.name.into() }));
        all
    }

    /// What was picked: `system` or a code.
    pub fn language_choice(&self) -> String {
        i18n::load_choice(&self.dir).key().to_owned()
    }

    /// Show the words in this language (`system`: the phone's); kept.
    pub fn set_language(&self, code: String) -> Result<(), FfiError> {
        let choice = i18n::Choice::from_key(&code);
        i18n::save_choice(&self.dir, choice)
            .map_err(|err| FfiError::Failed { reason: format!("could not save the language: {err}") })?;
        i18n::set_language(choice.resolve(&i18n::system_languages()));
        Ok(())
    }

    /// Use the saved language (at start).
    pub fn start_language(&self) {
        i18n::init(&self.dir);
    }

    /// Whether times show on a 24-hour clock (12-hour, "3:07 PM", is the default).
    pub fn clock_24_hour(&self) -> bool {
        format::use_24_hour()
    }

    /// Show times on a 24-hour clock or the 12-hour one; kept.
    pub fn set_clock_24_hour(&self, on: bool) -> Result<(), FfiError> {
        format::save_24_hour(&self.dir, on)
            .map_err(|err| FfiError::Failed { reason: format!("could not save the clock: {err}") })?;
        format::set_24_hour(on);
        Ok(())
    }

    /// Use the saved clock (at start).
    pub fn start_clock(&self) {
        format::init_clock(&self.dir);
    }

    /// Whether the timeline draws chat bubbles (off: today's left-aligned layout).
    pub fn chat_bubbles(&self) -> bool {
        settings::chat_bubbles()
    }

    /// Draw the timeline as chat bubbles or as today's layout; kept.
    pub fn set_chat_bubbles(&self, on: bool) -> Result<(), FfiError> {
        settings::save_chat_bubbles(&self.dir, on)
            .map_err(|err| FfiError::Failed { reason: format!("could not save the chat bubbles: {err}") })?;
        settings::set_chat_bubbles(on);
        Ok(())
    }

    /// Use the saved chat bubbles choice (at start).
    pub fn start_chat_bubbles(&self) {
        settings::init_chat_bubbles(&self.dir);
    }

    /// When a message was sent, as people say it ("just now", "5 min ago", "Yesterday at 3:07 PM"),
    /// seen at `now_ms`; drawn at draw time so it rolls over at midnight.
    pub fn message_time(&self, timestamp_ms: u64, now_ms: u64) -> String {
        format::message_time(timestamp_ms, now_ms)
    }

    /// A date divider's label: "Today", "Yesterday", "Nov 8" or "Nov 8, 2025", seen at `now_ms`.
    pub fn day_label(&self, timestamp_ms: u64, now_ms: u64) -> String {
        format::day_label(timestamp_ms, now_ms)
    }

    /// The words for `key` in the language in use.
    pub fn translate(&self, key: String) -> String {
        i18n::t(&key)
    }

    /// What notifies by default, in DMs and in rooms.
    pub async fn notify_defaults(&self) -> Result<NotifyDefaults, FfiError> {
        let session = self.session()?;
        Ok(NotifyDefaults {
            dms: mode_key(session.default_notify_mode(true).await?).into(),
            rooms: mode_key(session.default_notify_mode(false).await?).into(),
        })
    }

    /// Choose what notifies by default (`dm`: direct messages, else rooms): `all` or `mentions`.
    pub async fn set_notify_default(&self, dm: bool, mode: String) -> Result<(), FfiError> {
        let mode = if mode == "all" { NotifyMode::AllMessages } else { NotifyMode::MentionsOnly };
        let _ = notify_default_kind(dm);
        Ok(self.session()?.set_default_notify_mode(dm, mode).await?)
    }
}

/// A group on the Settings list (the desktop's pages, as the phone shows them).
#[derive(uniffi::Record)]
pub struct SettingsGroup {
    /// Stable: `Account`, `Notifications`, `Appearance`, ...
    pub key: String,
    /// English; the app translates it.
    pub label: String,
    /// The desktop's icon name (`user`, `bell`, ...).
    pub glyph: String,
}

/// One setting the search found: its name and the group and anchor it lives under.
#[derive(uniffi::Record)]
pub struct SettingHit {
    pub label: String,
    pub group: String,
    pub anchor: String,
}

/// The settings pages as the phone lists them (#902), from the bottom of its bottom-first list up: the most likely
/// to be used first (Appearance), the least likely last (Help & Feedback); My Account stays, behind the profile row.
#[uniffi::export]
pub fn settings_groups() -> Vec<SettingsGroup> {
    morpheus_view_model::settings::SettingsPage::on_the_phone()
        .into_iter()
        .map(|page| SettingsGroup { key: format!("{page:?}"), label: page.label().to_owned(), glyph: page.glyph().to_owned() })
        .collect()
}

/// The settings whose name or words match every word of `query` (the desktop's search, one index).
#[uniffi::export]
pub fn search_settings(query: String) -> Vec<SettingHit> {
    morpheus_view_model::settings::find_settings(&query, false)
        .into_iter()
        .map(|entry| SettingHit { label: entry.label.to_owned(), group: format!("{:?}", entry.page), anchor: entry.anchor.to_owned() })
        .collect()
}

#[cfg(test)]
mod search_tests {
    use super::*;

    #[test]
    fn groups_are_the_phones_order_from_the_bottom_and_theme_is_found_under_appearance() {
        let keys: Vec<String> = settings_groups().into_iter().map(|g| g.key).collect();
        // #902: the phone draws this list reversed from the bottom, so the most used page is the first (lowest).
        assert_eq!(keys.first().map(String::as_str), Some("Appearance"), "Appearance is the bottom row: {keys:?}");
        assert_eq!(keys.last().map(String::as_str), Some("Account"), "My Account is behind the profile row: {keys:?}");
        assert!(!keys.contains(&"Startup".to_owned()));
        let hits = search_settings("theme".into());
        assert!(hits.iter().any(|h| h.group == "Appearance" && h.anchor == "theme"), "{}", hits.len());
        assert!(search_settings("   ".into()).is_empty());
    }

    /// Android reads every theme colour as 0xRRGGBB and adds the alpha itself; a colour moved to
    /// 0xRRGGBBAA (as an iOS change once did) shifts every channel and makes the app's theme wrong.
    #[test]
    fn theme_colours_reach_the_apps_as_plain_rrggbb() {
        let p = theme::DARK;
        let item = palette_item(&p);
        for c in [item.background, item.surface, item.raised, item.text, item.muted, item.accent, item.on_accent] {
            assert!(c <= 0xFFFFFF, "{c:#x} is not 0xRRGGBB");
        }
        assert_eq!(item.background, p.bg_rail, "the background is the palette's colour unchanged");
        let m = material_item(&p.material());
        assert!(m.primary <= 0xFFFFFF && m.on_primary <= 0xFFFFFF);
    }
}

/// The two lists the phone's swipes move between.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SwipeList {
    Servers,
    Dms,
}

/// What a swipe along a list does (`view_model::list_swipes`).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum SwipeStep {
    Show { list: SwipeList },
    Open { room: String },
    Nothing,
}

/// The chats-opened-last record after `room` was opened (`kept` is the record as stored, empty for none).
#[uniffi::export]
pub fn last_chats_opened(kept: String, room: String, is_dm: bool, server: Option<String>) -> String {
    let mut last = morpheus_view_model::list_swipes::LastChats::parse(&kept);
    last.opened(&room, is_dm, server.as_deref());
    last.encode()
}

/// The channel last opened in this server (its rail key), if one was (#499).
#[uniffi::export]
pub fn last_chat_in_server(kept: String, server: String) -> Option<String> {
    morpheus_view_model::list_swipes::LastChats::parse(&kept).last_in(&server).map(str::to_owned)
}

/// The index of the channel a server opens on when none was opened there yet (#506): the desktop's pick, the first text channel listed.
#[uniffi::export]
pub fn default_channel(voice: Vec<bool>) -> Option<u32> {
    morpheus_view_model::list_swipes::default_channel(&voice).map(|i| i as u32)
}

/// Whether a chat (a DM or not) goes back to the DMs list (else Servers) when a swipe sends it away (#469).
#[uniffi::export]
pub fn chat_list_is_dms(is_dm: bool) -> bool {
    morpheus_view_model::list_swipes::list_of_chat(is_dm) == morpheus_view_model::list_swipes::List::Dms
}

/// Whether a chat (a DM or not) sits at the left edge of the screen: it comes in from there and leaves to it (#464).
#[uniffi::export]
pub fn chat_edge_is_left(is_dm: bool) -> bool {
    morpheus_view_model::list_swipes::chat_edge(is_dm) == morpheus_view_model::list_swipes::Finger::Left
}

/// Whether a drag of `distance` pixels across a pane `width` wide goes through or springs back.
#[uniffi::export]
pub fn swipe_commits(distance: f32, width: f32) -> bool {
    morpheus_view_model::list_swipes::swipe_commits(distance, width)
}

/// [`swipe_commits`] or a quick flick: the finger lifted going `velocity` pixels a second (#486).
#[uniffi::export]
pub fn swipe_commits_with_velocity(distance: f32, velocity: f32, width: f32) -> bool {
    morpheus_view_model::list_swipes::swipe_commits_with_velocity(distance, velocity, width)
}

/// What a swipe on `list` does; `finger_left` is the direction the finger moved; `server` is the rail entry Servers shows (#499).
#[uniffi::export]
pub fn list_swipe(kept: String, list: SwipeList, finger_left: bool, server: Option<String>) -> SwipeStep {
    use morpheus_view_model::list_swipes::{Finger, List, Step};
    let list = match list {
        SwipeList::Servers => List::Servers,
        SwipeList::Dms => List::Dms,
    };
    let finger = if finger_left { Finger::Left } else { Finger::Right };
    match morpheus_view_model::list_swipes::LastChats::parse(&kept).swipe(list, finger, server.as_deref()) {
        Step::Show(List::Servers) => SwipeStep::Show { list: SwipeList::Servers },
        Step::Show(List::Dms) => SwipeStep::Show { list: SwipeList::Dms },
        Step::Open(room) => SwipeStep::Open { room },
        Step::Nothing => SwipeStep::Nothing,
    }
}

/// The side a drag is locked to once it has moved (#525).
#[uniffi::export]
pub fn swipe_drag_lock(lock: f32, amount: f32) -> f32 {
    morpheus_view_model::list_swipes::drag_lock(lock, amount)
}

/// A drag's distance after a move: a reversal stops at the start instead of crossing into the opposite swipe (#525).
#[uniffi::export]
pub fn swipe_drag_total(total: f32, amount: f32, lock: f32) -> f32 {
    morpheus_view_model::list_swipes::drag_total(total, amount, lock)
}

/// What notifications do on this device (the desktop's "This device" section of Notifications).
#[derive(Clone, uniffi::Record)]
pub struct NotifyDevice {
    /// Notifications are shown at all.
    pub enabled: bool,
    /// A message that notifies you makes a sound.
    pub sounds: bool,
    /// What a notification gives away: `full`, `sender` or `hidden`.
    pub content: String,
}

/// One choice of what a notification gives away.
#[derive(Clone, uniffi::Record)]
pub struct NotifyContentChoice {
    pub key: String,
    pub label: String,
}

#[uniffi::export]
impl Morpheus {
    pub fn notify_device(&self) -> NotifyDevice {
        use morpheus_view_model::settings as s;
        NotifyDevice {
            enabled: s::notifications_enabled(&self.dir),
            sounds: s::message_sounds_enabled(&self.dir),
            content: s::notification_content(&self.dir).key().to_owned(),
        }
    }

    pub fn set_notify_enabled(&self, on: bool) -> Result<(), crate::FfiError> {
        morpheus_view_model::settings::set_notifications_enabled(&self.dir, on).map_err(|e| crate::FfiError::Failed { reason: e.to_string() })
    }

    pub fn set_notify_sounds(&self, on: bool) -> Result<(), crate::FfiError> {
        morpheus_view_model::settings::set_message_sounds_enabled(&self.dir, on).map_err(|e| crate::FfiError::Failed { reason: e.to_string() })
    }

    pub fn notify_content_choices(&self) -> Vec<NotifyContentChoice> {
        morpheus_view_model::settings::NotificationContent::ALL
            .into_iter()
            .map(|c| NotifyContentChoice { key: c.key().to_owned(), label: morpheus_view_model::i18n::t(c.label()) })
            .collect()
    }

    pub fn set_notify_content(&self, key: String) -> Result<(), crate::FfiError> {
        let content = morpheus_view_model::settings::NotificationContent::ALL
            .into_iter()
            .find(|c| c.key() == key)
            .ok_or_else(|| crate::FfiError::Failed { reason: "That is not a choice.".into() })?;
        morpheus_view_model::settings::set_notification_content(&self.dir, content).map_err(|e| crate::FfiError::Failed { reason: e.to_string() })
    }
}

/// Use this theme and custom colour (and so keep a custom one in the history of looks).
pub(crate) fn use_look(dir: &PathBuf, theme: Theme, colour: Option<u32>) -> Result<Appearance, FfiError> {
    let shared = SharedTheme { theme, colour, glass: Default::default() };
    save(dir, &shared)?;
    Ok(appearance_of(shared))
}

/// The zoom of the app's text and sizes (the desktop's Ctrl +/-, #542): a percentage in browser-like steps from 50 to 200, kept on this device.
#[derive(Clone, uniffi::Record)]
pub struct UiZoom {
    pub percent: u16,
    /// "125%".
    pub label: String,
    /// The scale to draw at, 1.0 at 100%.
    pub factor: f32,
}

fn zoom_of(percent: u16) -> UiZoom {
    use morpheus_view_model::ui_zoom as z;
    UiZoom { percent: z::clamp(percent), label: z::label(percent), factor: z::factor(percent) }
}

#[uniffi::export]
impl Morpheus {
    /// The zoom kept on this device (100% by default).
    pub fn ui_zoom(&self) -> UiZoom {
        zoom_of(morpheus_view_model::ui_zoom::load(&self.dir))
    }

    /// A step up (`1`), a step down (`-1`) or back to 100% (`0`); kept.
    pub fn step_ui_zoom(&self, direction: i32) -> UiZoom {
        use morpheus_view_model::ui_zoom as z;
        let now = z::load(&self.dir);
        let next = match direction.signum() {
            1 => z::zoom_in(now),
            -1 => z::zoom_out(now),
            _ => z::DEFAULT,
        };
        let _ = z::save(&self.dir, next);
        zoom_of(next)
    }
}
