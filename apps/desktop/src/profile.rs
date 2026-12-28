//! The profile card and the full profile (`crates/ui/src/components/profile.rs`):
//! opened by clicking a picture or name in the timeline, a member in the
//! list, or "Profile" in a menu. The card pops up beside the click with the
//! person's picture and name, their role in the open room, the servers you
//! share, a private note (saved as you write) and a box to message them;
//! its "…" opens a menu (the full profile, share, invite, block, report,
//! copy), and the shield opens the mod view.

use crate::view_model::i18n::t;
use crate::view_model::i18n::ts;
use std::{sync::Arc, time::Duration};

use gpui::{
    AnyElement, Context, Entity, EventEmitter, FocusHandle, FontWeight, Image, IntoElement,
    MouseButton, Pixels, Point, Render, Subscription, Window, anchored, deferred, div,
    linear_color_stop, linear_gradient, prelude::*, px, relative, rgb, rgba,
};
use morpheus_core::{
    MediaRef, MemberRole, OwnedRoomId, OwnedUserId, Profile, RoomSummary, Session,
};

use crate::crop_view::{Picked, crop_view, cropped_png, picked_from};
use crate::hover_underline::{as_wide_as_its_text, underline_on_hover};
use crate::{
    e2e::E2eExt as _,
    icons::icon,
    input::{Changed, Submit, TextInput},
    media::{self, Avatars, avatar},
    settings::button,
    theme,
    tooltip::TipExt as _,
    view_model::profile::{
        Area, CARD_W, card_max_height, mutual_heading, mutual_servers_label, place_card, role_tag,
        shared_servers,
    },
    view_model::room_dialogs::Note,
    view_model::verification::Kind,
};

/// What a profile tells the shell.
pub enum ProfileEvent {
    Closed,
    /// A mutual server picked on the full profile.
    OpenServer(OwnedRoomId),
    /// A message sent from the card: the direct message it went to.
    OpenDm(OwnedRoomId),
    /// The "…" button, where: the menu is the shell's.
    More(Point<Pixels>),
    /// The shield button: this person's mod view.
    ModView(OwnedUserId),
    /// "Manage account": the account's settings, where the server's account
    /// management page (OAuth/MAS) is linked (#808).
    ManageAccount,
    /// Your own name or picture changed here: what shows it reads it again.
    OwnProfileChanged,
    /// A name or Matrix ID was clicked: that text is to be copied.
    Copied(String),
}

impl EventEmitter<ProfileEvent> for ProfileCard {}

/// How long the note waits after the last key before it is saved.
const NOTE_QUIET: Duration = Duration::from_millis(700);

pub struct ProfileCard {
    session: Option<Session>,
    pub user: OwnedUserId,
    own: bool,
    /// Where it was opened (the click), if any.
    at: Option<Point<Pixels>>,
    /// The full-page profile instead of the card.
    full: bool,
    profile: Option<Profile>,
    /// Your nickname for them, shown over their name.
    pub nickname: Option<String>,
    /// Whether a room was open where it was opened (the mod view needs one).
    in_room: bool,
    /// The room it was opened in: a picture gone from the profile falls back
    /// to the one of their member event there.
    room: Option<OwnedRoomId>,
    /// "Report user profile": the inline form, its reason and answer.
    reporting: bool,
    report_reason: Entity<TextInput>,
    report_note: Option<Note>,
    report_busy: bool,
    /// As seen where it was opened from, until the profile arrives.
    seen: Option<(String, Option<MediaRef>)>,
    role: Option<MemberRole>,
    /// Whether the role (and the rest fetched with it) has arrived.
    loaded: bool,
    blocked: bool,
    mutual: Vec<OwnedRoomId>,
    /// Joined servers, for the names of the ones you share.
    servers: Vec<RoomSummary>,
    note: Entity<TextInput>,
    note_saved: bool,
    /// Counts edits, so only the last one's timer saves.
    note_edits: u64,
    note_dirty: bool,
    /// Your own profile: the display name being changed in place, the picture
    /// picked for the avatar, and the call in flight (#808).
    editing_name: bool,
    name_input: Entity<TextInput>,
    picked: Option<Picked>,
    profile_busy: bool,
    profile_note: Option<Note>,
    message: Entity<TextInput>,
    images: Avatars,
    focus: FocusHandle,
    take_focus: bool,
    _subscriptions: Vec<Subscription>,
}

impl ProfileCard {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        session: Option<Session>,
        user: OwnedUserId,
        open_in: Option<OwnedRoomId>,
        at: Option<Point<Pixels>>,
        seen: Option<(String, Option<MediaRef>)>,
        servers: Vec<RoomSummary>,
        cx: &mut Context<Self>,
    ) -> Self {
        let own = session.as_ref().and_then(|s| s.user_id()).as_ref() == Some(&user);
        let name = seen
            .as_ref()
            .map_or_else(|| user.localpart().to_owned(), |(n, _)| n.clone());
        let note = cx.new(|cx| {
            TextInput::new("note", "Only you can see this", false, "", cx)
                .multiline(3)
                .bare("textarea", "note")
        });
        let message = cx.new(|cx| {
            TextInput::new(
                "message",
                &crate::view_model::i18n::tf(
                    "Message @%{name}",
                    &[("name", &crate::streamer::name(&name))],
                ),
                false,
                "",
                cx,
            )
            .bare("input", "card-message")
        });
        let report_reason =
            cx.new(|cx| TextInput::new("reason", "What is wrong?", false, "", cx).framed());
        let name_input = cx.new(|cx| {
            TextInput::new(
                "displayname",
                &crate::view_model::i18n::t("Display name"),
                false,
                "",
                cx,
            )
            .framed()
        });
        let subscriptions = vec![
            cx.subscribe(&report_reason, |this, _, _: &Submit, cx| {
                this.send_report(cx)
            }),
            cx.subscribe(&name_input, |this, _, _: &Submit, cx| this.save_name(cx)),
            cx.subscribe(&note, |this, _, _: &Changed, cx| this.note_changed(cx)),
            cx.subscribe(&message, |this, _, _: &Submit, cx| this.send_message(cx)),
        ];
        let mut this = Self {
            session: session.clone(),
            user: user.clone(),
            own,
            at,
            full: false,
            profile: None,
            seen,
            nickname: None,
            in_room: open_in.is_some(),
            room: open_in.clone(),
            reporting: false,
            report_reason,
            report_note: None,
            report_busy: false,
            role: None,
            loaded: false,
            blocked: false,
            mutual: Vec::new(),
            servers,
            note,
            note_saved: false,
            note_edits: 0,
            note_dirty: false,
            editing_name: false,
            name_input,
            picked: None,
            profile_busy: false,
            profile_note: None,
            message,
            images: Avatars::default(),
            focus: cx.focus_handle(),
            take_focus: true,
            _subscriptions: subscriptions,
        };
        if let Some(session) = session {
            let profile = session.profile(user.clone());
            let mutual = session.mutual_spaces(user.clone());
            let note = session.note(user.clone());
            let blocked = session.is_blocked(user.clone());
            let role = open_in.map(|room| session.member_role(room, user.clone()));
            let user = user.clone();
            cx.spawn(async move |this, cx| {
                // Test builds can hold the fetch back, to look at the first frames.
                if std::env::var_os("MORPHEUS_E2E_PORT").is_some()
                    && let Some(ms) = std::env::var("MORPHEUS_E2E_CARD_DELAY_MS")
                        .ok()
                        .and_then(|v| v.parse().ok())
                {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(ms))
                        .await;
                }
                let profile = profile.await.ok();
                let mutual = mutual.await.unwrap_or_default();
                let stored = note.await.unwrap_or_default();
                let blocked = blocked.await.unwrap_or(false);
                let role = match role {
                    Some(role) => role.await.ok().flatten(),
                    None => None,
                };
                this.update(cx, |this, cx| {
                    this.profile = profile;
                    this.mutual = mutual;
                    this.blocked = blocked;
                    this.role = role;
                    this.loaded = true;
                    // A late fetch must not put the old note over what was typed.
                    if !this.note_dirty {
                        this.note
                            .update(cx, |input, cx| input.set_value(&stored, cx));
                        this.note_dirty = false;
                    }
                    cx.notify();
                })
                .ok();
                // A lookup that found nothing may have asked too early (the
                // account is still syncing, or the server was slow): look
                // again a few times before the count stays at none.
                for wait in [1500u64, 3000, 6000] {
                    let missing = this
                        .update(cx, |this, _| {
                            this.mutual.is_empty()
                                && this.servers.iter().any(|s| s.is_space && !s.invited)
                        })
                        .unwrap_or(false);
                    if !missing {
                        break;
                    }
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(wait))
                        .await;
                    let Some(found) = this
                        .update(cx, |this, _| this.session.clone())
                        .ok()
                        .flatten()
                        .map(|s| s.mutual_spaces(user.clone()))
                    else {
                        break;
                    };
                    if let Ok(found) = found.await
                        && !found.is_empty()
                    {
                        this.update(cx, |this, cx| {
                            this.mutual = found;
                            cx.notify();
                        })
                        .ok();
                    }
                }
            })
            .detach();
        }
        this.take_focus = true;
        this
    }

    /// The joined servers changed (the room list is still arriving): the
    /// card names the ones you share from the new list, and looks for the
    /// shared ones again when a server it did not know turned up.
    pub fn set_servers(&mut self, servers: Vec<RoomSummary>, cx: &mut Context<Self>) {
        let ids = |list: &[RoomSummary]| -> Vec<OwnedRoomId> {
            list.iter().map(|s| s.id.clone()).collect()
        };
        let grew = ids(&servers)
            .iter()
            .any(|id| !ids(&self.servers).contains(id));
        if servers == self.servers {
            return;
        }
        self.servers = servers;
        cx.notify();
        if !grew || !self.loaded {
            return;
        }
        let Some(session) = self.session.clone() else {
            return;
        };
        let mutual = session.mutual_spaces(self.user.clone());
        cx.spawn(async move |this, cx| {
            if let Ok(mutual) = mutual.await {
                this.update(cx, |this, cx| {
                    this.mutual = mutual;
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    /// The full-page profile of the same person.
    pub fn show_full(&mut self, cx: &mut Context<Self>) {
        self.full = true;
        self.take_focus = true;
        cx.notify();
    }

    /// Whether you blocked them, read again (the menu changed it).
    pub fn refresh_blocked(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        let blocked = session.is_blocked(self.user.clone());
        cx.spawn(async move |this, cx| {
            if let Ok(blocked) = blocked.await {
                this.update(cx, |this, cx| {
                    this.blocked = blocked;
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    pub fn is_blocked(&self) -> bool {
        self.blocked
    }

    pub fn mutual(&self) -> &[OwnedRoomId] {
        &self.mutual
    }

    /// "Report user profile": shows the form.
    pub fn start_report(&mut self, cx: &mut Context<Self>) {
        self.reporting = true;
        self.report_note = None;
        cx.notify();
    }

    fn send_report(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        if self.report_busy {
            return;
        }
        self.report_busy = true;
        let reporting = session.report_user(
            self.user.clone(),
            self.report_reason.read(cx).value().to_owned(),
        );
        cx.spawn(async move |this, cx| {
            let result = reporting.await;
            this.update(cx, |this, cx| {
                this.report_busy = false;
                this.report_note = Some(match result {
                    Ok(()) => Note::ok(ts("Reported to the server admins.")),
                    Err(err) => Note::error(err.to_string()),
                });
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub fn is_own(&self) -> bool {
        self.own
    }

    /// The person's name as known now.
    pub fn name(&self) -> String {
        if let Some(nickname) = &self.nickname {
            return nickname.clone();
        }
        match (&self.profile, &self.seen) {
            (Some(p), _) => p.name.clone(),
            (None, Some((name, _))) => name.clone(),
            (None, None) => self.user.localpart().to_owned(),
        }
    }

    fn picture_media(&self) -> Option<MediaRef> {
        match (&self.profile, &self.seen) {
            (Some(p), _) => p.avatar.clone(),
            (None, Some((_, avatar))) => avatar.clone(),
            (None, None) => None,
        }
    }

    fn picture(&mut self, size: u32, cx: &mut Context<Self>) -> Option<Arc<Image>> {
        let media = self.picture_media()?;
        if let Some(image) = self.images.get(&media, size) {
            return Some(image);
        }
        let session = self.session.clone()?;
        if self.images.begin(&media, size) {
            let fetching = media::fetch_picture(
                &session,
                Some((self.user.clone(), self.room.clone())),
                &media,
                size,
                size,
            );
            let fetched_media = media.clone();
            cx.spawn(async move |this, cx| {
                let image = media::fetched(cx, fetching, (size, size), true).await;
                this.update(cx, |this, cx| {
                    this.images.finish(&fetched_media, size, image);
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
        // The copy already on screen (the member row's) stands in meanwhile.
        self.images.get_or_stand_in(&media, size)
    }

    /// The note changed: saved once the writing pauses.
    fn note_changed(&mut self, cx: &mut Context<Self>) {
        self.note_dirty = true;
        self.note_saved = false;
        self.note_edits += 1;
        let edit = self.note_edits;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(NOTE_QUIET).await;
            this.update(cx, |this, cx| {
                if this.note_edits == edit {
                    this.save_note(cx);
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Saves the note if it changed.
    pub fn save_note(&mut self, cx: &mut Context<Self>) {
        if !self.note_dirty {
            return;
        }
        self.note_dirty = false;
        let Some(session) = self.session.clone() else {
            return;
        };
        let saving = session.set_note(self.user.clone(), self.note.read(cx).value().to_owned());
        cx.spawn(async move |this, cx| {
            let saved = saving.await.is_ok();
            this.update(cx, |this, cx| {
                this.note_saved = saved;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Enter in the message box: it goes to the DM with them, which opens.
    fn send_message(&mut self, cx: &mut Context<Self>) {
        let body = self.message.read(cx).value().trim().to_owned();
        let Some(session) = self.session.clone() else {
            return;
        };
        if body.is_empty() {
            return;
        }
        let user = self.user.clone();
        cx.spawn(async move |this, cx| {
            let Ok(dm) = session.dm_with(user).await else {
                return;
            };
            if let Ok(opened) = session.timeline(dm.clone()).await {
                opened.handle.send_text(body).await.ok();
            }
            this.update(cx, |_, cx| cx.emit(ProfileEvent::OpenDm(dm)))
                .ok();
        })
        .detach();
    }

    /// Escape, whoever has the focus: the card (or the full profile) closes, as its own X does.
    pub fn escape(&mut self, cx: &mut Context<Self>) {
        // Your own profile's name edit or picture crop closes first, as the
        // topmost thing open; a second Escape closes the profile (#808).
        if self.editing_name {
            self.cancel_name_edit(cx);
            return;
        }
        if self.picked.is_some() {
            self.picked = None;
            cx.notify();
            return;
        }
        self.close(cx);
    }

    /// Starts editing your display name in place.
    pub fn start_name_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.own || self.profile_busy {
            return;
        }
        let name = self.name();
        self.editing_name = true;
        self.name_input.update(cx, |input, cx| {
            input.set_value(&name, cx);
            input.focus(window);
        });
        cx.notify();
    }

    /// Leaves the name as it was.
    pub fn cancel_name_edit(&mut self, cx: &mut Context<Self>) {
        self.editing_name = false;
        let name = self.name();
        self.name_input
            .update(cx, |input, cx| input.set_value(&name, cx));
        cx.notify();
    }

    /// Enter or Save under the name: it becomes your display name everywhere.
    fn save_name(&mut self, cx: &mut Context<Self>) {
        if !self.own || !self.editing_name || self.profile_busy {
            return;
        }
        let Some(session) = self.session.clone() else {
            return;
        };
        let name = self.name_input.read(cx).value().trim().to_owned();
        self.editing_name = false;
        self.profile_busy = true;
        self.profile_note = None;
        let saving = session.set_display_name(name.clone());
        cx.spawn(async move |this, cx| {
            let result = saving.await;
            this.update(cx, |this, cx| {
                this.profile_busy = false;
                match result {
                    Ok(()) => {
                        if let Some(profile) = &mut this.profile {
                            profile.name = name.clone();
                        } else {
                            let avatar = this.seen.as_ref().and_then(|(_, a)| a.clone());
                            this.seen = Some((name.clone(), avatar));
                        }
                        this.profile_note = Some(Note::ok(ts("Saved.")));
                        this.reload_profile(cx);
                        cx.emit(ProfileEvent::OwnProfileChanged);
                    }
                    Err(err) => this.profile_note = Some(Note::error(err.to_string())),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Picks the file for your new picture: the system's picker, or in tests
    /// the file `MORPHEUS_E2E_PICK` names (they cannot drive the dialog).
    fn pick_picture(&mut self, cx: &mut Context<Self>) {
        if !self.own || self.profile_busy {
            return;
        }
        #[cfg(feature = "e2e")]
        if let Ok(path) = std::env::var("MORPHEUS_E2E_PICK") {
            self.picture_picked(std::path::PathBuf::from(path), cx);
            return;
        }
        let picking = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(ts("Choose a picture").into()),
            filters: crate::view_model::room_dialogs::picture_filters(),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picking.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            this.update(cx, |this, cx| this.picture_picked(path, cx))
                .ok();
        })
        .detach();
    }

    /// Shows the picked file as a preview; nothing changes until "Set as avatar".
    fn picture_picked(&mut self, path: std::path::PathBuf, cx: &mut Context<Self>) {
        match std::fs::read(&path).ok().and_then(picked_from) {
            Some(picked) => {
                self.picked = Some(picked);
                self.profile_note = None;
            }
            None => {
                self.picked = None;
                self.profile_note = Some(Note::error(t(
                    "That file is not a picture Morpheus can show.",
                )));
            }
        }
        cx.notify();
    }

    /// "Set as avatar": cuts the picked picture to a circle's square and uploads it.
    fn set_picture(&mut self, cx: &mut Context<Self>) {
        if !self.own || self.profile_busy {
            return;
        }
        let Some(session) = self.session.clone() else {
            return;
        };
        let Some(picked) = self.picked.take() else {
            return;
        };
        let rect = picked.crop.source_rect();
        let bytes = picked.image.bytes.clone();
        let cut = cx.background_spawn(async move {
            cropped_png(&bytes, rect, crate::view_model::crop::OUTPUT_SIDE)
        });
        self.profile_busy = true;
        self.profile_note = None;
        cx.spawn(async move |this, cx| {
            let result = async {
                let png = cut.await?;
                let path = std::env::temp_dir().join(format!(
                    "morpheus-avatar-{}-{}.png",
                    std::process::id(),
                    rect.x ^ rect.y
                ));
                std::fs::write(&path, png).map_err(|err| err.to_string())?;
                let done = session.set_avatar(path.clone()).await;
                let _ = std::fs::remove_file(&path);
                done.map_err(|err| err.to_string())
            }
            .await;
            this.update(cx, |this, cx| {
                this.profile_busy = false;
                match result {
                    Ok(()) => {
                        this.profile_note = Some(Note::ok(ts("Picture updated.")));
                        this.reload_profile(cx);
                        cx.emit(ProfileEvent::OwnProfileChanged);
                    }
                    Err(err) => this.profile_note = Some(Note::error(err)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Removes your picture: your name's letter shows everywhere again.
    fn remove_picture(&mut self, cx: &mut Context<Self>) {
        if !self.own || self.profile_busy {
            return;
        }
        let Some(session) = self.session.clone() else {
            return;
        };
        self.picked = None;
        self.profile_busy = true;
        self.profile_note = None;
        let removing = session.remove_avatar();
        cx.spawn(async move |this, cx| {
            let result = removing.await;
            this.update(cx, |this, cx| {
                this.profile_busy = false;
                match result {
                    Ok(()) => {
                        this.profile_note = Some(Note::ok(ts("Picture removed.")));
                        this.reload_profile(cx);
                        cx.emit(ProfileEvent::OwnProfileChanged);
                    }
                    Err(err) => this.profile_note = Some(Note::error(err.to_string())),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Reads your profile again after a change, so this profile shows it at once.
    fn reload_profile(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        let profile = session.profile(self.user.clone());
        cx.spawn(async move |this, cx| {
            if let Ok(profile) = profile.await {
                this.update(cx, |this, cx| {
                    this.profile = Some(profile);
                    this.loaded = true;
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.save_note(cx);
        cx.emit(ProfileEvent::Closed);
    }
}

fn tag(text: &str, warn: bool) -> AnyElement {
    crate::motion::fade_in(
        div()
        .px(px(8.0))
        .py(px(1.0))
        .rounded(px(10.0))
        .bg(if warn {
            rgba(theme::alpha(theme::warn(), 0x26))
        } else {
            rgba(theme::bg_elevated() << 8 | 0xff)
        })
        .text_size(px(0.7 * theme::REM))
        .font_weight(FontWeight::BOLD)
        .child(text.to_uppercase()),
        gpui::SharedString::from(format!("tag-in-{text}")),
    )
        .e2e("span", if warn { "tag warn" } else { "tag" })
        .text(text)
        .into_any_element()
}

impl Render for ProfileCard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.take_focus) {
            window.focus(&self.focus);
        }
        if self.full {
            return self.render_full(window, cx);
        }
        let name = crate::streamer::name(&self.name());
        let picture = self.picture(144, cx);
        let size = window.viewport_size();
        let app = Area {
            x: 0.0,
            y: 0.0,
            w: f32::from(size.width),
            h: f32::from(size.height),
        };
        let (x, y) = place_card(
            self.at.map(|p| (f32::from(p.x), f32::from(p.y))),
            (CARD_W, 0.0),
            app,
        );

        let tint = picture
            .as_ref()
            .and_then(|image| media::card_color_of(image));
        let banner = div()
            .relative()
            .h(px(64.0))
            .rounded_tl(px(theme::inner_radius(theme::RADIUS_XL, 1.0)))
            .rounded_tr(px(theme::inner_radius(theme::RADIUS_XL, 1.0)))
            .w_full()
            .flex_none()
            // The gradient is always there; the picture's tint fades in over it when the picture arrives (#1029).
            .bg(linear_gradient(
                135.0,
                linear_color_stop(rgb(theme::accent_strong()), 0.0),
                linear_color_stop(rgb(theme::banner_end()), 1.0),
            ))
            .when_some(tint, |d, color| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded_tl(px(theme::inner_radius(theme::RADIUS_XL, 1.0)))
                        .rounded_tr(px(theme::inner_radius(theme::RADIUS_XL, 1.0)))
                        .bg(rgb(color))
                        .opacity(crate::motion::arrived(&format!("banner-tint-{}", self.user))),
                )
            })
            .child(
                div()
                    .absolute()
                    .top(px(8.0))
                    .right(px(8.0))
                    .flex()
                    .gap(px(4.0))
                    .children((!self.own && self.in_room).then(|| {
                        let user = self.user.clone();
                        div()
                            .id("card-mod-view")
                            .size(px(28.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(theme::RADIUS_SM))
                            .bg(rgba(0x00000059))
                            .hover(|s| s.bg(rgba(0x0000008c)))
                            .cursor_pointer()
                            .child(icon("shield-check", 16.0).text_color(rgb(theme::OVERLAY_TEXT)))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.emit(ProfileEvent::ModView(user.clone()))
                            }))
                            .e2e("button", "ghost card-button card-mod-view")
                            .attr("title", "Mod view")
                    }))
                    .child(
                        div()
                            .id("card-more")
                            .size(px(28.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(theme::RADIUS_SM))
                            .bg(rgba(0x00000059))
                            .hover(|s| s.bg(rgba(0x0000008c)))
                            .cursor_pointer()
                            .child(icon("ellipsis", 16.0).text_color(rgb(theme::OVERLAY_TEXT)))
                            .on_click(cx.listener(|_, event: &gpui::ClickEvent, _, cx| {
                                cx.emit(ProfileEvent::More(event.position()))
                            }))
                            .e2e("button", "ghost card-button more")
                            .attr("title", "More"),
                    )
                    .e2e("div", "card-actions"),
            )
            .e2e("div", "profile-banner")
            .attr(
                "data-bg",
                tint.map(|c| format!("{c:06x}")).unwrap_or_default(),
            );

        let mut body = div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(6.0))
            .px(px(16.0))
            .pb(px(16.0))
            .child(
                div()
                    .id("card-avatar")
                    .mt(px(-36.0))
                    .rounded_full()
                    .border_4()
                    .border_color(theme::solid_sidebar())
                    .cursor_pointer()
                    .child(avatar(picture, &name, 72.0, None))
                    .on_click(cx.listener(|this, _, _, cx| this.show_full(cx)))
                    .e2e("button", "card-avatar")
                    .attr("title", "View full profile"),
            )
            .child({
                let copy_name = name.clone();
                underline_on_hover(
                    as_wide_as_its_text(
                        div()
                            .id("card-profile-name")
                            .text_size(px(1.25 * theme::REM))
                            .font_weight(FontWeight::BOLD)
                            .mt(px(8.0))
                            .child(name.clone())
                            .cursor_pointer()
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.emit(ProfileEvent::Copied(copy_name.clone()))
                            })),
                    ),
                    "card-profile-name",
                    theme::text_muted(),
                    2.0,
                )
                .e2e("h2", "profile-name")
                .attr("cursor", "pointer")
                .text(name.clone())
            })
            .child(
                underline_on_hover(
                    as_wide_as_its_text(
                        div()
                            .text_size(px(0.85 * theme::REM))
                            .text_color(rgb(theme::text_muted()))
                            .child(crate::streamer::id(self.user.as_str()))
                            .id("profile-id")
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                cx.emit(ProfileEvent::Copied(this.user.to_string()))
                            })),
                    ),
                    "card-profile-id",
                    theme::text_muted(),
                    2.0,
                )
                .e2e("p", "profile-id muted")
                .attr("title", "Copy Matrix ID")
                .text(crate::streamer::id(self.user.as_str())),
            );
        if let Some(status) = self.profile.as_ref().and_then(|p| p.status.as_deref().map(|s| crate::view_model::game::plain(s).to_owned())) {
            body = body.child(
                crate::motion::fade_in(
                    div().child(status.clone()),
                    gpui::SharedString::from(format!("profile-status-in-{}", self.user)),
                )
                                        .e2e("p", "profile-status")
                    .text(status),
            );
        } else if self.session.is_some() && !self.loaded {
            // Until the profile arrives, a line-sized skeleton holds the status's place.
            body = body.child(
                skeleton(120.0, theme::REM * theme::LINE_HEIGHT)
                    .e2e("p", "profile-status skeleton"),
            );
        } else if self.session.is_some() {
            // Someone with no status keeps the line's place, so the card is the
            // same height as it was while loading.
            body = body.child(div().h(px(theme::REM * theme::LINE_HEIGHT)));
        }
        // The row is always as tall as a tag, so the role arriving late (or
        // never) moves nothing; a pill-shaped skeleton holds its place.
        let tag_h = 0.7 * theme::REM * theme::LINE_HEIGHT + 2.0;
        let mut tags = div().flex().flex_wrap().gap(px(6.0)).min_h(px(tag_h));
        if self.own {
            tags = tags.child(tag(ts("This is you"), false));
        }
        if self.blocked {
            tags = tags.child(tag(ts("Blocked"), true));
        }
        if let Some(role) = self.role {
            tags = tags.child(tag(role_tag(role), false));
        } else if self.in_room && !self.loaded {
            tags = tags.child(
                div()
                    .w(px(48.0))
                    .h(px(tag_h))
                    .rounded(px(10.0))
                    .bg(rgba(theme::bg_elevated() << 8 | 0xff))
                    .e2e("span", "tag skeleton"),
            );
        }
        body = body.child(tags.e2e("div", "card-tags"));
        if !self.own && self.session.is_some() && !self.loaded {
            // The count is not known yet: a skeleton the size of the line, not "0".
            body = body.child(
                skeleton(130.0, 0.85 * theme::REM * theme::LINE_HEIGHT)
                    .mt(px(8.0))
                    .e2e("button", "mutual-servers skeleton"),
            );
        } else if !self.own {
            let count = shared_servers(&self.servers, &self.mutual).len();
            let label = mutual_servers_label(count);
            body = body.child(
                crate::motion::fade_in(underline_on_hover(
                    div()
                        .id("card-mutual")
                        .mt(px(8.0))
                        .text_size(px(0.85 * theme::REM))
                        .text_color(rgb(theme::accent()))
                        .cursor_pointer()
                        .child(label.clone())
                        .on_click(cx.listener(|this, _, _, cx| this.show_full(cx))),
                    "card-mutual-servers",
                    theme::accent(),
                    2.0,
                ),
                    gpui::SharedString::from(format!("card-mutual-in-{}", self.user)),
                )
                .e2e("button", "mutual-servers")
                .attr("title", "View full profile")
                .text(label),
            );
        }
        let mut note = div()
            .w_full()
            .mt(px(10.0))
            .pt(px(10.0))
            .border_t_1()
            .border_color(theme::fill_elevated())
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .text_size(px(0.7 * theme::REM))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(theme::text_faint()))
                    .child(t("NOTE"))
                    .e2e("h4", "")
                    .text(t("Note")),
            )
            .child(
                div()
                    .w_full()
                    .px(px(10.0))
                    .rounded(px(theme::RADIUS))
                    .border_1()
                    .border_color(theme::fill_elevated())
                    .bg(theme::fill_input())
                    .text_size(px(0.9 * theme::REM))
                    .text_color(rgb(theme::text()))
                    .child(self.note.clone()),
            );
        if self.note_saved {
            note = note.child(
                crate::motion::fade_in(
                    div()
                    .text_size(px(0.75 * theme::REM))
                    .text_color(rgb(theme::text_muted()))
                    .child(t("Saved")),
                    "note-saved-in",
                )
                    .e2e("span", "muted note-saved")
                    .text(t("Saved")),
            );
        }
        body = body.child(note.e2e("section", "card-section"));
        if !self.own {
            body = body.child(
                div()
                    .w_full()
                    .mt(px(12.0))
                    .px(px(12.0))
                    .rounded(px(theme::RADIUS))
                    .bg(theme::fill_elevated())
                    .text_color(rgb(theme::text()))
                    .child(self.message.clone()),
            );
        }

        let card = div()
            .id("profile-card")
            .track_focus(&self.focus)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .occlude()
            .w(px(CARD_W))
            .max_h(px(card_max_height(app)))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .rounded(px(theme::RADIUS_XL))
            .bg(theme::solid_sidebar())
            .border_1()
            .border_color(rgba(theme::edge()))
            .shadow_lg()
            .text_color(rgb(theme::text()))
            .line_height(relative(theme::LINE_HEIGHT))
            .child(banner)
            .child(body)
            .children(self.reporting.then(|| self.report_form(cx)));
        let card = crate::motion::rise_in(card, "profile-card-in")
            .e2e("div", "profile-card")
            .focusable(&self.focus);
        let layer = div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.close(cx)),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| this.close(cx)),
            )
            .child(
                anchored()
                    .position(gpui::point(px(x), px(y)))
                    .snap_to_window_with_margin(px(8.0))
                    .child(card),
            )
            .e2e("div", "overlay panel-overlay card-overlay");
        deferred(layer).with_priority(25).into_any_element()
    }
}

impl ProfileCard {
    /// Your own profile's controls on the full profile (#808): change the
    /// name and picture in place, and open the account's settings. Other
    /// people's profiles show none of it.
    fn own_controls(&self, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.profile_busy;
        let mut col = div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .w_full()
            .mt(px(8.0));
        if let Some(picked) = &self.picked {
            let crop = crop_view(
                picked,
                |this: &mut ProfileCard| this.picked.as_mut(),
                cx,
            );
            let set = button("set-picture", "Set as avatar", Kind::Primary, "primary set-picture")
                .when(busy, |d| d.opacity(0.5))
                .child(icon("check", 14.0))
                .child(t("Set as avatar"))
                .on_click(cx.listener(|this, _, _, cx| this.set_picture(cx)))
                .e2e("button", "primary set-picture")
                .text(t("Set as avatar"));
            let cancel = button(
                "cancel-picture",
                "Cancel",
                Kind::Secondary,
                "secondary cancel-picture",
            )
            .child(icon("x", 14.0).text_color(rgb(theme::text())))
            .child(t("Cancel"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.picked = None;
                cx.notify();
            }))
            .e2e("button", "secondary cancel-picture")
            .text(t("Cancel"));
            col = col.child(crate::motion::fade_in(
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(12.0))
                    .child(crop)
                    .child(div().flex().items_center().gap(px(8.0)).child(set).child(cancel)),
                "picked-controls-in",
            ));
        } else {
            let change = button(
                "change-picture",
                "Change picture",
                Kind::Secondary,
                "secondary change-picture",
            )
            .when(busy, |d| d.opacity(0.5))
            .child(icon("pencil", 14.0).text_color(rgb(theme::text())))
            .child(t("Change picture"))
            .on_click(cx.listener(|this, _, _, cx| this.pick_picture(cx)))
            .e2e("button", "secondary change-picture")
            .text(t("Change picture"));
            let mut row = div().flex().items_center().gap(px(10.0)).child(change);
            if self.picture_media().is_some() {
                row = row.child(
                    crate::motion::fade_in(
                    div()
                        .id("remove-picture")
                        .cursor_pointer()
                        .text_size(px(0.85 * theme::REM))
                        .text_color(rgb(theme::text_muted()))
                        .hover(|s| s.text_color(rgb(theme::danger())).underline())
                        .child(t("Remove picture"))
                        .on_click(cx.listener(|this, _, _, cx| this.remove_picture(cx))),
                    "remove-picture-in",
                    )
                        .e2e("button", "remove-picture")
                        .text(t("Remove picture")),
                );
            }
            col = col.child(crate::motion::fade_in(row, "picture-row-in"));
        }
        let manage_tip = t(
            "Opens your account settings to change your password, email, and authentication.",
        );
        col = col.child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    button(
                        "manage-account",
                        "Manage account",
                        Kind::Secondary,
                        "secondary manage-account",
                    )
                    .flex_none()
                    .child(icon("link", 16.0).text_color(rgb(theme::text())))
                    .child(t("Manage account"))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(ProfileEvent::ManageAccount)))
                    .e2e("button", "secondary manage-account")
                    .text(t("Manage account")),
                )
                .child(
                    div()
                        .id("manage-account-tip")
                        .flex()
                        .items_center()
                        .cursor_default()
                        .child(icon("info", 14.0).text_color(rgb(theme::text_muted())))
                        .tip(manage_tip.clone())
                        .e2e("span", "info-icon")
                        .attr("title", manage_tip),
                ),
        );
        if let Some(note) = &self.profile_note {
            let (text, colour, class) = match note {
                Note::Ok(text) => (text.clone(), theme::ok(), "ok"),
                Note::Error(text) => (text.clone(), theme::danger(), "error"),
            };
            col = col.child(
                crate::motion::fade_in(
                    div()
                    .text_size(px(0.85 * theme::REM))
                    .text_color(rgb(colour))
                    .child(text.clone()),
                    "profile-note-in",
                )
                    .e2e("p", class)
                    .text(text),
            );
        }
        col.e2e("div", "own-profile-edit").into_any_element()
    }

    /// The inline form under the card: why you report them.
    fn report_form(&self, cx: &mut Context<Self>) -> AnyElement {
        let note = self.report_note.as_ref().map(|note| match note {
            Note::Ok(text) => crate::motion::fade_in(
                div()
                .text_color(rgb(theme::ok()))
                .child(text.clone()),
                "report-note-ok-in",
            )
                .e2e("p", "ok")
                .text(text.clone())
                .into_any_element(),
            Note::Error(text) => crate::motion::fade_in(
                div()
                .text_color(rgb(theme::danger()))
                .child(text.clone()),
                "report-note-error-in",
            )
                .e2e("p", "error")
                .text(text.clone())
                .into_any_element(),
        });
        let button = |id: &'static str,
                      label: &'static str,
                      danger: bool,
                      kind: &'static str,
                      submit: bool,
                      on_click: Box<dyn Fn(&mut Self, &mut Context<Self>)>| {
            div()
                .id(id)
                .flex()
                .items_center()
                .gap(px(6.0))
                .cursor_pointer()
                .rounded(px(6.0))
                .when(danger, |d| {
                    d.bg(rgb(theme::danger()))
                        .text_color(rgb(theme::on_danger()))
                        .px(px(14.0))
                        .py(px(8.0))
                })
                .when(!danger, |d| d.px(px(6.0)).py(px(1.0)))
                .when(danger, |d| {
                    d.child(icon("flag", 16.0).text_color(rgb(theme::on_danger())))
                })
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| on_click(this, cx)))
                .e2e("button", kind)
                .attr("type", if submit { "submit" } else { "button" })
                .text(label)
                .into_any_element()
        };
        crate::motion::fade_in(
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .px(px(16.0))
            .pb(px(16.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .text_size(px(0.85 * theme::REM))
                    .text_color(rgb(theme::text_muted()))
                    .child(t("Report this user"))
                    .child(
                        div()
                            .text_size(px(theme::REM))
                            .text_color(rgb(theme::text()))
                            .child(self.report_reason.clone()),
                    )
                    .e2e("label", "")
                    .text(t("Report this user")),
            )
            .children(note)
            .child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .child(button(
                        "report-send",
                        "Report",
                        true,
                        "danger",
                        true,
                        Box::new(|this, cx| this.send_report(cx)),
                    ))
                    .child(button(
                        "report-cancel",
                        "Cancel",
                        false,
                        "secondary",
                        false,
                        Box::new(|this, cx| {
                            this.reporting = false;
                            cx.notify();
                        }),
                    )),
            )
            , "report-form-in")
            .e2e("form", "report-user")
            .into_any_element()
    }

    /// The full-page profile: the card's person larger, with the servers
    /// you share listed (each opens its server).
    fn render_full(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let name = crate::streamer::name(&self.name());
        let picture = self.picture(160, cx);
        let tint = picture
            .as_ref()
            .and_then(|image| media::card_color_of(image));
        let top = 0.15 * f32::from(window.viewport_size().height);
        let mut body = div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(4.0))
            .px(px(20.0))
            .pb(px(20.0))
            .child({
                let picture = picture.clone();
                if self.own {
                    // Your own picture: clicking it picks a new one (#808).
                    div()
                        .id("full-profile-avatar")
                        .mt(px(-40.0))
                        .rounded_full()
                        .border_color(theme::solid_sidebar())
                        .border_4()
                        .relative()
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| this.pick_picture(cx)))
                        .child(avatar(picture, &name, 80.0, None))
                        .child(
                            div()
                                .absolute()
                                .bottom_0()
                                .right_0()
                                .size(px(24.0))
                                .rounded_full()
                                .bg(rgb(theme::accent_solid()))
                                .text_color(rgb(theme::on_accent_solid()))
                                .border_2()
                                .border_color(theme::solid_sidebar())
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(icon("pencil", 14.0)),
                        )
                        .e2e("div", "full-profile-avatar pick-picture")
                        .attr("title", t("Change picture"))
                        .into_any_element()
                } else {
                    div()
                        .mt(px(-40.0))
                        .rounded_full()
                        .border_color(theme::solid_sidebar())
                        .border_4()
                        .child(avatar(picture, &name, 80.0, None))
                        .e2e("div", "full-profile-avatar")
                        .into_any_element()
                }
            })
            .child({
                let copy_name = name.clone();
                let mut row = div().flex().items_center().gap(px(8.0)).mt(px(8.0));
                if self.own && self.editing_name {
                    let busy = self.profile_busy;
                    let save = button(
                        "save-name",
                        "Save",
                        Kind::Primary,
                        "primary save-name",
                    )
                    .when(busy, |d| d.opacity(0.6))
                    .child(icon("check", 14.0))
                    .child(ts("Save"))
                    .on_click(cx.listener(|this, _, _, cx| this.save_name(cx)))
                    .e2e("button", "primary save-name")
                    .text(ts("Save"));
                    let cancel = button(
                        "cancel-name",
                        "Cancel",
                        Kind::Secondary,
                        "secondary cancel-name",
                    )
                    .child(icon("x", 14.0).text_color(rgb(theme::text())))
                    .child(ts("Cancel"))
                    .on_click(cx.listener(|this, _, _, cx| this.cancel_name_edit(cx)))
                    .e2e("button", "secondary cancel-name")
                    .text(ts("Cancel"));
                    row = row
                        .child(crate::motion::fade_in(
                            div().w(px(200.0)).child(self.name_input.clone()),
                            "name-edit-in",
                        ))
                        .child(crate::motion::fade_in(div().flex().gap(px(8.0)).child(save).child(cancel), "name-edit-buttons-in"));
                } else {
                    row = row.child(
                        underline_on_hover(
                            as_wide_as_its_text(
                                div()
                                    .id("full-profile-name")
                                    .text_size(px(1.25 * theme::REM))
                                    .font_weight(FontWeight::BOLD)
                                    .child(name.clone())
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |_, _, _, cx| {
                                        cx.emit(ProfileEvent::Copied(copy_name.clone()))
                                    })),
                            ),
                            "full-profile-name",
                            theme::text_muted(),
                            2.0,
                        )
                        .e2e("h2", "profile-name")
                        .attr("cursor", "pointer")
                        .text(name.clone()),
                    );
                    if self.own {
                        row = row.child(
                            div()
                                .id("edit-name")
                                .flex()
                                .items_center()
                                .justify_center()
                                .p(px(4.0))
                                .rounded(px(theme::RADIUS_SM))
                                .cursor_pointer()
                                .text_color(rgb(theme::text_muted()))
                                .hover(|s| {
                                    s.text_color(rgb(theme::text()))
                                        .bg(rgba(theme::bg_hover()))
                                })
                                .child(icon("pencil", 14.0))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.start_name_edit(window, cx);
                                }))
                                .tip(t("Edit display name"))
                                .e2e("button", "edit-name-button")
                                .attr("title", t("Edit display name"))
                                .text(t("Edit display name")),
                        );
                    }
                }
                row
            })
            .child(
                underline_on_hover(
                    div()
                        .text_size(px(0.85 * theme::REM))
                        .text_color(rgb(theme::text_muted()))
                        .child(crate::streamer::id(self.user.as_str()))
                        .id("profile-id")
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            cx.emit(ProfileEvent::Copied(this.user.to_string()))
                        })),
                    "full-profile-id",
                    theme::text_muted(),
                    2.0,
                )
                .e2e("p", "profile-id muted")
                .attr("title", "Copy Matrix ID")
                .text(crate::streamer::id(self.user.as_str())),
            );
        if let Some(status) = self.profile.as_ref().and_then(|p| p.status.as_deref().map(|s| crate::view_model::game::plain(s).to_owned())) {
            body = body.child(
                crate::motion::fade_in(
                    div().child(status.clone()),
                    gpui::SharedString::from(format!("profile-status-in-{}", self.user)),
                )
                                        .e2e("p", "profile-status")
                    .text(status),
            );
        }
        if self.own {
            body = body.child(tag(ts("This is you"), false));
            body = body.child(self.own_controls(cx));
        }
        if !self.own {
            let servers = shared_servers(&self.servers, &self.mutual);
            let loading = self.session.is_some() && !self.loaded;
            let heading = if loading {
                ts("Mutual servers").to_string()
            } else {
                mutual_heading(servers.len())
            };
            let mut section = div()
                .w_full()
                .mt(px(12.0))
                .pt(px(10.0))
                .border_t_1()
                .border_color(theme::fill_elevated())
                .flex()
                .flex_col()
                .gap(px(6.0))
                .max_h(px(240.0))
                .child(
                    div()
                        .text_size(px(0.7 * theme::REM))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(theme::text_faint()))
                        .child(heading.to_uppercase())
                        .e2e("h4", "")
                        .text(heading),
                );
            if loading {
                // Not known yet: a line of grey, not "None yet".
                section = section.child(
                    skeleton(160.0, 0.9 * theme::REM * theme::LINE_HEIGHT)
                        .e2e("div", "mutual-skeleton"),
                );
            } else if servers.is_empty() {
                section = section.child(
                    crate::motion::fade_in(
                        div()
                        .text_color(rgb(theme::text_muted()))
                        .child(t("None yet.")),
                        "mutual-none-in",
                    )
                        .e2e("p", "muted")
                        .text(t("None yet.")),
                );
            }
            for server in servers {
                let id = server.id.clone();
                let picture = self.server_picture(&server, cx);
                section = section.child(
                    crate::motion::fade_in(
                    div()
                        .id(gpui::SharedString::from(format!("mutual-{}", server.id)))
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .w_full()
                        .px(px(6.0))
                        .py(px(4.0))
                        .rounded(px(theme::RADIUS_SM))
                        .cursor_pointer()
                        .hover(|s| s.bg(rgba(theme::bg_hover())))
                        .child(avatar(picture, &server.name, 28.0, Some(8.0)))
                        .child(server.name.clone())
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.emit(ProfileEvent::OpenServer(id.clone()))
                        })),
                    gpui::SharedString::from(format!("mutual-in-{}", server.id)),
                    )
                        .e2e("button", "mutual-server")
                        .attr("title", format!("Open {}", server.name))
                        .text(server.name.clone()),
                );
            }
            body = body.child(section.e2e("section", "card-section mutual profile-mutual"));
        }
        let modal = div()
            .id("profile-modal")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    this.escape(cx);
                }
            }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .relative()
            .w(px(360.0))
            .max_w(relative(0.9))
            .max_h(px(
                (f32::from(window.viewport_size().height) - top - 24.0).max(120.0)
            ))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(theme::RADIUS_XL))
            .bg(theme::solid_sidebar())
            .shadow_lg()
            .text_color(rgb(theme::text()))
            .line_height(relative(theme::LINE_HEIGHT))
            // The banner and the body scroll together under the modal's
            // height limit (the avatar overlaps the banner).
            .child(
                div()
                    .id("profile-scroll")
                    .flex()
                    .flex_col()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .h(px(72.0))
                            .w_full()
                            .flex_none()
                            .rounded_tl(px(theme::RADIUS_XL))
                            .rounded_tr(px(theme::RADIUS_XL))
                            .relative()
                            .bg(linear_gradient(
                                135.0,
                                linear_color_stop(rgb(theme::accent_strong()), 0.0),
                                linear_color_stop(rgb(theme::banner_end()), 1.0),
                            ))
                            .when_some(tint, |d, color| {
                                d.child(
                                    div()
                                        .absolute()
                                        .inset_0()
                                        .rounded_tl(px(theme::RADIUS_XL))
                                        .rounded_tr(px(theme::RADIUS_XL))
                                        .bg(rgb(color))
                                        .opacity(crate::motion::arrived(&format!("banner-tint-{}", self.user))),
                                )
                            })
                            .e2e("div", "profile-banner")
                            .attr(
                                "data-bg",
                                tint.map(|c| format!("{c:06x}")).unwrap_or_default(),
                            ),
                    )
                    .child(body.e2e("div", "profile-body")),
            )
            .child(
                div()
                    .id("profile-close")
                    .absolute()
                    .top(px(8.0))
                    .right(px(8.0))
                    .p(px(6.0))
                    .cursor_pointer()
                    .child(icon("x", 18.0).text_color(rgb(theme::OVERLAY_TEXT)))
                    .on_click(cx.listener(|this, _, _, cx| this.close(cx)))
                    .e2e("button", "ghost profile-close")
                    .attr("title", "Close"),
            )
            .e2e("div", "profile-modal")
            .focusable(&self.focus);
        let layer = div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .justify_center()
            .items_start()
            .pt(px(top))
            .bg(rgba(0x0000008c))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.close(cx)),
            )
            .child(modal);
        // The card and its dim fade in (closing is at once).
        let layer = crate::motion::fade_in(layer, "profile-modal-in").e2e("div", "overlay");
        deferred(layer).with_priority(25).into_any_element()
    }

    /// A server's picture (its letter until pictures are fetched here).
    fn server_picture(
        &mut self,
        server: &RoomSummary,
        cx: &mut Context<Self>,
    ) -> Option<Arc<Image>> {
        let media = server.avatar.clone()?;
        if let Some(image) = self.images.get(&media, 56) {
            return Some(image);
        }
        let session = self.session.clone()?;
        if self.images.begin(&media, 56) {
            let fetching = session.thumbnail(media.clone(), 56, 56);
            cx.spawn(async move |this, cx| {
                let image = media::fetched(cx, fetching, (56, 56), false).await;
                this.update(cx, |this, cx| {
                    this.images.finish(&media, 56, image);
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
        None
    }
}

/// A pill-shaped placeholder `w` by `h` pixels for something still loading.
fn skeleton(w: f32, h: f32) -> gpui::Div {
    div()
        .w(px(w))
        .h(px(h))
        .flex_none()
        .rounded(px(h / 2.0))
        .bg(rgba(theme::bg_elevated() << 8 | 0xff))
}
