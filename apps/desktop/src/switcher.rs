//! The quick switcher, Ctrl+K (`crates/ui/src/components/switcher.rs`): type
//! to filter rooms and actions, arrows to move, Enter to pick. Rooms come
//! first; actions match on their label. Opens the room it is given without
//! joining a voice channel's call. The settings entries of the Dioxus
//! palette are not ported.

use crate::view_model::i18n::t;
use crate::view_model::i18n::ts;
use std::sync::Arc;

use gpui::{
    BoxShadow, Context, Entity, EventEmitter, FontWeight, IntoElement, MouseButton, Render, Window,
    div, point, prelude::*, px, rgb, rgba,
};
use morpheus_core::{OwnedRoomId, RoomSummary};

use crate::view_model::settings::find_settings;
use crate::{
    e2e::E2eExt as _,
    icons::icon,
    input::{Changed, Nav, NavKey, TextInput},
    media::avatar,
    theme,
};

/// What the switcher asks of the shell.
pub enum SwitcherEvent {
    /// One setting, opened on its page.
    Setting(&'static crate::view_model::settings::SettingEntry),
    Room(OwnedRoomId),
    Action(Action),
    /// Switch to the stored account with this key.
    SwitchAccount(String),
    /// Sign another account in.
    AddAccount,
    /// A right-click menu action for where you are.
    Menu(crate::view_model::menu::MenuAction),
    Close,
}

impl EventEmitter<SwitcherEvent> for Switcher {}

pub use crate::view_model::palette::PaletteAction as Action;
use crate::view_model::palette::{PaletteEntry, PaletteState};

/// A room the switcher can open, with where it lives.
pub struct SwitchRoom {
    pub id: OwnedRoomId,
    pub name: String,
    /// Its server, "Direct message", or "Rooms".
    pub kind: String,
    /// What its picture's letter comes from: the server's name for a channel.
    pub letter_of: String,
    pub picture: Option<Arc<gpui::Image>>,
    /// A server's picture is a rounded square, a person's or room's a circle.
    pub squircle: bool,
    /// The name it has without your nickname (a DM's person), also matched.
    pub real_name: String,
}

/// One account signed in on this device, listed under "Switch account".
pub struct SwitchAccount {
    pub key: String,
    pub user_id: String,
    /// The person's name, as streamer mode may show it.
    pub name: String,
    /// The server they are signed in to, without the scheme.
    pub server: String,
    pub picture: Option<Arc<gpui::Image>>,
    pub active: bool,
}

/// What the palette shows: the commands, or the accounts of "Switch account".
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Commands,
    Accounts,
}

#[derive(Clone)]
enum Entry {
    /// An action of the open room's or server's right-click menu.
    Context(usize),
    Setting(&'static crate::view_model::settings::SettingEntry),
    Room(usize),
    Action(PaletteEntry),
    Account(usize),
}

pub struct Switcher {
    input: Entity<TextInput>,
    pub rooms: Vec<SwitchRoom>,
    state: PaletteState,
    cursor: usize,
    focus_next: bool,
    scroll: gpui::ScrollHandle,
    /// The menu actions that apply to where you are (#276).
    context: Vec<crate::view_model::palette::ContextEntry>,
    /// The rooms last opened, newest first, and the one open now (#375).
    pub recent: Vec<String>,
    pub current: Option<String>,
    /// The accounts "Switch account" lists (#836).
    accounts: Vec<SwitchAccount>,
    mode: Mode,
}

impl Switcher {
    pub fn new(
        rooms: Vec<SwitchRoom>,
        state: PaletteState,
        context: Vec<crate::view_model::palette::ContextEntry>,
        recent: Vec<String>,
        current: Option<String>,
        accounts: Vec<SwitchAccount>,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| {
            TextInput::new(
                "switcher",
                "Jump to a room, an action or a setting…",
                false,
                "",
                cx,
            )
            .bare("input", "")
        });
        input.update(cx, |input, _| input.set_capture_nav(true));
        cx.subscribe(&input, |this, _, _: &Changed, cx| {
            this.cursor = 0;
            this.scroll.scroll_to_item(0);
            cx.notify();
        })
        .detach();
        cx.subscribe(&input, |this, _, nav: &Nav, cx| match nav.0 {
            NavKey::Down => {
                this.cursor += 1;
                this.scroll.scroll_to_item(this.cursor_now(cx));
                cx.notify();
            }
            NavKey::Up => {
                this.cursor = this.cursor.saturating_sub(1);
                this.scroll.scroll_to_item(this.cursor_now(cx));
                cx.notify();
            }
            NavKey::Enter => this.choose(this.cursor_now(cx), cx),
            NavKey::Escape => this.dismiss(cx),
            NavKey::Tab => {}
        })
        .detach();
        Self {
            input,
            rooms,
            state,
            cursor: 0,
            focus_next: true,
            scroll: gpui::ScrollHandle::new(),
            context,
            recent,
            current,
            accounts,
            mode: Mode::Commands,
        }
    }

    fn entries(&self, cx: &gpui::App) -> Vec<Entry> {
        let needle = self.input.read(cx).value().to_lowercase();
        if self.mode == Mode::Accounts {
            let needle = needle.trim();
            return self
                .accounts
                .iter()
                .enumerate()
                .filter(|(_, account)| {
                    needle.is_empty()
                        || account.name.to_lowercase().contains(needle)
                        || account.user_id.to_lowercase().contains(needle)
                        || account.server.to_lowercase().contains(needle)
                })
                .map(|(index, _)| Entry::Account(index))
                .collect();
        }
        let mut list: Vec<Entry> = if needle.is_empty() {
            // The last rooms opened lead, then the usual list.
            let ids: Vec<&str> = self.rooms.iter().map(|room| room.id.as_str()).collect();
            crate::view_model::recent_rooms::palette_order(
                &ids,
                &self.recent,
                self.current.as_deref(),
                8,
            )
            .into_iter()
            .map(Entry::Room)
            .collect()
        } else {
            self.rooms
                .iter()
                .enumerate()
                .filter(|(_, room)| {
                    room.name.to_lowercase().contains(&needle)
                        || room.real_name.to_lowercase().contains(&needle)
                })
                .take(8)
                .map(|(index, _)| Entry::Room(index))
                .collect()
        };
        list.extend(
            crate::view_model::palette::search(
                crate::view_model::palette::actions(self.state),
                &needle,
            )
            .into_iter()
            .map(Entry::Action),
        );
        // What the room, server or call you are in offers (typed to find: they would crowd the list).
        if !needle.is_empty() {
            list.extend(
                self.context
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| {
                        e.label.to_lowercase().contains(&needle)
                            || crate::view_model::palette::fuzzy_score(
                                &needle,
                                &e.label.to_lowercase(),
                            )
                            .is_some()
                    })
                    .map(|(i, _)| Entry::Context(i)),
            );
        }
        // Settings, found by their name or the words they answer to.
        list.extend(find_settings(&needle, true).into_iter().map(Entry::Setting));
        list
    }

    fn cursor_now(&self, cx: &gpui::App) -> usize {
        self.cursor.min(self.entries(cx).len().saturating_sub(1))
    }

    /// Closes without choosing: the palette fades out first (#1029).
    fn dismiss(&mut self, cx: &mut Context<Self>) {
        let me = cx.entity();
        crate::motion::leave_app(cx, "switcher", move |cx| {
            me.update(cx, |_, cx| cx.emit(SwitcherEvent::Close));
        });
    }

    fn choose(&mut self, index: usize, cx: &mut Context<Self>) {
        match self.entries(cx).get(index) {
            Some(Entry::Room(room)) => {
                let id = self.rooms[*room].id.clone();
                cx.emit(SwitcherEvent::Room(id));
            }
            // "Switch account" turns the palette into the account list, still open.
            Some(Entry::Action(action)) if action.action == Action::SwitchAccount => {
                self.mode = Mode::Accounts;
                self.cursor = 0;
                self.input
                    .update(cx, |input, cx| input.set_value("", cx));
                self.scroll.scroll_to_item(0);
                cx.notify();
            }
            // With one account, the palette signs another one in instead.
            Some(Entry::Action(action)) if action.action == Action::AddAccount => {
                cx.emit(SwitcherEvent::AddAccount)
            }
            Some(Entry::Action(action)) => cx.emit(SwitcherEvent::Action(action.action)),
            Some(Entry::Account(at)) => {
                let key = self.accounts[*at].key.clone();
                cx.emit(SwitcherEvent::SwitchAccount(key));
            }
            Some(Entry::Context(at)) => {
                cx.emit(SwitcherEvent::Menu(self.context[*at].action.clone()))
            }
            Some(Entry::Setting(setting)) => cx.emit(SwitcherEvent::Setting(setting)),
            None => self.dismiss(cx),
        }
    }
}

/// What the switcher offers: the servers first (found by their name, opened as
/// their rail button does), then the rooms; not invites; each with its place.
/// (`scope_name` says where a room lives.)
pub fn rooms_for(
    rooms: &[RoomSummary],
    nicknames: &crate::view_model::nicknames::NickMap,
    scope_name: impl Fn(&RoomSummary) -> (String, Option<Arc<gpui::Image>>, Option<String>),
) -> Vec<SwitchRoom> {
    let mut list: Vec<SwitchRoom> = rooms
        .iter()
        .filter(|room| !room.invited)
        .map(|room| {
            let (kind, picture, letter_of) = scope_name(room);
            SwitchRoom {
                id: room.id.clone(),
                name: crate::streamer::room_title(nicknames, room),
                real_name: room.name.clone(),
                squircle: letter_of.is_some(),
                kind,
                picture,
                letter_of: letter_of.unwrap_or_else(|| room.name.clone()),
            }
        })
        .collect();
    // Servers lead (the sort keeps each group in the order given).
    let server = |item: &SwitchRoom| rooms.iter().any(|r| r.id == item.id && r.is_space);
    list.sort_by_key(|item| !server(item));
    list
}

impl Render for Switcher {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.focus_next) {
            self.input.read(cx).focus(window);
        }
        let viewport = window.viewport_size();
        let entries = self.entries(cx);
        let cursor = self.cursor.min(entries.len().saturating_sub(1));
        let mut list = div()
            .id("switcher-results")
            .flex()
            .flex_col()
            .p(px(6.0))
            .gap(px(0.0))
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll);
        for (index, entry) in entries.iter().enumerate() {
            let active = index == cursor;
            let (classes, text) = match entry {
                Entry::Room(room) => ("switcher-item", self.rooms[*room].name.clone()),
                Entry::Action(action) => ("switcher-item action", action.label.clone()),
                Entry::Context(at) => (
                    "switcher-item action context",
                    self.context[*at].label.clone(),
                ),
                Entry::Setting(setting) => ("switcher-item", setting.label.to_owned()),
                Entry::Account(at) => ("switcher-item account", self.accounts[*at].name.clone()),
            };
            let classes = if active {
                format!("{classes} active")
            } else {
                classes.to_owned()
            };
            let row = div()
                .id(("switch", index))
                .flex()
                .items_center()
                .px(px(10.0))
                .py(px(8.0))
                .rounded(px(theme::RADIUS_SM))
                .cursor_pointer()
                .when(active, |d| d.bg(rgba(theme::bg_selected())))
                .hover(|s| s.bg(rgba(theme::bg_selected())))
                .on_click(cx.listener(move |this, _, _, cx| this.choose(index, cx)));
            let row = match entry {
                Entry::Room(room) => {
                    let room = &self.rooms[*room];
                    row.child(avatar(
                        room.picture.clone(),
                        &room.letter_of,
                        24.0,
                        room.squircle.then_some(8.0),
                    ))
                    .child(
                        div()
                            .ml(px(8.0))
                            .child(room.name.clone())
                            .e2e("span", "name")
                            .text(room.name.clone()),
                    )
                    .child(
                        div()
                            .ml_auto()
                            .text_size(px(0.8 * theme::REM))
                            .text_color(rgb(theme::text_faint()))
                            .child(room.kind.clone())
                            .e2e("span", "kind")
                            .text(room.kind.clone()),
                    )
                }
                Entry::Setting(setting) => row
                    .child(icon(setting.page.glyph(), 16.0).text_color(rgb(theme::text_faint())))
                    .child(
                        div()
                            .ml(px(8.0))
                            .child(setting.label)
                            .e2e("span", "name")
                            .text(setting.label),
                    )
                    .child(
                        div()
                            .ml_auto()
                            .text_size(px(0.8 * theme::REM))
                            .text_color(rgb(theme::text_faint()))
                            .child(crate::view_model::i18n::tf(
                                "Settings · %{page}",
                                &[("page", &crate::view_model::i18n::t(setting.page.label()))],
                            ))
                            .e2e("span", "kind")
                            .text(crate::view_model::i18n::tf(
                                "Settings · %{page}",
                                &[("page", &crate::view_model::i18n::t(setting.page.label()))],
                            )),
                    ),
                Entry::Context(at) => row
                    .child(icon(self.context[*at].icon, 16.0).text_color(rgb(theme::text_faint())))
                    .child(
                        div()
                            .ml(px(8.0))
                            .child(self.context[*at].label.clone())
                            .e2e("span", "action-label")
                            .text(self.context[*at].label.clone()),
                    ),
                Entry::Action(action) => row
                    .child(icon(action.icon, 16.0).text_color(rgb(theme::text_faint())))
                    .child(
                        div()
                            .ml(px(8.0))
                            .child(action.label.clone())
                            .e2e("span", "action-label")
                            .text(action.label.clone()),
                    )
                    .child(
                        div().ml_auto().flex().gap(px(4.0)).children(
                            action
                                .keys
                                .iter()
                                .map(|key| crate::dialogs::key_cap(*key, None)),
                        ),
                    ),
                // One account listed under "Switch account": its picture, name
                // and server, the one signed in marked (#836).
                Entry::Account(at) => {
                    let account = &self.accounts[*at];
                    row.child(avatar(account.picture.clone(), &account.name, 24.0, None))
                        .child(
                            div()
                                .ml(px(8.0))
                                .min_w_0()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .truncate()
                                        .child(account.name.clone())
                                        .e2e("span", "account-name")
                                        .text(account.name.clone()),
                                )
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(0.8 * theme::REM))
                                        .text_color(rgb(theme::text_faint()))
                                        .child(account.server.clone())
                                        .e2e("span", "account-server")
                                        .text(account.server.clone()),
                                ),
                        )
                        .when(account.active, |d| {
                            d.child(
                                div()
                                    .ml_auto()
                                    .child(icon("check", 14.0).text_color(rgb(theme::text_muted()))),
                            )
                        })
                }
            };
            let key = match entry {
                Entry::Room(room) => Some(self.rooms[*room].id.to_string()),
                _ => None,
            };
            let item = row.e2e("li", &classes).text(text);
            list = list.child(match key {
                Some(key) => item.attr("data-key", key),
                None => item,
            });
        }
        if entries.is_empty() {
            list = list.child(
                crate::motion::fade_in(
                div()
                    .px(px(10.0))
                    .py(px(8.0))
                    .text_color(rgb(theme::text_muted()))
                    .child(t("Nothing matches")),
                "switcher-none-in",
                )
                    .e2e("li", "switcher-item muted")
                    .text(t("Nothing matches")),
            );
        }
        let panel = div()
            .w(px(520.0).min(viewport.width * 0.9))
            // As tall as its rows, up to 65% of the window; the list scrolls past that.
            .max_h(viewport.height * 0.65)
            .flex()
            .flex_col()
            .rounded(px(theme::RADIUS_XL))
            .bg(theme::solid_sidebar())
            .shadow(vec![BoxShadow {
                color: gpui::hsla(0.0, 0.0, 0.0, 0.6),
                offset: point(px(0.0), px(24.0)),
                blur_radius: px(64.0),
                spread_radius: px(0.0),
            }])
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .px(px(16.0))
                    .py(px(0.0))
                    .border_b_1()
                    .border_color(theme::fill_elevated())
                    .font_weight(FontWeight::NORMAL)
                    .child(self.input.clone()),
            )
            .child(
                list.e2e("ul", "switcher-results")
                    .scrollable(std::rc::Rc::new(crate::e2e::HandleProbe(
                        self.scroll.clone(),
                    ))),
            )
            .e2e("div", "switcher");
        crate::motion::fade_in_leaving(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .justify_center()
                .items_start()
                .pt(viewport.height * 0.15)
                .bg(rgba(0x0000008c))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| this.dismiss(cx)),
                )
                .child(panel),
            "switcher-in",
            "switcher",
        )
        .e2e("div", "overlay")
    }
}

impl crate::shell::Shell {
    /// The rooms the switcher offers, with where each lives.
    fn switch_rooms(&self) -> Vec<SwitchRoom> {
        rooms_for(&self.rooms, &self.nicknames, |room| {
            use crate::model::Scope;
            if room.is_space {
                return (
                    ts("Server").to_owned(),
                    self.picture(&room.avatar, 40),
                    Some(room.name.clone()),
                );
            }
            match crate::model::scope_for(&self.rooms, room) {
                // A server's channel shows the server's picture.
                Scope::Space(id) => {
                    let space = self.rooms.iter().find(|r| r.id == id);
                    (
                        space.map(|s| s.name.clone()).unwrap_or_default(),
                        space.and_then(|s| self.picture(&s.avatar, 40)),
                        space.map(|s| s.name.clone()),
                    )
                }
                Scope::Dms => (
                    ts("Direct message").to_owned(),
                    self.picture(&room.avatar, 32),
                    None,
                ),
                _ => (ts("Rooms").to_owned(), self.picture(&room.avatar, 32), None),
            }
        })
    }

    /// The accounts "Switch account" lists (#836): every account stored on
    /// this device with the name and picture it remembers for it.
    fn switch_accounts(&self) -> Vec<SwitchAccount> {
        let own = self
            .session
            .as_ref()
            .and_then(|s| s.user_id())
            .map(|id| id.to_string());
        self.accounts
            .iter()
            .map(|account| {
                let user_id = account.user_id.to_string();
                let name = crate::streamer::name(
                    user_id
                        .trim_start_matches('@')
                        .split(':')
                        .next()
                        .unwrap_or(user_id.as_str()),
                );
                let name = if name.trim().is_empty() {
                    crate::streamer::id(&user_id)
                } else {
                    name
                };
                SwitchAccount {
                    key: account.key.clone(),
                    user_id: crate::streamer::id(&user_id),
                    name,
                    // Without its scheme, as people say a server's name.
                    server: account
                        .homeserver
                        .trim_start_matches("https://")
                        .trim_start_matches("http://")
                        .trim_end_matches('/')
                        .to_owned(),
                    picture: crate::user_bar::looks::read(&user_id).picture,
                    active: account.active || own.as_deref() == Some(user_id.as_str()),
                }
            })
            .collect()
    }

    /// The room list changed under an open switcher.
    pub fn refresh_switcher(&mut self, cx: &mut Context<Self>) {
        if let Some(switcher) = self.switcher.clone() {
            let list = self.switch_rooms();
            switcher.update(cx, |switcher, cx| {
                switcher.rooms = list;
                cx.notify();
            });
        }
    }

    /// Ctrl+K: opens the switcher, or closes it.
    pub fn toggle_switcher(&mut self, cx: &mut Context<Self>) {
        // Ctrl+K while the palette is fading out opens it again; otherwise it closes it.
        let fading = crate::motion::leaving("switcher").is_some();
        if self.switcher.take().is_some() && !fading {
            cx.notify();
            return;
        }
        crate::motion::cancel("switcher");
        let list = self.switch_rooms();
        let accounts = self.switch_accounts();
        let state = self.palette_state();
        let context = self.palette_context(cx);
        let recent = self.recent_rooms.clone();
        let current = self.selected.as_ref().map(|room| room.to_string());
        let switcher = cx.new(|cx| Switcher::new(list, state, context, recent, current, accounts, cx));
        cx.subscribe(
            &switcher,
            |this: &mut Self, _, event: &SwitcherEvent, cx| {
                this.switcher = None;
                if !matches!(event, SwitcherEvent::Close) {
                    // A dialog the palette opens appears at once: the dim does not dip between them.
                    crate::motion::hand_off();
                }
                match event {
                    SwitcherEvent::Room(id) => {
                        // A server opens as its rail button does.
                        if this.rooms.iter().any(|r| &r.id == id && r.is_space) {
                            this.pick_scope(crate::model::Scope::Space(id.clone()), cx);
                        } else {
                            // Scope first, so the sidebar follows the room.
                            this.open_room_in_scope(id.clone(), cx);
                        }
                    }
                    SwitcherEvent::Action(action) => this.run_palette_action(*action, cx),
                    SwitcherEvent::SwitchAccount(key) => {
                        cx.emit(crate::shell::AccountEvent::Switch(key.clone()))
                    }
                    SwitcherEvent::AddAccount => cx.emit(crate::shell::AccountEvent::Add),
                    SwitcherEvent::Menu(action) => this.run_menu_action(
                        action.clone(),
                        crate::view_model::menu::MenuTarget::Other,
                        cx,
                    ),
                    SwitcherEvent::Setting(entry) => this.open_setting_entry(entry, cx),
                    SwitcherEvent::Close => {}
                }
                cx.notify();
            },
        )
        .detach();
        self.switcher = Some(switcher);
        cx.notify();
    }
}

impl crate::shell::Shell {
    /// What the palette's action labels depend on.
    fn palette_state(&self) -> PaletteState {
        PaletteState {
            in_call: self.calls.state.is_some(),
            muted: self.calls.voice.muted,
            deafened: self.calls.voice.deafened,
            streamer: crate::streamer::active(),
            light: crate::theme::current() == crate::view_model::settings::Theme::Light,
            no_window: false,
            background: crate::tray::hides_on_close(),
            accounts: self.accounts.len(),
        }
    }

    /// Runs an action chosen in the palette.
    fn run_palette_action(&mut self, action: Action, cx: &mut Context<Self>) {
        use crate::view_model::keys::SettingsFocus;
        match action {
            Action::CreateServer => self.open_room_dialog(
                crate::view_model::room_dialogs::RoomDialogKind::CreateSpace(None),
                cx,
            ),
            Action::Discover => {
                if self.discover.is_none() {
                    self.open_discover(cx);
                }
            }
            Action::Join => self.open_join_address(cx),
            Action::StartDm => {
                self.open_friends(cx);
                if let Some(page) = self.friends_page.clone() {
                    page.update(cx, |page, cx| page.focus_new_message(cx));
                }
            }
            // The switcher handles both itself; listing the accounts or signing
            // another one in is not an action of its own.
            Action::SwitchAccount => {}
            Action::AddAccount => cx.emit(crate::shell::AccountEvent::Add),
            Action::Settings => self.open_settings(SettingsFocus::None, cx),
            Action::SettingsPage(page) => {
                self.open_settings(SettingsFocus::None, cx);
                if let Some(settings) = self.settings.clone() {
                    settings.update(cx, |settings, cx| settings.show_page(page, cx));
                }
            }
            Action::ToggleTheme => {
                let next = if crate::theme::current() == crate::view_model::settings::Theme::Light {
                    crate::view_model::settings::Theme::Dark
                } else {
                    crate::view_model::settings::Theme::Light
                };
                self.choose_theme(next, cx);
            }
            Action::ToggleStreamer => self.toggle_streamer(cx),
            Action::ToggleMute => self.toggle_mute(cx),
            Action::ToggleDeafen => self.toggle_deafen(cx),
            Action::LeaveCall => self.hang_up(cx),
            Action::Shortcuts => self.dialog_open(crate::dialogs::Dialog::Help, cx),
            Action::Inbox => self.toggle_inbox(cx),
            Action::CheckForUpdates => self.check_for_updates(true, cx),
            Action::Acknowledgements => self.open_about(cx),
            Action::WhatsNew => {
                crate::patch_notes::ask();
                self.whats_new = true;
                cx.notify();
            }
            Action::CloseToBackground => crate::send_command(crate::Command::CloseToBackground),
            Action::Quit => crate::send_command(crate::Command::Quit),
            Action::Restart => crate::send_command(crate::Command::Restart),
        }
    }
}

impl crate::shell::Shell {
    /// Opens Settings on the page of one setting, flashing it.
    fn open_setting_entry(
        &mut self,
        entry: &'static crate::view_model::settings::SettingEntry,
        cx: &mut Context<Self>,
    ) {
        self.open_settings(crate::view_model::keys::SettingsFocus::None, cx);
        if let Some(settings) = self.settings.clone() {
            settings.update(cx, |settings, cx| settings.show_setting(entry, cx));
        }
    }
}

impl crate::shell::Shell {
    /// The right-click menu actions that apply to where you are: the open
    /// room's and its server's, from the same definitions the menus use.
    fn palette_context(&self, cx: &gpui::App) -> Vec<crate::view_model::palette::ContextEntry> {
        use crate::view_model::{
            calls::{call_card_items, call_menu},
            members::{MemberMenuInput, member_menu},
            palette::{contextual, contextual_call, contextual_dm},
            room_menu::{DmState, dm_menu, room_menu, space_menu},
        };
        let mut found = Vec::new();
        let room = self
            .selected
            .as_ref()
            .and_then(|id| self.rooms.iter().find(|r| &r.id == id));
        if let Some(room) = room.filter(|r| !r.is_dm) {
            found.extend(contextual(
                &room_menu(room, None),
                &format!("#{}", room.name),
            ));
        }
        // A DM: its Pin, Close, Mute and Mark as read, from the DM menu.
        if let Some(room) = room.filter(|r| r.is_dm)
            && let Some(user) = room.dm_user.clone()
        {
            let state = DmState {
                pinned: self.marks.is_pinned(room),
                ignored: self.marks.ignored.contains_key(user.as_str()),
                blocked: false,
                muted: self.marks.is_muted(room),
                friend: self.friends.contains(&user),
                invite_to: Vec::new(),
                name: room.name.clone(),
                user,
            };
            found.extend(contextual_dm(
                &dm_menu(room, &state),
                &format!("@{}", room.name),
            ));
        }
        if let crate::model::Scope::Space(id) = &self.scope
            && let Some(space) = self.rooms.iter().find(|r| &r.id == id)
        {
            let children = crate::model::rooms_in_scope(&self.rooms, &self.scope);
            let folders = self.prefs.folder_choices(id);
            let menu = space_menu(space, &children, self.prefs.hide_muted, &folders);
            found.extend(contextual(&menu, &space.name));
        }
        // The member whose profile is open: their member menu.
        if let (Some(card), Some(room)) = (self.card.as_ref(), room) {
            let user = card.read(cx).user.clone();
            let known = self
                .members
                .as_ref()
                .filter(|(id, _)| *id == room.id)
                .and_then(|(_, view)| view.read(cx).member(&user));
            let permissions = self
                .members
                .as_ref()
                .filter(|(id, _)| *id == room.id)
                .map(|(_, view)| view.read(cx).permissions())
                .unwrap_or_default();
            let name = self
                .nicknames
                .get(user.as_str())
                .cloned()
                .or_else(|| known.as_ref().map(|m| m.name.clone()))
                .unwrap_or_else(|| user.localpart().to_owned());
            let member = known.unwrap_or_else(|| morpheus_core::Member {
                user_id: user.clone(),
                name: name.clone(),
                avatar: None,
                role: morpheus_core::MemberRole::Member,
                power_level: 0,
                is_ignored: self.marks.ignored.contains_key(user.as_str()),
            });
            let own = self.session.as_ref().and_then(|s| s.user_id()).as_ref() == Some(&user);
            let menu = member_menu(&MemberMenuInput {
                room: &room.id,
                member: &member,
                permissions,
                own,
                friend: self.friends.contains(&user),
                invite_to: crate::view_model::room_menu::available_invite_targets(
                    &self.rooms,
                    Some(&room.id),
                    &[],
                ),
            });
            found.extend(contextual(&menu, &name));
        }
        // The voice channels of this list or server: join one by name (#314).
        let in_scope = crate::model::rooms_in_scope(&self.rooms, &self.scope);
        let in_call = self.calls.state.as_ref().map(|c| c.room_id.clone());
        found.extend(crate::view_model::palette::join_voice(
            &in_scope,
            self.selected.as_ref(),
            in_call.as_ref(),
        ));
        // The call you are in: share your screen, and each person's mute and Hide video.
        if let Some(call) = &self.calls.state {
            found.extend(contextual_call(&call_menu(call.screen), "call"));
            let own = self.session.as_ref().and_then(|s| s.user_id());
            let mut seen = Vec::new();
            for feed in call.video.iter().filter(|f| !f.screen) {
                if Some(&feed.user) == own.as_ref() || seen.contains(&feed.user) {
                    continue;
                }
                seen.push(feed.user.clone());
                let user = &feed.user;
                let items = call_card_items(
                    user,
                    "",
                    false,
                    false,
                    self.calls.user_volumes.get(user).copied().unwrap_or(1.0),
                    self.calls.muted_for_me.contains(user),
                    self.calls.hidden_video.contains(user),
                    false,
                );
                found.extend(contextual_call(&items, &crate::call_ui::shown(self, user)));
            }
        }
        found
    }
}
