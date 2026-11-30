//! The quick switcher on the phone (#500, #455): the bottom search bar of each list opens it, and it searches every room, DM, server and
//! command. The matching and the order are view-model's (`switcher::search`), shared with the desktop's Ctrl+K.

use std::sync::Arc;

use morpheus_view_model::palette::{PaletteAction, PaletteState};
use morpheus_view_model::switcher::{phone_offers, search, Hit, SwitchRoom};

use crate::{MediaHandle, Morpheus};

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SwitcherKind {
    Server,
    Channel,
    Dm,
    /// A command; its `id` is the action's name (`Settings`, `StartDm`, `Join`, `CreateServer`, `Discover`, `Inbox`; `Settings…` for a settings page).
    Action,
    /// A setting, found by name; its `id` is its label.
    Setting,
}

/// One row of the switcher.
#[derive(uniffi::Record)]
pub struct SwitcherHit {
    pub kind: SwitcherKind,
    /// The room's id for a place, the action's name for a command.
    pub id: String,
    pub label: String,
    /// Where it lives ("Server", "Direct message", its server) or what it belongs to ("Settings · Appearance").
    pub detail: String,
    /// The desktop's icon name for a command or setting; empty for a place.
    pub icon: String,
    /// For a setting or a settings-page command: the settings group it lives on (`settings_groups` keys, e.g. `Appearance`); empty otherwise.
    pub page: String,
    /// For a setting: its anchor on that page (`search_settings`); empty otherwise.
    pub anchor: String,
    pub avatar: Option<Arc<MediaHandle>>,
    pub avatar_key: Option<String>,
}

#[uniffi::export]
impl Morpheus {
    /// What the switcher shows for `query`, best first (the app draws them bottom-up). `recent` is the rooms opened last, newest first; `current`
    /// the one open now; `light` is whether the light theme is on.
    pub fn switcher_search(&self, query: String, recent: Vec<String>, current: Option<String>, light: bool) -> Vec<SwitcherHit> {
        let Ok(session) = self.session() else { return Vec::new() };
        let all = self.rooms_now.lock().map(|r| r.clone()).unwrap_or_default();
        let mut listed: Vec<&morpheus_core::RoomSummary> = all.iter().filter(|r| !r.invited).collect();
        // Servers lead (the sort keeps each group in the order given).
        listed.sort_by_key(|r| !r.is_space);
        let place = |room: &morpheus_core::RoomSummary| -> Option<String> {
            room.parent_spaces
                .iter()
                .chain(all.iter().filter(|s| s.is_space && s.space_children.contains(&room.id)).map(|s| &s.id))
                .find_map(|id| all.iter().find(|s| &s.id == id && s.is_space))
                .map(|s| s.name.clone())
        };
        let rooms: Vec<SwitchRoom> = listed
            .iter()
            .map(|r| SwitchRoom {
                id: r.id.to_string(),
                name: r.name.clone(),
                real_name: r.name.clone(),
                kind: if r.is_space {
                    "Server".to_owned()
                } else if r.is_dm {
                    "Direct message".to_owned()
                } else {
                    place(r).unwrap_or_else(|| "Rooms".to_owned())
                },
                is_server: r.is_space,
            })
            .collect();
        let state = PaletteState { no_window: true, light, ..Default::default() };
        search(&rooms, &query, &recent, current.as_deref(), state, phone_offers)
            .into_iter()
            .map(|hit| match hit {
                Hit::Room(i) => {
                    let (room, item) = (listed[i], &rooms[i]);
                    SwitcherHit {
                        kind: if room.is_space { SwitcherKind::Server } else if room.is_dm { SwitcherKind::Dm } else { SwitcherKind::Channel },
                        id: item.id.clone(),
                        label: item.name.clone(),
                        detail: item.kind.clone(),
                        icon: String::new(),
                        page: String::new(),
                        anchor: String::new(),
                        avatar: room.avatar.clone().map(|m| MediaHandle::new(m, &session)),
                        avatar_key: room.avatar.as_ref().map(|m| m.key().to_owned()),
                    }
                }
                Hit::Action(a) => action_hit(a, false),
                Hit::Setting(s) => setting_hit(s),
            })
            .collect()
    }
}

/// A command as a row. `plain` (the Settings search) names a settings page by the page alone, not "Settings: Appearance".
fn action_hit(a: morpheus_view_model::palette::PaletteEntry, plain: bool) -> SwitcherHit {
    let label = match a.action {
        PaletteAction::SettingsPage(p) if plain => morpheus_view_model::i18n::t(p.label()),
        _ => a.label,
    };
    SwitcherHit {
        kind: SwitcherKind::Action,
        id: match a.action {
            PaletteAction::SettingsPage(_) => "SettingsPage".to_owned(),
            other => format!("{other:?}"),
        },
        label,
        detail: String::new(),
        icon: a.icon.to_owned(),
        page: match a.action { PaletteAction::SettingsPage(p) => format!("{p:?}"), _ => String::new() },
        anchor: String::new(),
        avatar: None,
        avatar_key: None,
    }
}

/// A setting as a row.
fn setting_hit(s: &'static morpheus_view_model::settings::SettingEntry) -> SwitcherHit {
    SwitcherHit {
        kind: SwitcherKind::Setting,
        id: s.label.to_owned(),
        label: s.label.to_owned(),
        detail: morpheus_view_model::i18n::tf("Settings · %{page}", &[("page", &morpheus_view_model::i18n::t(s.page.label()))]),
        icon: s.page.glyph().to_owned(),
        page: format!("{:?}", s.page),
        anchor: s.anchor.to_owned(),
        avatar: None,
        avatar_key: None,
    }
}

/// The Settings search (#631): the quick switcher limited to settings (view-model `switcher::search_settings`): the settings pages and the settings,
/// never a room, a person, a server or a command.
#[uniffi::export]
pub fn switcher_search_settings(query: String) -> Vec<SwitcherHit> {
    let state = PaletteState { no_window: true, ..Default::default() };
    morpheus_view_model::switcher::search_settings(&query, state)
        .into_iter()
        .filter_map(|hit| match hit {
            Hit::Action(a) => Some(action_hit(a, true)),
            Hit::Setting(s) => Some(setting_hit(s)),
            Hit::Room(_) => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use morpheus_view_model::settings::{SettingsPage, SETTINGS_INDEX};

    /// #626: a setting hit names its page by the key `settings_groups` uses and an anchor, so the app can open the page, not the Settings home.
    #[test]
    fn every_setting_and_settings_page_names_an_existing_page() {
        let keys: Vec<String> = SettingsPage::ALL.iter().map(|p| format!("{p:?}")).collect();
        let listed: Vec<String> = crate::settings::settings_groups().into_iter().map(|g| g.key).collect();
        for entry in SETTINGS_INDEX {
            let page = format!("{:?}", entry.page);
            assert!(keys.contains(&page), "{} names a page that does not exist: {page}", entry.label);
            assert!(!entry.anchor.is_empty(), "{} has no anchor", entry.label);
        }
        // What the phone's switcher offers (no window: no Startup) are all groups the app lists.
        for entry in SETTINGS_INDEX.iter().filter(|e| e.page != SettingsPage::Startup) {
            assert!(listed.contains(&format!("{:?}", entry.page)), "{} is on a page the phone does not list: {:?}", entry.label, entry.page);
        }
    }
}
