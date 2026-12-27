//! The message box (`crates/ui/src/components/composer.rs`): the growing
//! text box with its attach and emoji buttons, the reply and edit banner,
//! files waiting on the message as tiles, the `:emoji:` and `@member`
//! suggestions and the emoji panel. What it decides (suggestions, modes,
//! what Enter sends) is in `view_model::composer`; this draws it and wires
//! the text box's events to the room's timeline handle.

use crate::view_model::i18n::t;
use crate::view_model::i18n::ts;
use std::{collections::HashMap, path::PathBuf, sync::Arc};

use gpui::{
    AnyElement, Context, ElementId, Entity, ExternalPaths, FontWeight, Image, ImageFormat,
    IntoElement, MouseButton, ObjectFit, PathPromptOptions, Render, StyledImage as _, Window, div,
    img, prelude::*, px, relative, rgb, rgba,
};
use morpheus_core::{Member, Message, OwnedRoomId, Session, TimelineHandle};

use crate::tooltip::TipExt as _;
use crate::{
    e2e::E2eExt as _,
    icons::icon,
    input::{Changed, Nav, NavKey, Pasted, Submit, TextInput},
    theme,
    view_model::{
        composer::{self, ComposerMode, ComposerState, SendKind, SendPlan, Suggestion, mime_of},
        emoji,
    },
};

/// The emoji panel's width (`.emoji-panel`).
const PANEL_W: f32 = 340.0;

fn rem(n: f32) -> gpui::Pixels {
    px(n * theme::REM)
}

/// A file waiting, as its tile draws it.
struct Tile {
    id: u64,
    name: String,
    /// The picture, for an image.
    image: Option<Arc<Image>>,
    /// What the test bridge reads as the tile's picture source.
    src: String,
    spoiler: bool,
}

/// Up in the empty box: your newest message is to be edited (in place, in the list).
pub struct EditLast(pub Message);

impl gpui::EventEmitter<EditLast> for Composer {}

pub struct Composer {
    room_id: OwnedRoomId,
    room_name: String,
    is_dm: bool,
    room_has_icon: bool,
    room_icon: Option<Arc<Image>>,
    /// Your nicknames for people, which the `@` finder matches too.
    nicknames: HashMap<String, String>,
    /// Custom emoji in reach (`:name` finds them, sending turns them into pictures).
    emotes: Vec<morpheus_core::Emote>,
    session: Option<Session>,
    handle: Option<TimelineHandle>,
    input: Entity<TextInput>,
    state: ComposerState,
    tiles: Vec<Tile>,
    last_own: Option<Message>,
    suggestions: Vec<Suggestion>,
    active: usize,
    members: Option<Vec<Member>>,
    fetching_members: bool,
    emoji_open: bool,
    emoji_pressed_outside: bool,
    emoji_pressed_on_button: bool,
    /// Put the caret in the box on the next frame (a window is needed).
    pending_focus: bool,
    /// Let go of the box on the next frame (vim mode's Esc).
    pending_blur: bool,
    /// The room opened: take the caret too, but only if nothing else holds it
    /// (a dialog opened meanwhile keeps its own field focused).
    open_focus: bool,
    /// A placeholder of its own (a thread's box), instead of the room's.
    placeholder: Option<String>,
    /// The channel lets this person send (#175); else the box is replaced by why not.
    may_send: bool,
    /// The width the box has for its row, when the host knows it (the voice chat panel),
    /// else the row's own layout decides (#363).
    row_width: Option<f32>,
    /// The text box's own height as last drawn (what the lines need): the box eases from the height it had to this one (#1029).
    input_h: std::rc::Rc<std::cell::Cell<f32>>,
    /// The text is kept as a draft in `drafts.json` (not for a thread's composer).
    keep_draft: bool,
    /// Enter was pressed while the timeline handle was still opening: send as soon as it opens (#650).
    pending_send: bool,
}

/// The power levels of the room whose composer read them last (the room
/// open), for what else must follow them: the reaction and pin actions.
static KNOWN: std::sync::Mutex<Option<(OwnedRoomId, crate::view_model::permissions::Powers)>> =
    std::sync::Mutex::new(None);

/// The open room's power levels, when they are `room`'s.
pub fn known_powers(room: &OwnedRoomId) -> Option<crate::view_model::permissions::Powers> {
    let known = KNOWN.lock().ok()?;
    known
        .as_ref()
        .filter(|(known, _)| known == room)
        .map(|(_, p)| p.clone())
}

/// Whether the open room lets this person react (true while not known).
pub fn may_react() -> bool {
    KNOWN
        .lock()
        .ok()
        .and_then(|known| {
            known
                .as_ref()
                .map(|(_, p)| p.allows(crate::view_model::permissions::Action::React))
        })
        .unwrap_or(true)
}

impl Composer {
    pub fn new(
        session: Option<Session>,
        room_id: OwnedRoomId,
        room_name: String,
        is_dm: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| {
            TextInput::new("composer", "", false, "", cx)
                .multiline(8)
                .bare("textarea", "composer-input")
                .vim()
                .spellcheck()
        });
        cx.subscribe(&input, |this, _, _: &Changed, cx| this.edited(cx))
            .detach();
        cx.subscribe(&input, |this, _, _: &Submit, cx| this.send(cx))
            .detach();
        cx.subscribe(&input, |this, _, nav: &Nav, cx| this.nav(nav.0, cx))
            .detach();
        cx.subscribe(&input, |this, _, pasted: &crate::input::PastedPaths, cx| {
            this.attach_paths(&pasted.0, cx);
        })
        .detach();
        cx.subscribe(&input, |this, _, pasted: &Pasted, cx| {
            for file in &pasted.0 {
                this.attach(file.name.clone(), file.mime.clone(), file.bytes.clone(), cx);
            }
        })
        .detach();
        let mut this = Self {
            room_id,
            room_name,
            nicknames: HashMap::new(),
            emotes: Vec::new(),
            is_dm,
            room_has_icon: false,
            room_icon: None,
            session,
            handle: None,
            input,
            state: ComposerState::default(),
            tiles: Vec::new(),
            last_own: None,
            suggestions: Vec::new(),
            active: 0,
            members: None,
            fetching_members: false,
            emoji_open: false,
            emoji_pressed_outside: false,
            emoji_pressed_on_button: false,
            pending_focus: false,
            pending_blur: false,
            open_focus: false,
            placeholder: None,
            may_send: true,
            row_width: None,
            input_h: Default::default(),
            keep_draft: true,
            pending_send: false,
        };
        if let Some(text) = this.stored_draft() {
            this.set_draft(&text, cx);
        }
        this.watch_powers(cx);
        this.refresh_placeholder(cx);
        // The box is looked at every second, and when the room is closed: what changed (by typing, or by a paste, a pick, a script) is the draft.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(1))
                    .await;
                if this.update(cx, |this, cx| this.keep_draft(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        cx.on_release(|this, cx| this.keep_draft(cx)).detach();
        #[cfg(feature = "e2e")]
        crate::e2e::on_attach(cx.weak_entity());
        this
    }

    /// Reads the room's power levels now and then (a local read), so a change
    /// of who may send shows without reopening the room.
    fn watch_powers(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        let room = self.room_id.clone();
        cx.spawn(async move |this, cx| {
            loop {
                if let Ok(powers) = session.room_powers(room.clone()).await {
                    let powers = crate::view_model::permissions::Powers {
                        content: powers.content,
                        own: powers.own,
                        can_change: powers.can_change,
                    };
                    let allowed = powers.allows(crate::view_model::permissions::Action::Send);
                    if let Ok(mut known) = KNOWN.lock() {
                        *known = Some((room.clone(), powers));
                    }
                    let alive = this
                        .update(cx, |this, cx| {
                            if this.may_send != allowed {
                                this.may_send = allowed;
                                cx.notify();
                            }
                        })
                        .is_ok();
                    if !alive {
                        return;
                    }
                }
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(700))
                    .await;
            }
        })
        .detach();
    }

    /// A placeholder of its own, as a thread's box has.
    pub fn with_placeholder(mut self, text: &str, cx: &mut Context<Self>) -> Self {
        self.placeholder = Some(text.to_owned());
        self.refresh_placeholder(cx);
        self
    }

    /// Updates the room's name, DM flag, and optional Matrix icon (#819).
    pub fn sync_room(
        &mut self,
        room_name: String,
        is_dm: bool,
        has_icon: bool,
        icon: Option<Arc<Image>>,
        cx: &mut Context<Self>,
    ) {
        let icon_changed =
            self.room_icon.as_ref().map(|i| i.id()) != icon.as_ref().map(|i| i.id());
        if self.room_name == room_name
            && self.is_dm == is_dm
            && self.room_has_icon == has_icon
            && !icon_changed
        {
            return;
        }
        self.room_name = room_name;
        self.is_dm = is_dm;
        self.room_has_icon = has_icon;
        self.room_icon = icon;
        self.refresh_placeholder(cx);
        cx.notify();
    }

    fn refresh_placeholder(&mut self, cx: &mut Context<Self>) {
        if self.placeholder.is_none() && !self.is_dm && self.room_has_icon {
            let (before, name, after) =
                crate::view_model::composer::placeholder_parts(&self.room_name);
            let icon = self.room_icon.clone();
            self.input.update(cx, |input, cx| {
                input.set_placeholder_with_icon(&before, &name, &after, icon, cx)
            });
            return;
        }
        let text = if let Some(text) = &self.placeholder {
            text.clone()
        } else if self.is_dm {
            crate::view_model::i18n::tf("Message @%{name}", &[("name", &self.room_name)])
        } else {
            crate::view_model::i18n::tf("Message #%{name}", &[("name", &self.room_name)])
        };
        self.input
            .update(cx, |input, cx| input.set_placeholder(&text, cx));
    }

    /// The room for the box's row, as the host (the voice chat panel) lays it out: a narrow
    /// row's box is then as wide as what the buttons leave, never wider (#363).
    pub fn set_row_width(&mut self, width: Option<f32>) {
        self.row_width = width;
    }

    /// The text box in the row: with a known row width, exactly what the buttons leave it.
    /// `label` is the width of the vim mode label beside it (with its gap), which the
    /// buttons' share does not include (#366).
    fn input_box(&self, label: f32) -> AnyElement {
        // The text box is as tall as its lines. It is held at the height it had and eases to the one the lines need, so a new
        // line (or a sent message) grows and shrinks the composer, and the timeline above it, over a few frames (#1029).
        let measured = self.input_h.clone();
        let drawn = measured.get();
        let key = format!("composer-input-h-{:p}", std::rc::Rc::as_ptr(&self.input_h));
        let inner = div().relative().w_full().child(self.input.clone()).child(
            gpui::canvas(
                move |bounds, window, _| {
                    let now = f32::from(bounds.size.height);
                    if (measured.get() - now).abs() > 0.5 {
                        measured.set(now);
                        window.request_animation_frame();
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full(),
        );
        let outer = match self.row_width {
            Some(row) => div()
                .flex_shrink()
                .min_w_0()
                .w(px((row - tools_width() - label).max(40.0))),
            None => div().flex_1().w_full().min_w_0(),
        };
        let outer = if drawn > 0.0 {
            outer.h(px(crate::motion::eased(&key, drawn))).overflow_hidden()
        } else {
            outer
        };
        outer.child(inner).into_any_element()
    }

    /// Whether the box has something open that Escape closes first: an edit
    /// or reply banner, suggestions or the emoji panel.
    pub fn busy(&self) -> bool {
        self.state.mode.is_some() || !self.suggestions.is_empty() || self.emoji_open
    }

    /// Ctrl+E: opens or closes the emoji panel (once the box is ready).
    pub fn toggle_emoji(&mut self, cx: &mut Context<Self>) {
        if self.handle.is_some() {
            self.emoji_open = !self.emoji_open;
            self.emoji_pressed_outside = false;
            self.emoji_pressed_on_button = false;
            if !self.emoji_open {
                self.pending_focus = true;
            }
            cx.notify();
        }
    }

    /// Whether the emoji panel is open.
    pub fn emoji_open(&self) -> bool {
        self.emoji_open
    }

    /// Closes the emoji panel and returns focus to the composer.
    pub fn close_emoji(&mut self, cx: &mut Context<Self>) {
        if self.emoji_open {
            self.emoji_open = false;
            self.emoji_pressed_outside = false;
            self.emoji_pressed_on_button = false;
            self.pending_focus = true;
            cx.notify();
        }
    }

    /// The room's timeline is open: messages can go out.
    pub fn opened(&mut self, handle: TimelineHandle, cx: &mut Context<Self>) {
        self.handle = Some(handle);
        self.input
            .update(cx, |input, cx| input.set_disabled(false, cx));
        self.open_focus = true;
        if std::mem::take(&mut self.pending_send) {
            self.send(cx);
        }
        cx.notify();
    }

    /// Your newest editable message changed (for Up to edit it).
    pub fn set_last_own(&mut self, message: Option<Message>) {
        self.last_own = message;
    }

    /// Whether the box takes Escape itself (vim mode: insert or visual mode,
    /// or a command half typed).
    pub fn vim_wants_escape(&self, window: &Window, cx: &gpui::App) -> bool {
        self.input.read(cx).wants_escape(window)
    }

    /// Whether Ctrl+R is redo in the box (vim mode, not in insert mode).
    pub fn vim_wants_ctrl_r(&self, window: &Window, cx: &gpui::App) -> bool {
        self.input.read(cx).wants_ctrl_r(window)
    }

    /// The caret goes to the box.
    pub fn focus_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.input.read(cx).focus(window);
    }

    /// Ctrl+V with nothing focused: the box takes the caret and the clipboard.
    pub fn paste_in(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.input
            .update(cx, |input, cx| input.paste_focused(window, cx));
        self.edited(cx);
        cx.notify();
    }

    /// Whether the caret is in the box.
    pub fn input_focused(&self, window: &Window, cx: &gpui::App) -> bool {
        self.input.read(cx).is_focused(window)
    }

    /// "Reply" on a message.
    pub fn reply_to(&mut self, message: &Message, cx: &mut Context<Self>) {
        if self.state.start_reply(message) {
            self.pending_focus = true;
            cx.notify();
        }
    }

    /// "Edit" on a message: its text goes in the box.
    pub fn edit(&mut self, message: &Message, cx: &mut Context<Self>) {
        let original = self.state.start_edit(message);
        self.input
            .update(cx, |input, cx| input.set_value(&original, cx));
        self.suggestions.clear();
        self.pending_focus = true;
        cx.notify();
    }

    /// Typing with nothing focused: the text goes at the end of the draft and
    /// the box takes the caret.
    pub fn type_in(&mut self, text: &str, cx: &mut Context<Self>) {
        let draft = format!("{}{text}", self.draft(cx));
        self.set_draft(&draft, cx);
        self.pending_focus = true;
        self.edited(cx);
        cx.notify();
    }

    /// "Mention" on a member: `@name ` goes at the end of the draft.
    pub fn mention(&mut self, name: &str, cx: &mut Context<Self>) {
        let clean = name.trim().strip_prefix('@').unwrap_or(name.trim());
        let text = composer::with_mention(&self.draft(cx), clean);
        self.set_draft(&text, cx);
        self.pending_focus = true;
        self.edited(cx);
        cx.notify();
    }

    /// Whether the box has no text (Home and End then belong to the chat).
    pub fn draft_empty(&self, cx: &gpui::App) -> bool {
        self.draft(cx).is_empty()
    }

    fn draft_key(&self) -> Option<(String, String)> {
        let user = self.session.as_ref()?.user_id()?;
        Some((user.to_string(), self.room_id.to_string()))
    }

    /// What was typed here and not sent, from the drafts file.
    fn stored_draft(&self) -> Option<String> {
        let (user, room) = self.draft_key()?;
        crate::view_model::drafts::get(&crate::data_dir(), &user, &room)
    }

    /// Keep the box's text as the room's draft (empty forgets it).
    fn keep_draft(&self, cx: &gpui::App) {
        if !self.keep_draft {
            return;
        }
        if let Some((user, room)) = self.draft_key() {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            crate::view_model::drafts::put(&crate::data_dir(), &user, &room, &self.draft(cx), now);
        }
    }

    /// A thread's box: its text is not the room's draft.
    pub fn without_drafts(mut self, cx: &mut Context<Self>) -> Self {
        self.keep_draft = false;
        self.set_draft("", cx);
        self
    }

    fn draft(&self, cx: &gpui::App) -> String {
        self.input.read(cx).value().to_owned()
    }

    fn set_draft(&mut self, text: &str, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| input.set_value(text, cx));
    }

    /// The text changed by the user: suggestions, and the typing notice.
    fn edited(&mut self, cx: &mut Context<Self>) {
        let draft = self.draft(cx);
        self.keep_draft(cx);
        self.recompute(cx);
        if !draft.is_empty()
            && let Some(handle) = &self.handle
        {
            let notice = handle.renew_typing();
            cx.spawn(async move |_, _| {
                if let Err(err) = notice.await {
                    eprintln!("morpheus-desktop: typing notice: {err}");
                }
            })
            .detach();
        }
    }

    /// The suggestions for the word being typed (members are fetched the
    /// first time an `@` is typed).
    fn recompute(&mut self, cx: &mut Context<Self>) {
        let draft = self.draft(cx);
        if composer::wants_members(&draft)
            && self.members.is_none()
            && !self.fetching_members
            && let Some(session) = self.session.clone()
        {
            self.fetching_members = true;
            let listing = session.members(self.room_id.clone());
            cx.spawn(async move |this, cx| {
                let list = listing.await;
                this.update(cx, |this, cx| {
                    this.fetching_members = false;
                    match list {
                        Ok(list) => {
                            this.members = Some(list);
                            this.recompute(cx);
                        }
                        Err(err) => eprintln!("morpheus-desktop: members for mentions: {err}"),
                    }
                })
                .ok();
            })
            .detach();
        }
        self.suggestions = composer::suggest_with(
            &draft,
            self.members.as_deref(),
            &self.nicknames,
            &self.emotes,
        );
        if let Some(session) = self.session.clone() {
            for row in &self.suggestions {
                if let Suggestion::Custom { url, .. } = row {
                    crate::custom_emoji::want(&session, url, cx);
                }
            }
        }
        self.active = 0;
        self.sync_capture(cx);
        cx.notify();
    }

    /// The custom emoji in reach changed: the suggestions follow.
    pub fn set_emotes(&mut self, emotes: Vec<morpheus_core::Emote>, cx: &mut Context<Self>) {
        if self.emotes != emotes {
            self.emotes = emotes;
            self.recompute(cx);
        }
    }

    /// Your nicknames changed: the suggestions follow.
    pub fn set_nicknames(&mut self, nicknames: HashMap<String, String>, cx: &mut Context<Self>) {
        if self.nicknames != nicknames {
            self.nicknames = nicknames;
            self.recompute(cx);
        }
    }

    fn sync_capture(&self, cx: &mut Context<Self>) {
        let open = !self.suggestions.is_empty();
        self.input
            .update(cx, |input, _| input.set_capture_nav(open));
    }

    /// Replace the word being typed with the chosen suggestion.
    fn accept(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(choice) = self.suggestions.get(index).cloned() else {
            return;
        };
        let text = composer::accept(&self.draft(cx), &choice);
        self.set_draft(&text, cx);
        self.suggestions.clear();
        self.sync_capture(cx);
        self.edited(cx);
        cx.notify();
    }

    fn nav(&mut self, key: NavKey, cx: &mut Context<Self>) {
        let count = self.suggestions.len();
        let open = count > 0;
        match key {
            NavKey::Down if open => self.active = (self.active + 1) % count,
            NavKey::Up if open => self.active = (self.active + count - 1) % count,
            NavKey::Enter | NavKey::Tab if open => self.accept(self.active, cx),
            NavKey::Escape if open => {
                self.suggestions.clear();
                self.sync_capture(cx);
            }
            NavKey::Escape if self.emoji_open => self.close_emoji(cx),
            NavKey::Escape if self.state.mode.is_some() => self.cancel(cx),
            // Vim mode: Esc in normal mode with nothing to close lets go of
            // the box, to the keys that move through the messages.
            NavKey::Escape if crate::vim::enabled() && self.input.read(cx).vim_mode().is_some() => {
                self.pending_blur = true;
            }
            NavKey::Escape => self.cancel(cx),
            NavKey::Up => {
                // Up in an empty box edits your newest message.
                if let Some(message) = self.last_own.clone() {
                    cx.emit(EditLast(message));
                }
            }
            NavKey::Down | NavKey::Enter | NavKey::Tab => {}
        }
        cx.notify();
    }

    /// Esc or the banner's ✕: leaves reply or edit mode, clearing the box.
    fn cancel(&mut self, cx: &mut Context<Self>) {
        if self.state.cancel() {
            self.set_draft("", cx);
        }
        cx.notify();
    }

    fn can_send(&self, cx: &gpui::App) -> bool {
        self.handle.is_some() && self.state.can_send(&self.draft(cx))
    }

    /// Enter: the text goes out as the mode says, then the waiting files.
    fn send(&mut self, cx: &mut Context<Self>) {
        if self.handle.is_none() {
            self.pending_send = true;
            return;
        }
        let Some(handle) = self.handle.clone() else {
            return;
        };
        if !self.can_send(cx) {
            return;
        }
        let draft = self.draft(cx);
        let Some(SendPlan { text, files }) = self.state.take_send(&draft) else {
            return;
        };
        self.tiles
            .retain(|tile| self.state.attachments.iter().any(|a| a.id == tile.id));
        self.set_draft("", cx);
        self.keep_draft(cx);
        self.suggestions.clear();
        self.sync_capture(cx);
        let emotes: Vec<(String, String)> = self
            .emotes
            .iter()
            .map(|e| (e.shortcode.clone(), e.url.clone()))
            .collect();
        let typing = handle.stop_typing();
        // Several pictures or clips go as one MSC4274 gallery (#905), with
        // the typed text as its caption; anything else goes as before.
        if crate::view_model::gallery::as_gallery(&files) {
            let (in_reply_to, caption) = match text {
                Some((SendKind::Reply(event_id), body)) => (Some(event_id), body),
                Some((_, body)) => (None, body),
                None => (None, String::new()),
            };
            let files = files
                .into_iter()
                .map(|file| (file.name, file.mime, file.bytes))
                .collect();
            let sending = handle.send_gallery(caption, files, in_reply_to);
            cx.spawn(async move |_, _| {
                let _ = typing.await;
                if let Err(err) = sending.await {
                    eprintln!("morpheus-desktop: sending gallery: {err}");
                }
            })
            .detach();
            cx.notify();
            return;
        }
        // Sending first: the message shows (greyed) the moment it is queued.
        let sending = text.map(|(kind, body)| match kind {
            SendKind::Text => handle.send_text_with(body, emotes),
            SendKind::Reply(event_id) => handle.send_reply_with(body, event_id, emotes),
            SendKind::Edit(id) => handle.edit_with(id, body, emotes),
        });
        cx.spawn(async move |_, _| {
            let _ = typing.await;
            if let Some(sending) = sending
                && let Err(err) = sending.await
            {
                eprintln!("morpheus-desktop: sending: {err}");
            }
            // The files after the text, so they read below it.
            for file in files {
                if let Err(err) = handle
                    .send_attachment_bytes(file.name, file.mime, file.bytes)
                    .await
                {
                    eprintln!("morpheus-desktop: upload: {err}");
                }
            }
        })
        .detach();
        cx.notify();
    }

    /// A file waits on the message being written.
    pub fn attach(&mut self, name: String, mime: String, bytes: Vec<u8>, cx: &mut Context<Self>) {
        let image = ImageFormat::from_mime_type(&mime)
            .filter(|_| mime.starts_with("image/"))
            .map(|format| Arc::new(Image::from_bytes(format, bytes.clone())));
        let src = if image.is_some() {
            preview_src(&mime, &bytes)
        } else {
            String::new()
        };
        let id = self.state.attach(name.clone(), mime, bytes);
        let spoiler = crate::view_model::spoilers::is_spoiler_name(&name);
        self.tiles.push(Tile {
            id,
            name,
            image,
            src,
            spoiler,
        });
        cx.notify();
    }

    pub fn toggle_spoiler(&mut self, id: u64, cx: &mut Context<Self>) {
        // The mark and the file name are the shared state's; the tile shows them.
        self.state.toggle_spoiler(id);
        if let Some(attached) = self.state.attachments.iter().find(|a| a.id == id)
            && let Some(tile) = self.tiles.iter_mut().find(|t| t.id == id)
        {
            tile.spoiler = attached.spoiler;
            tile.name = attached.name.clone();
        }
        cx.notify();
    }

    /// Files dropped on the chat: read, then waiting like pasted ones.
    pub fn attach_paths(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        for path in paths.to_vec() {
            cx.spawn(async move |this, cx| {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "file".into());
                let reading = {
                    let path = path.clone();
                    cx.background_spawn(async move { std::fs::read(path) })
                };
                match reading.await {
                    Ok(bytes) => {
                        this.update(cx, |this, cx| {
                            let mime = mime_of(&name).to_owned();
                            this.attach(name, mime, bytes, cx);
                        })
                        .ok();
                    }
                    Err(err) => eprintln!("morpheus-desktop: reading {}: {err}", path.display()),
                }
            })
            .detach();
        }
    }

    /// A file the test bridge hands over, as pasted or dropped.
    #[cfg(feature = "e2e")]
    pub fn attach_from_bridge(
        &mut self,
        file: crate::input::PastedFile,
        dropped: bool,
        cx: &mut Context<Self>,
    ) {
        if dropped {
            let dir =
                std::env::temp_dir().join(format!("morpheus-desktop-drop-{}", std::process::id()));
            let path = dir.join(&file.name);
            if std::fs::create_dir_all(&dir)
                .and_then(|()| std::fs::write(&path, &file.bytes))
                .is_ok()
            {
                self.attach_paths(&[path], cx);
            }
        } else {
            self.input.update(cx, |_, cx| cx.emit(Pasted(vec![file])));
        }
    }

    /// The attach button: pick a file, which goes out at once.
    fn pick_file(&mut self, cx: &mut Context<Self>) {
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let picking = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(ts("Attach a file").into()),
            filters: Vec::new(),
        });
        cx.spawn(async move |_, cx| {
            let Ok(Ok(Some(paths))) = picking.await else {
                return;
            };
            // Several pictures or clips picked at once go as one gallery (#905).
            let media: Vec<(String, String, Vec<u8>)> = {
                let reading = paths.clone();
                cx.background_spawn(async move {
                    reading
                        .into_iter()
                        .filter_map(|path| {
                            let name = path
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_else(|| "file".into());
                            let mime = mime_of(&name);
                            if !mime.starts_with("image/") && !mime.starts_with("video/") {
                                return None;
                            }
                            Some((name, mime.to_owned(), std::fs::read(path).ok()?))
                        })
                        .collect::<Vec<_>>()
                })
                .await
            };
            if paths.len() >= 2 && media.len() == paths.len() {
                if let Err(err) = handle.send_gallery(String::new(), media, None).await {
                    eprintln!("morpheus-desktop: attaching gallery: {err}");
                }
                return;
            }
            for path in paths {
                if let Err(err) = handle.send_attachment(path).await {
                    eprintln!("morpheus-desktop: attaching: {err}");
                }
            }
        })
        .detach();
    }

    fn banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let mode = self.state.mode.as_ref()?;
        let (label, preview): (AnyElement, Option<String>) = match mode {
            ComposerMode::Reply {
                sender_name,
                summary,
                ..
            } => {
                let sender_name = &crate::streamer::name(sender_name);
                (
                    crate::motion::fade_in(
                        div()
                            .flex()
                            .gap(px(4.0))
                            .child(t("Replying to"))
                            .child(
                                div()
                                    .font_weight(FontWeight::BOLD)
                                    .child(sender_name.clone()),
                            ),
                        "banner-label-reply",
                    )
                        .e2e("span", "banner-label")
                        .text(crate::view_model::i18n::tf(
                            "Replying to %{name}",
                            &[("name", &sender_name.to_string())],
                        ))
                        .into_any_element(),
                    Some(summary.clone()),
                )
            }
            ComposerMode::Edit { .. } => (
                crate::motion::fade_in(div().child(t("Editing message")), "banner-label-edit")
                    .e2e("span", "banner-label")
                    .text(t("Editing message"))
                    .into_any_element(),
                None,
            ),
        };
        let mut banner = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(12.0))
            .py(px(6.0))
            .rounded_t(px(theme::RADIUS_LG))
            .bg(theme::fill_elevated())
            .text_size(rem(0.85))
            .text_color(rgb(theme::text_muted()))
            .child(label);
        banner = banner.child(match preview {
            Some(preview) => crate::motion::fade_in(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(rgb(theme::text_faint()))
                    .child(preview.clone()),
                "banner-preview-in",
            )
                .e2e("span", "banner-preview")
                .text(preview)
                .into_any_element(),
            None => div().flex_1().into_any_element(),
        });
        banner = banner.child(
            div()
                .id("composer-cancel")
                .px(px(6.0))
                .rounded(px(theme::RADIUS_SM))
                .cursor_pointer()
                .hover(|s| s.bg(rgba(theme::bg_hover())).text_color(rgb(theme::text())))
                .child("✕")
                .on_click(cx.listener(|this, _, _, cx| this.cancel(cx)))
                .tip(t("Cancel (Esc)"))
                .e2e("button", "ghost")
                .attr("title", "Cancel (Esc)")
                .text("✕"),
        );
        Some(crate::motion::fade_in(banner, "composer-banner-in").e2e("div", "composer-banner").into_any_element())
    }

    fn tiles_el(&self, with_banner: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.tiles.is_empty() {
            return None;
        }
        let mut row = div()
            .flex()
            .gap(px(10.0))
            .px(px(12.0))
            .pt(px(12.0))
            .pb(px(8.0))
            .bg(theme::fill_elevated())
            .border_b_1()
            .border_color(rgba(theme::bg_hover()));
        if !with_banner {
            row = row.rounded_t(px(theme::RADIUS_LG));
        }
        for tile in &self.tiles {
            let id = tile.id;
            let picture = match &tile.image {
                Some(image) => img(crate::media::covering(image, 138.0, 110.0))
                    .w_full()
                    .h(px(110.0))
                    .rounded(px(theme::inner_radius(theme::RADIUS, 8.0)))
                    .object_fit(ObjectFit::Fill)
                    .e2e("img", "")
                    .attr("src", tile.src.clone())
                    .attr("alt", tile.name.clone())
                    .into_any_element(),
                None => div()
                    .w_full()
                    .h(px(110.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(theme::inner_radius(theme::RADIUS, 8.0)))
                    .bg(theme::solid_chat())
                    .text_color(rgb(theme::text_muted()))
                    .child(icon("paperclip", 28.0))
                    .e2e("div", "attachment-file")
                    .into_any_element(),
            };
            let spoiler_badge = tile.spoiler.then(|| {
                crate::motion::fade_in(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(rgba(theme::alpha(theme::OVER_VIDEO, 0xa6)))
                    .rounded(px(theme::inner_radius(theme::RADIUS, 8.0)))
                    .child(
                        div()
                            .px(px(6.0))
                            .py(px(2.0))
                            .rounded(px(theme::RADIUS_SM))
                            .bg(rgba(theme::alpha(theme::OVER_VIDEO, 0xcc)))
                            .text_color(rgb(theme::on(theme::OVER_VIDEO)))
                            .text_size(rem(0.7))
                            .font_weight(FontWeight::BOLD)
                            .child(t("SPOILER")),
                    ),
                    gpui::SharedString::from(format!("spoiler-in-{id}")),
                )
            });
            row = row.child(crate::motion::fade_in(
                div()
                    .relative()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .w(px(140.0))
                    .p(px(8.0))
                    .rounded(px(theme::RADIUS))
                    .bg(theme::fill_input())
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, _, _, cx| {
                            this.toggle_spoiler(id, cx);
                        }),
                    )
                    .child(div().relative().child(picture).children(spoiler_badge))
                    .child(
                        div()
                            .truncate()
                            .text_size(rem(0.75))
                            .text_color(rgb(theme::text_muted()))
                            .child(tile.name.clone())
                            .e2e("span", "attachment-label")
                            .text(tile.name.clone()),
                    )
                    .child(
                        div()
                            .id(ElementId::Name(format!("spoiler-{id}").into()))
                            .absolute()
                            .top(px(-6.0))
                            .right(px(22.0))
                            .size(px(24.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(theme::fill_elevated())
                            .text_color(if tile.spoiler {
                                rgb(theme::accent())
                            } else {
                                rgb(theme::text_muted())
                            })
                            .shadow_sm()
                            .cursor_pointer()
                            .hover(|s| s.bg(rgba(theme::bg_hover())))
                            .child(crate::icons::icon_inherit(
                                if tile.spoiler { "eye-off" } else { "eye" },
                                14.0,
                            ))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.toggle_spoiler(id, cx);
                            }))
                            .e2e(
                                "button",
                                if tile.spoiler {
                                    "toggle-spoiler active"
                                } else {
                                    "toggle-spoiler"
                                },
                            )
                            .attr(
                                "title",
                                if tile.spoiler {
                                    t("Unmark as spoiler")
                                } else {
                                    t("Mark as spoiler")
                                },
                            ),
                    )
                    .child(
                        div()
                            .id(ElementId::Name(format!("remove-{id}").into()))
                            .absolute()
                            .top(px(-6.0))
                            .right(px(-6.0))
                            .size(px(24.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(theme::fill_elevated())
                            .text_color(rgb(theme::text_muted()))
                            .shadow_sm()
                            .cursor_pointer()
                            .hover(|s| {
                                s.bg(rgb(theme::danger()))
                                    .text_color(rgb(theme::on_danger()))
                            })
                            .child(crate::icons::icon_inherit("x", 14.0))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.state.remove(id);
                                this.tiles.retain(|t| t.id != id);
                                cx.notify();
                            }))
                            .e2e("button", "remove-attachment")
                            .attr("title", "Remove")
                            .attr(
                                "aria-label",
                                crate::view_model::i18n::tf(
                                    "Remove %{name}",
                                    &[("name", &tile.name.to_string())],
                                ),
                            ),
                    )
                    ,
                gpui::SharedString::from(format!("attach-tile-in-{id}")),
            ).e2e("div", "composer-attachment")
                .attr("title", tile.name.clone()));
        }
        Some(crate::motion::fade_in(row, "composer-attachments-in").e2e("div", "composer-attachments").into_any_element())
    }

    fn autocomplete_el(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.suggestions.is_empty() {
            return None;
        }
        let mut list = div()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .p(px(6.0))
            .rounded(px(theme::RADIUS_LG))
            .bg(theme::fill_elevated())
            .border_1()
            .border_color(rgba(theme::bg_selected()))
            .shadow_lg()
            .occlude();
        for (index, row) in self.suggestions.iter().enumerate() {
            let (glyph, label, muted): (String, String, Option<String>) = match row {
                Suggestion::Emoji { emoji, code } => {
                    ((*emoji).to_owned(), format!(":{code}:"), None)
                }
                Suggestion::Custom { shortcode, .. } => {
                    (String::new(), format!(":{shortcode}:"), None)
                }
                Suggestion::Member {
                    name,
                    nickname: Some(nickname),
                    user_id,
                } => (
                    "@".into(),
                    nickname.clone(),
                    Some(format!("{name} · {user_id}")),
                ),
                Suggestion::Member {
                    name,
                    nickname: None,
                    user_id,
                } => ("@".into(), name.clone(), Some(user_id.clone())),
            };
            let picture = match row {
                Suggestion::Custom { url, .. } => crate::custom_emoji::image(url),
                _ => None,
            };
            let pic_key = format!("suggestion-pic-{label}");
            let mut item = div()
                .id(ElementId::Name(format!("suggestion-{index}").into()))
                .flex()
                .items_center()
                .gap(px(10.0))
                .px(px(10.0))
                .py(px(6.0))
                .rounded(px(theme::RADIUS_SM))
                .cursor_pointer()
                .hover(|s| s.bg(rgba(theme::bg_hover())))
                .child(
                    div()
                        .w(px(24.0))
                        .flex()
                        .justify_center()
                        .text_size(rem(1.1))
                        .when_some(picture, |d, image| {
                            d.child(img(crate::media::drawn(image)).size(px(22.0)).opacity(crate::motion::arrived(&pic_key)))
                        })
                        .child(glyph.clone())
                        .e2e("span", "emoji")
                        .text(glyph),
                )
                .child(
                    div()
                        .child(label.clone())
                        .e2e("span", "")
                        .text(label.clone()),
                );
            if let Some(muted) = muted {
                item = item.child(
                    div()
                        .text_size(rem(0.8))
                        .text_color(rgb(theme::text_muted()))
                        .child(muted.clone())
                        .e2e("span", "muted")
                        .text(muted.clone()),
                );
            }
            let active = index == self.active;
            if active {
                item = item.bg(rgba(theme::bg_hover()));
            }
            list = list.child(
                item.on_click(cx.listener(move |this, _, _, cx| this.accept(index, cx)))
                    .e2e(
                        "button",
                        if active {
                            "autocomplete-item active"
                        } else {
                            "autocomplete-item"
                        },
                    ),
            );
        }
        Some(
            div()
                .absolute()
                .bottom(relative(1.0))
                .left(px(16.0))
                .right(px(16.0))
                .mb(px(-8.0))
                .child(
                    crate::motion::rise_in(list, "autocomplete-in")
                        .e2e("div", "autocomplete").attr("role", "listbox"))
                .into_any_element(),
        )
    }

    fn emoji_panel_el(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.emoji_open {
            return None;
        }
        let mut grid = div()
            .id("emoji-panel")
            .flex()
            .flex_wrap()
            .gap(px(2.0))
            .w(px(PANEL_W))
            .max_h(px(300.0))
            .overflow_y_scroll()
            .p(px(6.0))
            .rounded(px(theme::RADIUS_LG))
            .bg(theme::fill_elevated())
            .border_1()
            .border_color(rgba(theme::bg_selected()))
            .shadow_lg()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.emoji_pressed_outside = false;
                    cx.stop_propagation();
                }),
            )
            .on_mouse_down_out(cx.listener(|this, event: &gpui::MouseDownEvent, _, _| {
                this.emoji_pressed_outside = event.button == MouseButton::Left;
            }))
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if std::mem::take(&mut this.emoji_pressed_on_button) {
                        this.emoji_pressed_outside = false;
                        return;
                    }
                    if std::mem::take(&mut this.emoji_pressed_outside) {
                        this.close_emoji(cx);
                    }
                }),
            );
        // The custom emoji in reach first (a picture each, its shortcode on picking).
        for emote in self.emotes.clone() {
            let name = format!(":{}:", emote.shortcode);
            if let Some(session) = self.session.clone() {
                crate::custom_emoji::want(&session, &emote.url, cx);
            }
            let picture = crate::custom_emoji::image(&emote.url);
            let loaded = picture.is_some();
            let code = emote.shortcode.clone();
            grid = grid.child(
                crate::motion::fade_in(
                div()
                    .id(ElementId::Name(format!("emoji-custom-{code}").into()))
                    .w(px((PANEL_W - 12.0 - 18.0) / 10.0))
                    .h(px(30.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(theme::RADIUS_SM))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgba(theme::bg_hover())))
                    .child(match picture {
                        Some(image) => div()
                            .child(img(crate::media::drawn(image)).size(px(22.0)).opacity(crate::motion::arrived(&format!("emote-pic-{}", emote.url))))
                            .e2e("img", "emote")
                            .attr("alt", name.clone())
                            .attr("data-loaded", loaded.to_string())
                            .into_any_element(),
                        None => div()
                            .size(px(22.0))
                            .rounded(px(4.0))
                            .bg(rgba(theme::bg_hover()))
                            .into_any_element(),
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let text = format!(":{code}:");
                        this.input.update(cx, |input, cx| input.type_at_caret(&text, cx));
                        this.emoji_open = false;
                        this.pending_focus = true;
                        cx.notify();
                    })),
                gpui::SharedString::from(format!("emoji-custom-in-{}", emote.shortcode)),
                )
                    .e2e("button", "emoji-custom")
                    .attr("title", name),
            );
        }
        for (glyph, code) in emoji::EMOJI.iter().copied() {
            grid = grid.child(
                div()
                    .id(ElementId::Name(format!("emoji-{code}").into()))
                    .w(px((PANEL_W - 12.0 - 18.0) / 10.0))
                    .py(px(4.0))
                    .flex()
                    .justify_center()
                    .rounded(px(theme::RADIUS_SM))
                    .text_size(rem(1.25))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgba(theme::bg_hover())))
                    .child(glyph)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.input.update(cx, |input, cx| input.type_at_caret(glyph, cx));
                        this.emoji_open = false;
                        this.pending_focus = true;
                        cx.notify();
                    }))
                    .e2e("button", "")
                    .attr("title", code)
                    .text(glyph),
            );
        }
        Some(
            div()
                .absolute()
                .bottom(relative(1.0))
                .right(px(16.0))
                .mb(px(-8.0))
                .child(
                    crate::motion::rise_in(grid, "emoji-panel-in")
                        .e2e("div", "emoji-panel")
                        .attr("role", "dialog"),
                )
                .into_any_element(),
        )
    }
}

/// `data:` URL of a picture, as a browser would show it: what the test
/// bridge reports as a tile's `src`.
#[cfg(feature = "e2e")]
fn preview_src(mime: &str, bytes: &[u8]) -> String {
    use base64::Engine as _;
    format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    )
}

#[cfg(not(feature = "e2e"))]
fn preview_src(_mime: &str, _bytes: &[u8]) -> String {
    String::new()
}

/// A button's place beside the box: as tall as a box of one line, with the button centred.
fn slot(child: impl IntoElement) -> gpui::Div {
    div()
        .flex_none()
        .h(px(theme::BOTTOM_H))
        .flex()
        .items_center()
        .child(child)
}

/// A button beside the box is inset evenly from the box's edges (`theme::tool_inset`), rounded to match.
const TOOL: f32 = theme::TOOL_SIZE;

/// The room the buttons, their gaps and the padding take from the row.
fn tools_width() -> f32 {
    2.0 * TOOL + 2.0 * theme::attach_text_gap() + 2.0 * theme::tool_inset()
}

/// A 36 px button beside the box (attach, emoji); `enabled` false marks it
/// `[disabled]`.
fn tool_button(
    id: &'static str,
    classes: &'static str,
    title: &'static str,
    glyph: AnyElement,
    enabled: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
    on_mouse_down: impl Fn(&gpui::MouseDownEvent, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let tagged = div()
        .id(id)
        .flex_none()
        .size(px(TOOL))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(theme::inner_radius(theme::BAR_R, theme::tool_inset())))
        .text_color(rgb(theme::text_muted()))
        .cursor_pointer()
        .hover(|s| s.bg(rgba(theme::bg_hover())).text_color(rgb(theme::text())))
        .child(glyph)
        .on_click(on_click)
        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
            on_mouse_down(event, window, cx);
            cx.stop_propagation();
        })
        .tip(title.to_owned())
        .e2e("button", classes)
        .attr("title", title)
        .attr(
            "radius",
            theme::radius_attr(theme::inner_radius(theme::BAR_R, theme::tool_inset())),
        );
    if enabled {
        tagged
    } else {
        tagged.attr("disabled", "")
    }
}

impl Render for Composer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.pending_focus) {
            self.input.read(cx).focus(window);
        }
        if std::mem::take(&mut self.pending_blur)
            && let Some(root) = cx
                .try_global::<crate::shell::RootFocus>()
                .map(|root| root.0.clone())
        {
            window.focus(&root);
        }
        let nothing_held = window.focused(cx).is_none_or(|held| {
            cx.try_global::<crate::shell::RootFocus>()
                .is_some_and(|root| root.0 == held)
        });
        if std::mem::take(&mut self.open_focus) && nothing_held {
            self.input.read(cx).focus(window);
        }
        if !self.may_send {
            let why = crate::view_model::permissions::CANNOT_SEND;
            return div()
                .flex_none()
                .px(px(8.0))
                .pb(px(theme::BOTTOM_GAP))
                .child(
                    crate::motion::fade_in(
                    div()
                        .px(px(16.0))
                        .py(px(12.0))
                        .rounded(px(theme::RADIUS_LG))
                        .bg(theme::fill_elevated())
                        .text_color(rgb(theme::text_muted()))
                        .child(why),
                    "composer-readonly-in",
                    )
                        .e2e("div", "composer-readonly")
                        .text(why),
                )
                .e2e("footer", "composer")
                .into_any_element();
        }
        let ready = self.handle.is_some();
        let banner = self.banner(cx);
        let tiles = self.tiles_el(banner.is_some(), cx);
        let above = banner.is_some() || tiles.is_some();

        let attach = tool_button(
            "attach",
            "attach-button",
            ts("Attach a file (Ctrl+Shift+U)"),
            icon("plus", 18.0).into_any_element(),
            ready,
            cx.listener(|this, _, _, cx| this.pick_file(cx)),
            |_, _, _| {},
        );
        let emoji = tool_button(
            "emoji",
            if self.emoji_open {
                "emoji-button active"
            } else {
                "emoji-button"
            },
            ts("Emoji"),
            icon("smile", 20.0).into_any_element(),
            ready,
            cx.listener(|this, _, _, cx| {
                this.emoji_open = !this.emoji_open;
                this.emoji_pressed_on_button = false;
                if !this.emoji_open {
                    this.pending_focus = true;
                }
                cx.notify();
            }),
            cx.listener(|this, _, _, _| {
                if this.emoji_open {
                    this.emoji_pressed_on_button = true;
                }
            }),
        );

        // The vim label's own width, measured as it is drawn (0.7 rem, semibold): the box
        // gets the row less this, and the label itself is held to what the box's least
        // width leaves, so the emoji button is never pushed out (#366).
        let vim_label = self.input.read(cx).vim_label();
        let label_w = match (&vim_label, self.row_width) {
            (Some(label), row) => {
                let mut font = window.text_style().font();
                font.weight = gpui::FontWeight::SEMIBOLD;
                let run = gpui::TextRun {
                    len: label.len(),
                    font,
                    color: gpui::hsla(0.0, 0.0, 0.0, 1.0),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let size = window.rem_size() * 0.7;
                let width = window
                    .text_system()
                    .shape_line(gpui::SharedString::from(label.clone()), size, &[run], None)
                    .width;
                let width = f32::from(width).ceil() + 1.0;
                Some(row.map_or(width, |row| {
                    width.min((row - tools_width() - theme::attach_text_gap() - 40.0).max(0.0))
                }))
            }
            _ => None,
        };
        // The label's width eases as its text changes (insert, normal, visual), and so does the box beside it.
        let label_w = label_w.map(|w| crate::motion::eased("composer-vim-w", w));
        let mut row = div()
            .w_full()
            .flex()
            .px(px(theme::tool_inset()))
            .min_h(px(theme::BOTTOM_H))
            .bg(theme::fill_elevated())
            .text_size(rem(1.0))
            .line_height(relative(theme::LINE_HEIGHT))
            .cursor_text()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.input.read(cx).focus(window);
                }),
            )
            .child(slot(attach).mr(px(theme::attach_text_gap())))
            .child(self.input_box(label_w.map_or(0.0, |w| w + theme::attach_text_gap())))
            .children(vim_label.as_ref().map(|label| {
                slot(
                    crate::motion::fade_in(
                    div()
                        .flex_none()
                        .when_some(label_w.filter(|_| self.row_width.is_some()), |d, w| {
                            d.w(px(w)).overflow_hidden()
                        })
                        .text_size(rem(0.7))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(theme::text_faint()))
                        .child(label.clone()),
                    "vim-label-in",
                    )
                        .e2e("span", "vim-mode")
                        .text(label.clone()),
                )
                .mr(px(theme::attach_text_gap()))
            }))
            .child(slot(emoji).ml(px(crate::motion::eased(
                "composer-emoji-ml",
                if vim_label.is_some() { 0.0 } else { theme::attach_text_gap() },
            ))));
        // The buttons sit at the bottom edge whatever the text does, each in a slot of
        // the one-line box's height: centred in a box of one line, and in a wrapped
        // placeholder or long text still beside its last line (#201: centred in the
        // whole box they jumped to the middle of every taller one).
        row = row.items_end();
        row = if above {
            row.rounded_b(px(theme::BAR_R))
        } else {
            row.rounded(px(theme::BAR_R))
        };

        let mut footer = div()
            .w_full()
            .relative()
            .flex_none()
            .px(px(theme::composer_side_margin()))
            .pb(px(theme::BOTTOM_GAP));
        if let Some(banner) = banner {
            footer = footer.child(banner);
        }
        if let Some(tiles) = tiles {
            footer = footer.child(tiles);
        }
        footer = footer.child(
            row.e2e("div", "composer-row")
                .attr("radius", theme::radius_attr(theme::BAR_R))
                .attr("cursor", "text"),
        );
        if let Some(popup) = self.autocomplete_el(cx) {
            footer = footer.child(popup);
        }
        if let Some(panel) = self.emoji_panel_el(cx) {
            footer = footer.child(panel);
        }
        footer.e2e("footer", "composer").into_any_element()
    }
}

/// What the room's chat area needs to hand a dropped file to the composer.
pub fn dropped(composer: &Entity<Composer>, paths: &ExternalPaths, cx: &mut gpui::App) {
    composer.update(cx, |composer, cx| composer.attach_paths(paths.paths(), cx));
}

#[cfg(all(test, feature = "e2e"))]
mod tests {
    use super::*;
    use crate::e2e::{self, query};
    use gpui::{TestAppContext, VisualTestContext, point, size};

    struct Harness(Entity<Composer>);

    impl Render for Harness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            e2e::frame(
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .justify_end()
                    .font_family("Inter")
                    .text_size(px(theme::REM))
                    .child(self.0.clone()),
            )
        }
    }

    /// A composer with no timeline behind it: its box is disabled.
    fn open_without_timeline(
        cx: &mut TestAppContext,
    ) -> (Entity<Composer>, &mut VisualTestContext) {
        let (harness, cx) = cx.add_window_view(|_, cx| {
            Harness(cx.new(|cx| {
                Composer::new(
                    None,
                    "!r:x".try_into().expect("room"),
                    "general".into(),
                    false,
                    cx,
                )
            }))
        });
        let composer = harness.read_with(cx, |h, _| h.0.clone());
        redraw(cx);
        (composer, cx)
    }

    /// The same with the box enabled, as once the timeline is open (the
    /// handle itself needs an account).
    fn open(cx: &mut TestAppContext) -> (Entity<Composer>, &mut VisualTestContext) {
        let (composer, cx) = open_without_timeline(cx);
        let input = composer.read_with(cx, |c, _| c.input.clone());
        input.update(cx, |input, cx| input.set_disabled(false, cx));
        redraw(cx);
        (composer, cx)
    }

    fn redraw(cx: &mut VisualTestContext) {
        cx.run_until_parked();
        cx.draw(
            point(px(0.0), px(0.0)),
            size(px(600.0), px(500.0)),
            |_, _| div(),
        );
        cx.run_until_parked();
    }

    fn texts(selector: &str) -> Vec<String> {
        query(selector).into_iter().map(|(t, _)| t).collect()
    }

    fn click(cx: &mut VisualTestContext, selector: &str) {
        let (_, (x, y)) = query(selector)
            .into_iter()
            .next()
            .unwrap_or_else(|| panic!("no {selector}"));
        cx.simulate_click(point(px(x), px(y)), gpui::Modifiers::none());
        redraw(cx);
    }

    fn focus(composer: &Entity<Composer>, cx: &mut VisualTestContext) {
        let input = composer.read_with(cx, |c, _| c.input.clone());
        input.update_in(cx, |input, window, _| input.focus(window));
        redraw(cx);
    }

    fn draft(composer: &Entity<Composer>, cx: &VisualTestContext) -> String {
        composer.read_with(cx, |c, cx| c.draft(cx))
    }

    #[gpui::test]
    fn without_a_timeline_the_box_is_disabled_and_names_the_room(cx: &mut TestAppContext) {
        let (_composer, cx) = open_without_timeline(cx);
        assert_eq!(query(".composer .composer-input[disabled]").len(), 1);
        assert_eq!(query(".composer .composer-input:not([disabled])").len(), 0);
        assert_eq!(query(".composer .attach-button[disabled]").len(), 1);
        let _ = cx;
        let placeholder = e2e::query_attr(".composer .composer-input", "placeholder");
        assert_eq!(placeholder.as_deref(), Some(ts("Message #general")));
    }

    #[gpui::test]
    fn clicking_composer_row_has_cursor_text_and_focuses_input(cx: &mut TestAppContext) {
        let (_composer, cx) = open(cx);
        assert_eq!(
            e2e::query_attr(".composer-row", "cursor").as_deref(),
            Some("text"),
            "composer row has cursor=text"
        );
        assert_eq!(
            query(".composer-input[data-focused]").len(),
            0,
            "initially unfocused"
        );

        let row_bounds = e2e::query_bounds(".composer-row").expect("row bounds");
        cx.simulate_click(
            point(px(row_bounds.x + 2.0), px(row_bounds.y + 2.0)),
            gpui::Modifiers::none(),
        );
        redraw(cx);

        assert_eq!(
            query(".composer-input[data-focused]").len(),
            1,
            "clicking in composer row focuses the input"
        );
    }

    #[gpui::test]
    fn typing_a_colon_code_offers_emoji_and_enter_inserts_it(cx: &mut TestAppContext) {
        let (composer, cx) = open(cx);
        focus(&composer, cx);
        cx.simulate_input("hot :fir");
        redraw(cx);
        let items = texts(".autocomplete .autocomplete-item");
        assert!(
            items.first().is_some_and(|t| t.contains("fire")),
            "{items:?}"
        );
        assert_eq!(query(".autocomplete-item.active").len(), 1);
        cx.simulate_keystrokes("enter");
        redraw(cx);
        assert_eq!(draft(&composer, cx), "hot 🔥 ");
        assert_eq!(query(".autocomplete").len(), 0, "suggestions close");
    }

    #[gpui::test]
    fn escape_closes_suggestions_but_keeps_the_draft(cx: &mut TestAppContext) {
        let (composer, cx) = open(cx);
        focus(&composer, cx);
        cx.simulate_input(":hea");
        redraw(cx);
        assert_eq!(query(".autocomplete").len(), 1);
        cx.simulate_keystrokes("escape");
        redraw(cx);
        assert_eq!(query(".autocomplete").len(), 0);
        assert_eq!(draft(&composer, cx), ":hea");
    }

    #[gpui::test]
    fn down_moves_the_highlight_and_tab_takes_it(cx: &mut TestAppContext) {
        let (composer, cx) = open(cx);
        focus(&composer, cx);
        cx.simulate_input(":he");
        redraw(cx);
        let items = texts(".autocomplete-item");
        assert!(items.len() >= 2, "{items:?}");
        cx.simulate_keystrokes("down");
        redraw(cx);
        let active = texts(".autocomplete-item.active");
        assert_eq!(active, [items[1].clone()]);
        cx.simulate_keystrokes("tab");
        redraw(cx);
        let draft = draft(&composer, cx);
        assert!(draft.ends_with(' ') && !draft.contains(":he"), "{draft:?}");
    }

    #[gpui::test]
    fn the_emoji_panel_adds_to_the_draft_and_closes(cx: &mut TestAppContext) {
        let (composer, cx) = open(cx);
        // Only a ready composer opens it (there is no timeline here), so
        // open it directly.
        composer.update(cx, |c, cx| {
            c.emoji_open = true;
            cx.notify();
        });
        redraw(cx);
        assert_eq!(query(".emoji-panel").len(), 1);
        assert!(query(".emoji-panel button").len() > 60);
        click(cx, ".emoji-panel button[title=rocket]");
        assert_eq!(draft(&composer, cx), "🚀 ");
        assert_eq!(query(".emoji-panel").len(), 0);
    }

    #[gpui::test]
    fn pasted_pictures_wait_as_tiles_and_the_x_takes_them_off(cx: &mut TestAppContext) {
        let (composer, cx) = open(cx);
        composer.update(cx, |c, cx| {
            c.attach("a.png".into(), "image/png".into(), vec![1, 2, 3], cx);
            c.attach("b.txt".into(), "text/plain".into(), b"hi".to_vec(), cx);
        });
        redraw(cx);
        assert_eq!(query(".composer .composer-attachment").len(), 2);
        assert_eq!(
            query(".composer .composer-attachment img[src^='data:image/png']").len(),
            1
        );
        assert_eq!(
            texts(".composer-attachment .attachment-label"),
            ["a.png", "b.txt"]
        );
        click(cx, ".composer .composer-attachment .remove-attachment");
        assert_eq!(texts(".composer-attachment .attachment-label"), ["b.txt"]);
        composer.read_with(cx, |c, _| assert_eq!(c.state.attachments.len(), 1));
    }

    #[gpui::test]
    fn a_reply_and_an_edit_show_a_banner_the_x_and_escape_cancel(cx: &mut TestAppContext) {
        use morpheus_core::{MessageId, MessageKind, OwnedEventId, OwnedUserId};
        let message = Message {
            unique_id: "t".into(),
            id: MessageId::Event(OwnedEventId::try_from("$t").expect("event id")),
            sender: OwnedUserId::try_from("@carol:localhost").expect("user id"),
            sender_name: "carol".into(),
            sender_avatar: None,
            timestamp_ms: 0,
            is_own: true,
            is_local_echo: false,
            is_edited: false,
            mentions_me: false,
            can_edit: true,
            reactions: Vec::new(),
            in_reply_to: None,
            thread_root: None,
            thread: None,
            kind: MessageKind::Text {
                body: "sliding sync is working".into(),
                html: None,
            },
            shield: None,
            state_kind: None,
            state_who: None,
            read_by: Vec::new(),
            call: None,
        };
        let (composer, cx) = open(cx);
        focus(&composer, cx);
        composer.update(cx, |c, cx| c.reply_to(&message, cx));
        redraw(cx);
        let banner = texts(".composer-banner");
        assert!(
            banner[0].contains("Replying to carol") && banner[0].contains("sliding sync"),
            "{banner:?}"
        );
        click(cx, ".composer-banner .ghost");
        assert_eq!(query(".composer-banner").len(), 0);

        composer.update(cx, |c, cx| c.edit(&message, cx));
        redraw(cx);
        assert!(texts(".composer-banner")[0].contains("Editing message"));
        assert_eq!(draft(&composer, cx), "sliding sync is working");
        focus(&composer, cx);
        cx.simulate_keystrokes("escape");
        redraw(cx);
        assert_eq!(query(".composer-banner").len(), 0);
        assert_eq!(
            draft(&composer, cx),
            "",
            "cancelling an edit clears the box"
        );
    }

    #[gpui::test]
    fn up_in_an_empty_box_edits_the_newest_own_message(cx: &mut TestAppContext) {
        use morpheus_core::{MessageId, MessageKind, OwnedUserId};
        let message = Message {
            unique_id: "m".into(),
            id: MessageId::Transaction("txn".into()),
            sender: OwnedUserId::try_from("@alice:localhost").expect("user id"),
            sender_name: "alice".into(),
            sender_avatar: None,
            timestamp_ms: 0,
            is_own: true,
            is_local_echo: false,
            is_edited: false,
            mentions_me: false,
            can_edit: true,
            reactions: Vec::new(),
            in_reply_to: None,
            thread_root: None,
            thread: None,
            kind: MessageKind::Text {
                body: "edit me".into(),
                html: None,
            },
            shield: None,
            state_kind: None,
            state_who: None,
            read_by: Vec::new(),
            call: None,
        };
        let (composer, cx) = open(cx);
        focus(&composer, cx);
        let asked = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let seen = asked.clone();
        cx.update(|_, cx| {
            cx.subscribe(&composer, move |_, event: &EditLast, _| {
                seen.borrow_mut().push(event.0.unique_id.clone());
            })
            .detach();
        });
        composer.update(cx, |c, _| c.set_last_own(Some(message)));
        // Up in an empty box asks for the newest own message to be edited in
        // place (the timeline does it; the box itself shows no banner).
        cx.simulate_keystrokes("up");
        redraw(cx);
        assert_eq!(asked.borrow().len(), 1, "Up in an empty box asks to edit");
        // Up with text in the box moves the caret instead.
        cx.simulate_input("x");
        cx.simulate_keystrokes("up");
        redraw(cx);
        assert_eq!(asked.borrow().len(), 1, "Up with text asks for nothing");
        assert_eq!(query(".composer-banner").len(), 0);
    }

    #[gpui::test]
    fn composer_mention_and_backspace(cx: &mut TestAppContext) {
        let (composer, cx) = open(cx);
        focus(&composer, cx);
        composer.update(cx, |c, cx| c.mention("bob", cx));
        redraw(cx);
        assert_eq!(draft(&composer, cx), "@bob ");
        assert_eq!(
            query(".composer .composer-input[data-mentions=\"@bob\"]").len(),
            1
        );
        // Press backspace to delete trailing space
        cx.simulate_keystrokes("backspace");
        redraw(cx);
        assert_eq!(draft(&composer, cx), "@bob");
        // Press backspace immediately after mention deletes entire mention atomically
        cx.simulate_keystrokes("backspace");
        redraw(cx);
        assert_eq!(draft(&composer, cx), "");
        assert_eq!(query(".composer .composer-input[data-mentions]").len(), 0);
    }

    #[gpui::test]
    fn composer_cursor_aligns_with_message_text_and_attach_centers_with_avatar(
        cx: &mut TestAppContext,
    ) {
        let (_composer, cx) = open(cx);
        // The columns a message row has: the avatar's centre and where its text starts.
        let avatar_centre = theme::MESSAGE_PAD_X + theme::AVATAR_SIZE / 2.0;
        let text_start = theme::MESSAGE_PAD_X + theme::AVATAR_SIZE + theme::AVATAR_GAP;

        let attach_bounds = e2e::query_bounds(".composer .attach-button").expect("attach bounds");
        let input_bounds = e2e::query_bounds(".composer .composer-input").expect("input bounds");
        let row_bounds = e2e::query_bounds(".composer .composer-row").expect("row bounds");

        assert_eq!(
            attach_bounds.x + attach_bounds.w / 2.0,
            avatar_centre,
            "the attach button is centred on the message avatars' column"
        );
        assert_eq!(
            input_bounds.x, text_start,
            "the text input and cursor line up with the message text line"
        );
        // And the button is concentric in the box: the same gap at its side and at the bottom.
        let side = attach_bounds.x - row_bounds.x;
        let bottom = row_bounds.y + row_bounds.h - (attach_bounds.y + attach_bounds.h);
        assert_eq!(side, bottom, "the attach button's gap is even at the side and the bottom");
    }

    #[gpui::test]
    fn composer_room_icon_replaces_hash_in_placeholder(cx: &mut TestAppContext) {
        let (composer, cx) = open(cx);
        composer.update(cx, |c, cx| {
            c.sync_room("picroom".into(), false, true, None, cx);
        });
        redraw(cx);
        assert_eq!(
            e2e::query_attr(".composer .composer-input", "placeholder").as_deref(),
            Some("Message picroom")
        );
        assert_eq!(query(".composer .composer-room-icon").len(), 1);
        composer.update(cx, |c, cx| {
            c.sync_room("plain".into(), false, false, None, cx);
        });
        redraw(cx);
        assert_eq!(
            e2e::query_attr(".composer .composer-input", "placeholder").as_deref(),
            Some(ts("Message #plain"))
        );
        assert_eq!(query(".composer .composer-room-icon").len(), 0);
    }
}
