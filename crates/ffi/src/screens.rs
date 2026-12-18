//! Screens defined in the core (#963, `morpheus_view_model::screens`), for the apps to render: surface, sections and items in order, ids, labels,
//! icons, kinds, actions and haptics, and the shared layout tokens.

use morpheus_view_model::{i18n, screens};

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ScreenSurface {
    Page,
    Sheet,
    Palette,
    Panel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ScreenEdge {
    Trailing,
    Leading,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ScreenIcon {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ScreenHaptic {
    None,
    Tap,
    Commit,
    Tick,
    Grab,
    LongPress,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ScreenItemKind {
    Navigation,
    Toggle,
    Choice,
    Action,
    Destructive,
    Info,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum ScreenAction {
    None,
    Page { screen: String },
    Sheet { screen: String },
    Command { name: String },
    ConfirmCommand { name: String },
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct ScreenItem {
    /// Stable: the test tag / accessibility identifier.
    pub id: String,
    /// Translated.
    pub label: String,
    pub icon: Option<ScreenIcon>,
    pub kind: ScreenItemKind,
    pub action: ScreenAction,
    pub haptic: ScreenHaptic,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct ScreenSection {
    pub id: String,
    pub title: Option<String>,
    pub items: Vec<ScreenItem>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct ScreenDef {
    pub id: String,
    pub surface: ScreenSurface,
    pub edge: ScreenEdge,
    /// Sections and items are listed from the bottom up: the first is the lowest.
    pub bottom_first: bool,
    /// Half a page of room above the first item (#868).
    pub pull_room: bool,
    pub sections: Vec<ScreenSection>,
}

/// The tuned layout tokens the apps share (dp on Android, pt on iOS).
#[derive(Debug, Clone, uniffi::Record)]
pub struct ScreenTokens {
    pub reaction_height: f32,
    pub reaction_gap: f32,
    pub reaction_pad_x: f32,
    pub reaction_pad_y: f32,
    pub reaction_emoji: f32,
    pub reaction_under_text: f32,
    pub row_height: f32,
    pub rail_icon: f32,
    pub rail_mark_width: f32,
    pub rail_mark_selected: f32,
    pub rail_mark_news: f32,
    pub rail_corner: f32,
    pub search_bar_height: f32,
    pub space_lg: f32,
    pub space_md: f32,
    pub avatar: f32,
    pub target: f32,
    pub pill_radius: f32,
}

fn icon(icon: screens::Icon) -> ScreenIcon {
    use screens::Icon as I;
    match icon {
        I::User => ScreenIcon::User,
        I::Shield => ScreenIcon::Shield,
        I::Bell => ScreenIcon::Bell,
        I::Palette => ScreenIcon::Palette,
        I::Mic => ScreenIcon::Mic,
        I::EyeOff => ScreenIcon::EyeOff,
        I::Link => ScreenIcon::Link,
        I::Help => ScreenIcon::Help,
        I::Logout => ScreenIcon::Logout,
        I::SwitchAccount => ScreenIcon::SwitchAccount,
        I::Refresh => ScreenIcon::Refresh,
        I::Rocket => ScreenIcon::Rocket,
        I::Settings => ScreenIcon::Settings,
        I::Phone => ScreenIcon::Phone,
        I::Search => ScreenIcon::Search,
        I::Pin => ScreenIcon::Pin,
        I::Info => ScreenIcon::Info,
        I::Lock => ScreenIcon::Lock,
        I::LockOpen => ScreenIcon::LockOpen,
    }
}

fn def(screen: screens::Screen) -> ScreenDef {
    ScreenDef {
        id: screen.id,
        surface: match screen.surface {
            screens::Surface::Page => ScreenSurface::Page,
            screens::Surface::Sheet => ScreenSurface::Sheet,
            screens::Surface::Palette => ScreenSurface::Palette,
            screens::Surface::Panel => ScreenSurface::Panel,
        },
        edge: match screen.edge {
            screens::Edge::Trailing => ScreenEdge::Trailing,
            screens::Edge::Leading => ScreenEdge::Leading,
        },
        bottom_first: screen.bottom_first,
        pull_room: screen.pull_room,
        sections: screen
            .sections
            .into_iter()
            .map(|section| ScreenSection {
                id: section.id,
                title: section.title.as_deref().map(i18n::t),
                items: section
                    .items
                    .into_iter()
                    .map(|item| ScreenItem {
                        id: item.id,
                        label: i18n::t(&item.label),
                        icon: item.icon.map(icon),
                        kind: match item.kind {
                            screens::ItemKind::Navigation => ScreenItemKind::Navigation,
                            screens::ItemKind::Toggle => ScreenItemKind::Toggle,
                            screens::ItemKind::Choice => ScreenItemKind::Choice,
                            screens::ItemKind::Action => ScreenItemKind::Action,
                            screens::ItemKind::Destructive => ScreenItemKind::Destructive,
                            screens::ItemKind::Info => ScreenItemKind::Info,
                        },
                        action: match item.action {
                            screens::Action::None => ScreenAction::None,
                            screens::Action::Page(screen) => ScreenAction::Page { screen },
                            screens::Action::Sheet(screen) => ScreenAction::Sheet { screen },
                            screens::Action::Command(name) => ScreenAction::Command { name },
                            screens::Action::ConfirmCommand(name) => ScreenAction::ConfirmCommand { name },
                        },
                        haptic: match item.haptic {
                            screens::Haptic::None => ScreenHaptic::None,
                            screens::Haptic::Tap => ScreenHaptic::Tap,
                            screens::Haptic::Commit => ScreenHaptic::Commit,
                            screens::Haptic::Tick => ScreenHaptic::Tick,
                            screens::Haptic::Grab => ScreenHaptic::Grab,
                            screens::Haptic::LongPress => ScreenHaptic::LongPress,
                        },
                    })
                    .collect(),
            })
            .collect(),
    }
}

/// Settings home on the phone: a bottom-first page of the profile, Switch account, the update notice (when there is one), the pages and Sign out.
#[uniffi::export]
pub fn screen_settings_home(update_available: bool) -> ScreenDef {
    def(screens::settings_home(update_available))
}

/// The chips under the composer: Call, Search, Pins and Info (the Info chip carries the room's lock).
#[uniffi::export]
pub fn screen_chat_chips(encrypted: bool) -> ScreenDef {
    def(screens::chat_chips(encrypted))
}

/// The tuned layout tokens.
#[uniffi::export]
pub fn screen_tokens() -> ScreenTokens {
    use screens::Tokens as T;
    ScreenTokens {
        reaction_height: T::REACTION_HEIGHT,
        reaction_gap: T::REACTION_GAP,
        reaction_pad_x: T::REACTION_PAD_X,
        reaction_pad_y: T::REACTION_PAD_Y,
        reaction_emoji: T::REACTION_EMOJI,
        reaction_under_text: T::REACTION_UNDER_TEXT,
        row_height: T::ROW_HEIGHT,
        rail_icon: T::RAIL_ICON,
        rail_mark_width: T::RAIL_MARK_WIDTH,
        rail_mark_selected: T::RAIL_MARK_SELECTED,
        rail_mark_news: T::RAIL_MARK_NEWS,
        rail_corner: T::RAIL_CORNER,
        search_bar_height: T::SEARCH_BAR_HEIGHT,
        space_lg: T::SPACE_LG,
        space_md: T::SPACE_MD,
        avatar: T::AVATAR,
        target: T::TARGET,
        pill_radius: T::PILL_RADIUS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_definition_crosses_ffi_in_order() {
        let home = screen_settings_home(true);
        assert_eq!(home.surface, ScreenSurface::Page);
        assert!(home.bottom_first);
        let ids: Vec<&str> = home.sections.iter().flat_map(|s| s.items.iter().map(|i| i.id.as_str())).collect();
        assert_eq!(ids.first(), Some(&"profile-row"));
        assert_eq!(ids.last(), Some(&"sign-out"));
        let sign_out = home.sections.iter().flat_map(|s| &s.items).find(|i| i.id == "sign-out").unwrap();
        assert!(matches!(sign_out.action, ScreenAction::ConfirmCommand { .. }));
    }
}
