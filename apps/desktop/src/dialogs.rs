//! Dialogs over the chat (`crates/ui/src/components/{confirm,message_dialogs,
//! toast}.rs`): "Are you sure?", who reacted, report a message, the room's
//! pinned messages, and the toasts in the bottom-right corner. What a menu
//! item does (`Shell::run_menu_action`), the undo of a deletion and the
//! pinned list's upkeep are here too, since they are what these serve.

use crate::view_model::i18n::t;
use crate::view_model::i18n::ts;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, ClipboardItem, Context, Div, ElementId, Entity, EventEmitter, FocusHandle,
    FontWeight, IntoElement, MouseButton, Render, SharedString, Stateful, WeakEntity, Window,
    canvas, deferred, div, prelude::*, px, relative, rgb, rgba,
};
use morpheus_core::{
    Message, MessageId, MessageKind, OwnedEventId, OwnedRoomId, PinnedMessage, Session,
    TimelineHandle,
};

use crate::hover_underline::underline_on_hover;
use crate::icons::icon;
use crate::tab::Tabbable as _;
use crate::{
    e2e::E2eExt as _,
    input::{Submit, TextInput},
    menu::OpenMenu,
    message::RowAction,
    shell::Shell,
    theme,
    timeline::TimelineView,
    view_model::{
        menu::{
            Confirm, ConfirmAction, MenuAction, MenuTarget, confirm_delete, forward_targets,
            message_menu, offers_quick_reactions,
        },
        toast::{TOAST_SECS, UNDO_SECS, failure_text},
    },
};

/// What a dialog that is its own view tells the shell when it is done.
pub struct Closed;

/// Something that changed which messages are pinned.
pub struct PinsChanged;

/// The dialog over the chat, if any.
pub enum Dialog {
    Confirm(Confirm, ConfirmAction),
    Reactions(Box<Message>),
    /// A long message's whole text, full screen.
    LongMessage(Box<crate::view_model::rows::MessageRow>),
    Report(Entity<ReportDialog>),
    Pinned(Entity<PinnedDialog>),
    Room(Entity<crate::room_dialogs::RoomDialog>),
    /// Invite a friend to the call you are alone in.
    CallInvite(Entity<crate::call_invite::CallInvite>),
    /// Go Live's choice of screen or window, where the app asks (Windows).
    ScreenPicker(Entity<crate::screen_picker::ScreenPicker>),
    ModView(Entity<crate::mod_view::ModView>),
    /// Ctrl+/: the list of shortcuts.
    Help,
    /// The tray's Acknowledgements.
    About,
    /// A room linked to that you are not in.
    Preview(Entity<crate::room_preview::RoomPreview>),
    /// Join by address.
    JoinAddress(Entity<crate::join_address::JoinAddress>),
    /// A picture of the room, full size.
    Lightbox(Entity<crate::lightbox::Lightbox>),
    /// A video of the room, in the full-window player.
    Video(Entity<crate::video::VideoViewer>),
}

/// Something done at once that its Undo toast can still take back.
pub enum PendingUndo {
    /// A deleted message, hidden meanwhile.
    Delete {
        timeline: WeakEntity<TimelineView>,
        handle: TimelineHandle,
        message: Message,
    },
    /// A room left, out of the list meanwhile.
    Leave(OwnedRoomId),
}

impl Shell {
    /// A toast with `text`; it goes by itself after a while.
    pub fn toast(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        let text = text.into();
        // The same notice again (a second copy) takes the place of the first, not a pile.
        self.toasts
            .items
            .retain(|toast| toast.undo || toast.text != text);
        let id = self.toasts.push(text, false);
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_secs(TOAST_SECS))
                .await;
            this.update(cx, |this, cx| this.dismiss_toast(id, cx))
            .ok();
        })
        .detach();
    }

    /// Takes toast `id` off after it has faded out and slid away (#1029); with reduced motion at once.
    pub fn dismiss_toast(&mut self, id: u32, cx: &mut Context<Self>) {
        if crate::motion::reduced() {
            if self.toasts.dismiss(id) {
                cx.notify();
            }
            return;
        }
        if self.leaving_toasts.contains_key(&id) || !self.toasts.items.iter().any(|t| t.id == id) {
            return;
        }
        let started = std::time::Instant::now();
        self.leaving_toasts.insert(id, started);
        cx.notify();
        cx.spawn(async move |this, cx| {
            while started.elapsed() < crate::motion::EXIT {
                cx.background_executor().timer(Duration::from_millis(8)).await;
                this.update(cx, |_, cx| cx.notify()).ok();
            }
            this.update(cx, |this, cx| {
                this.leaving_toasts.remove(&id);
                this.toasts.dismiss(id);
                crate::motion::note(TOAST_OUT, 1.0);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// A failed action: a note in the log and a toast.
    pub fn fail(&mut self, what: &str, err: &str, cx: &mut Context<Self>) {
        eprintln!("morpheus-desktop: {what}: {err}");
        self.toast(failure_text(what, err), cx);
    }

    /// The pinned messages of the open room, read again.
    pub fn refresh_pinned(&mut self, cx: &mut Context<Self>) {
        let (Some(session), Some(room)) = (self.session.clone(), self.selected.clone()) else {
            self.pinned.clear();
            return;
        };
        let reading = session.pinned_event_ids(room.clone());
        cx.spawn(async move |this, cx| {
            let ids = reading.await;
            this.update(cx, |this, cx| {
                if this.selected.as_ref() == Some(&room)
                    && let Ok(ids) = ids
                    && ids != this.pinned
                {
                    this.pinned = ids;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// The menu of a message right-clicked in the open room.
    /// What copying the selection gives when it takes in message `unique_id`: its text, or when it
    /// spans several messages, the transcript (#303).
    pub fn selection_copy_text(&self, unique_id: &str, cx: &gpui::App) -> Option<String> {
        if !crate::selection::selection_includes(unique_id) {
            return None;
        }
        self.selection_copy(cx)
    }

    /// What Ctrl+C copies of the selection: the text, or when it spans several messages, a
    /// transcript with names and times.
    pub fn selection_copy(&self, cx: &gpui::App) -> Option<String> {
        let pieces = crate::selection::selected_pieces()?;
        if pieces.len() > 1
            && let Some((_, timeline)) = &self.timeline
            && let Some(text) = timeline.read(cx).selection_transcript(&pieces)
        {
            return Some(text);
        }
        crate::selection::selected_text()
    }

    pub fn open_message_menu(
        &mut self,
        message: &Message,
        at: gpui::Point<gpui::Pixels>,
        cx: &mut Context<Self>,
    ) {
        let room = self.selected.clone();
        let pinned = match &message.id {
            MessageId::Event(id) => self.pinned.contains(id),
            MessageId::Transaction(_) => false,
        };
        let targets = room
            .as_ref()
            .map(|room| forward_targets(&self.rooms, room))
            .unwrap_or_default();
        let items = message_menu(message, room.as_ref(), pinned, &targets, false);
        let items = with_selection(items, self.selection_copy_text(&message.unique_id, cx));
        let items = crate::view_model::menu::with_copy_image(items, message);
        let powers = room.as_ref().and_then(crate::composer::known_powers);
        let items = match &powers {
            Some(powers) => crate::view_model::permissions::restrict_menu(items, powers),
            None => items,
        };
        let react = offers_quick_reactions(message) && crate::composer::may_react();
        let target = MenuTarget::Message {
            message: Box::new(message.clone()),
            room,
        };
        self.open_menu(OpenMenu::new(at, items, react, target), cx);
    }

    /// The timeline a message action acts on: the thread panel's replies if
    /// the menu came from there, else the room's.
    pub(crate) fn open_timeline(&self, cx: &gpui::App) -> Option<Entity<TimelineView>> {
        self.active_timeline(cx).map(|(timeline, _)| timeline)
    }

    /// That timeline and its handle.
    pub(crate) fn active_timeline(
        &self,
        cx: &gpui::App,
    ) -> Option<(Entity<TimelineView>, Option<morpheus_core::TimelineHandle>)> {
        if self.acting_in_thread
            && let Some((_, panel)) = &self.thread
        {
            return Some(panel.read(cx).timeline());
        }
        self.timeline
            .as_ref()
            .map(|(_, timeline)| (timeline.clone(), self.timeline_handle.clone()))
    }

    /// Runs what a menu item asked for.
    pub fn run_menu_action(
        &mut self,
        action: MenuAction,
        target: MenuTarget,
        cx: &mut Context<Self>,
    ) {
        match target {
            MenuTarget::Message { message, room } => {
                self.run_message_action(action, message, room, cx)
            }
            MenuTarget::Other => self.run_room_action(action, cx),
        }
    }

    fn run_message_action(
        &mut self,
        action: MenuAction,
        message: Box<Message>,
        room: Option<OwnedRoomId>,
        cx: &mut Context<Self>,
    ) {
        let timeline = self.open_timeline(cx);
        let unique_id = message.unique_id.clone();
        let session = self.session.clone();
        let event_id = match &message.id {
            MessageId::Event(id) => Some(id.clone()),
            MessageId::Transaction(_) => None,
        };
        match action {
            MenuAction::Reply | MenuAction::Edit => {
                let row = if action == MenuAction::Reply {
                    RowAction::Reply
                } else {
                    RowAction::Edit
                };
                if let Some(timeline) = timeline {
                    timeline.update(cx, |timeline, cx| timeline.row_action(row, &unique_id, cx));
                }
            }
            MenuAction::ReplyInThread => self.open_thread(*message, cx),
            MenuAction::React(key) => {
                if let Some(timeline) = timeline {
                    timeline.update(cx, |timeline, cx| {
                        timeline.react(message.id.clone(), key, cx)
                    });
                }
            }
            MenuAction::RemoveReactions(keys) => {
                if let Some(timeline) = timeline {
                    for key in keys {
                        timeline.update(cx, |timeline, cx| {
                            timeline.react(message.id.clone(), key, cx)
                        });
                    }
                }
            }
            MenuAction::ViewReactions => self.dialog_open(Dialog::Reactions(message), cx),
            MenuAction::Forward(to) => {
                if let (Some(session), Some(from), Some(event_id)) = (session, room, event_id) {
                    let forwarding = session.forward(from, event_id, to);
                    self.run_in_background("forward", forwarding, cx);
                }
            }
            MenuAction::Pin(pin) => {
                if let (Some(session), Some(room), Some(event_id)) = (session, room, event_id) {
                    let pinning = session.pin(room, event_id, pin);
                    cx.spawn(async move |this, cx| {
                        let result = pinning.await;
                        this.update(cx, |this, cx| {
                            if let Err(err) = result {
                                this.fail("pin", &err.to_string(), cx);
                            }
                            this.refresh_pinned(cx);
                        })
                        .ok();
                    })
                    .detach();
                }
            }
            MenuAction::MarkUnread => {
                if let (Some(session), Some(room)) = (session, room) {
                    if let Some(timeline) = timeline {
                        timeline.update(cx, |timeline, _| timeline.keep_unread());
                    }
                    let marking = session.mark_unread(room, true);
                    self.run_in_background("mark unread", marking, cx);
                }
            }
            MenuAction::CopyText(text) | MenuAction::CopyLink(text) | MenuAction::CopyId(text) => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                self.toast(t("Copied"), cx);
            }
            MenuAction::SelectText(_) => {}
            MenuAction::CopyImage => {
                if let (Some(session), MessageKind::Image { media, .. }) = (session, &message.kind)
                {
                    crate::media::copy_to_clipboard(
                        &session,
                        media.clone(),
                        cx,
                        |this, copied, cx| {
                            this.toast(
                                if copied {
                                    t("Image copied")
                                } else {
                                    t("Could not copy the image")
                                },
                                cx,
                            )
                        },
                    );
                }
            }
            MenuAction::Report => {
                if let (Some(session), Some(room), Some(event_id)) = (session, room, event_id) {
                    let dialog = cx.new(|cx| ReportDialog::new(session, room, event_id, cx));
                    cx.subscribe(&dialog, |this, _, _: &Closed, cx| this.dialog_leave(cx))
                        .detach();
                    self.dialog_open(Dialog::Report(dialog), cx);
                }
            }
            MenuAction::Delete => self.ask_to_delete(*message, cx),
            // The rest is for rooms and people.
            other => self.run_room_action(other, cx),
        }
    }

    /// Runs a core call that has nothing to hand back; a failure is a toast.
    pub(crate) fn run_in_background(
        &mut self,
        what: &'static str,
        future: morpheus_core::CoreFuture<()>,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            if let Err(err) = future.await {
                this.update(cx, |this, cx| this.fail(what, &err.to_string(), cx))
                    .ok();
            }
        })
        .detach();
    }

    pub fn dialog_open(&mut self, dialog: Dialog, cx: &mut Context<Self>) {
        self.user_panel_open = false;
        self.dialog = Some(dialog);
        self.take_dialog_focus = true;
        cx.notify();
    }

    pub fn dialog_close(&mut self, cx: &mut Context<Self>) {
        if self.dialog.take().is_some() {
            cx.notify();
        }
    }

    /// [`Self::dialog_close`] after the dialog has faded out (#1029): for the dialogs' own buttons
    /// (Cancel, Close, a Closed event), as Esc, the backdrop and the X already do.
    pub fn dialog_leave(&mut self, cx: &mut Context<Self>) {
        if self.dialog.is_none() {
            return;
        }
        let this = cx.weak_entity();
        crate::motion::leave_app(cx, "overlay", move |cx| {
            this.update(cx, |this, cx| this.dialog_close(cx)).ok();
        });
    }

    /// The header's pin button: the room's pinned messages.
    pub fn open_pinned(&mut self, cx: &mut Context<Self>) {
        let (Some(session), Some(room)) = (self.session.clone(), self.selected.clone()) else {
            return;
        };
        let dialog = cx.new(|cx| PinnedDialog::new(session, room, cx));
        cx.subscribe(&dialog, |this, _, _: &Closed, cx| this.dialog_leave(cx))
            .detach();
        cx.subscribe(&dialog, |this, _, _: &PinsChanged, cx| {
            this.refresh_pinned(cx)
        })
        .detach();
        self.dialog_open(Dialog::Pinned(dialog), cx);
    }

    /// The hover bar's bin: asks first, unless Shift skipped the question.
    pub fn delete_message(&mut self, message: Message, skip_asking: bool, cx: &mut Context<Self>) {
        if skip_asking {
            self.delete_with_undo(message, cx);
        } else {
            self.ask_to_delete(message, cx);
        }
    }

    fn ask_to_delete(&mut self, message: Message, cx: &mut Context<Self>) {
        self.dialog_open(
            Dialog::Confirm(
                confirm_delete(),
                ConfirmAction::DeleteMessage(Box::new(message)),
            ),
            cx,
        );
    }

    /// Deletes a message undoably: it goes now, for good once its toast has.
    fn delete_with_undo(&mut self, message: Message, cx: &mut Context<Self>) {
        let Some((timeline, Some(handle))) = self.active_timeline(cx) else {
            return;
        };
        timeline.update(cx, |timeline, _| timeline.hide(&message.unique_id));
        self.undoable(
            ts("Message deleted"),
            PendingUndo::Delete {
                timeline: timeline.downgrade(),
                handle,
                message,
            },
            cx,
        );
    }

    /// Shows `text` with an Undo button; once it has gone the action is
    /// done for good. The caller has already made it look done.
    pub fn undoable(&mut self, text: &str, pending: PendingUndo, cx: &mut Context<Self>) {
        let id = self.toasts.push(text, true);
        self.pending.insert(id, pending);
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_secs(UNDO_SECS))
                .await;
            this.update(cx, |this, cx| {
                this.commit(id, cx);
                this.dismiss_toast(id, cx);
            })
            .ok();
        })
        .detach();
    }

    /// The Undo button of a toast.
    pub fn undo_toast(&mut self, id: u32, cx: &mut Context<Self>) {
        match self.pending.remove(&id) {
            Some(PendingUndo::Delete {
                timeline, message, ..
            }) => {
                if let Some(timeline) = timeline.upgrade() {
                    timeline.update(cx, |timeline, cx| timeline.show(&message.unique_id, cx));
                }
            }
            Some(PendingUndo::Leave(room)) => {
                self.hidden_rooms.remove(room.as_str());
            }
            None => {}
        }
        self.dismiss_toast(id, cx);
    }

    /// The toast ran out: the action is done for good.
    fn commit(&mut self, id: u32, cx: &mut Context<Self>) {
        match self.pending.remove(&id) {
            Some(PendingUndo::Delete {
                timeline,
                handle,
                message,
            }) => {
                let redacting = handle.redact(message.id.clone());
                cx.spawn(async move |this, cx| {
                    let result = redacting.await;
                    this.update(cx, |this, cx| {
                        if let Err(err) = result {
                            this.fail("delete", &err.to_string(), cx);
                        }
                        if let Some(timeline) = timeline.upgrade() {
                            timeline
                                .update(cx, |timeline, cx| timeline.show(&message.unique_id, cx));
                        }
                    })
                    .ok();
                })
                .detach();
            }
            Some(PendingUndo::Leave(room)) => {
                if let Some(session) = self.session.clone() {
                    let leaving = session.leave_room(room.clone());
                    cx.spawn(async move |this, cx| {
                        let result = leaving.await;
                        this.update(cx, |this, cx| {
                            if let Err(err) = result {
                                this.fail("leave", &err.to_string(), cx);
                            }
                            this.hidden_rooms.remove(room.as_str());
                            cx.notify();
                        })
                        .ok();
                    })
                    .detach();
                }
            }
            None => {}
        }
    }

    pub fn dialog_focus(&mut self, cx: &mut Context<Self>) -> FocusHandle {
        self.dialog_focus
            .get_or_insert_with(|| cx.focus_handle())
            .clone()
    }

    pub fn menu_focus(&mut self, cx: &mut Context<Self>) -> FocusHandle {
        self.menu_focus
            .get_or_insert_with(|| cx.focus_handle())
            .clone()
    }
}

// ---- drawing --------------------------------------------------------------

/// The space kept below a dialog, and above it in a short window.
pub(crate) const MODAL_MARGIN: f32 = 40.0;

/// Where a dialog starts: near the top of a tall window, the margin in a short one.
fn modal_top(window: &Window) -> f32 {
    let height = f32::from(window.viewport_size().height);
    if height < 800.0 {
        MODAL_MARGIN
    } else {
        0.15 * height
    }
}

/// `.overlay`: the dimmed window, the dialog near the top.
pub(crate) fn overlay(
    window: &Window,
    cx: &mut gpui::App,
    content: AnyElement,
    close: impl Fn(&mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let trap = crate::tab::trap(cx);
    let top = modal_top(window);
    // One close for the layer's Escape, its backdrop and the box's X (#299): a
    // modal gets all three by being drawn through here, none by its own code.
    // The focus goes back to the shell's root the moment it closes, not at the next
    // render (#302): a key arriving in between found the gone layer focused and no
    // handler at all.
    let close = Rc::new(close);
    let close: Rc<dyn Fn(&mut Window, &mut gpui::App)> = Rc::new(move |window, cx| {
        // The dim and the box fade out first (#1029); a second Esc or click meanwhile is ignored.
        let close = close.clone();
        crate::motion::leave(window, cx, "overlay", move |window, cx| {
            close(window, cx);
            if let Some(root) = cx
                .try_global::<crate::shell::RootFocus>()
                .map(|r| r.0.clone())
            {
                window.focus(&root);
            }
        });
    });
    cx.set_global(ModalClose(close.clone()));
    // Keys reach the layer only while focus is inside it: painted with the layer, so
    // a layer that has gone never takes the focus back.
    let focus_in = {
        let trap = trap.clone();
        canvas(
            |_, _, _| (),
            move |_, _, window, cx| {
                if trap.contains_focused(window, cx) {
                    return;
                }
                // Nothing held (or the shell's root): the layer takes the keys now. Something
                // else held: a dialog's own box, focused as it is built, is not inside in the
                // last drawn frame this reads, so it is looked at again after this frame
                // (taking the focus from it made the first Tab only go on from the layer to
                // the first box, #362).
                let root = cx
                    .try_global::<crate::shell::RootFocus>()
                    .map(|r| r.0.clone());
                if window
                    .focused(cx)
                    .is_none_or(|held| root.as_ref() == Some(&held))
                {
                    window.focus(&trap);
                } else {
                    let trap = trap.clone();
                    window.on_next_frame(move |window, cx| {
                        if !trap.contains_focused(window, cx) {
                            window.focus(&trap);
                        }
                    });
                }
            },
        )
        .size_0()
    };
    let layer = div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .flex()
        .justify_center()
        .items_start()
        .pt(px(top))
        .pb(px(MODAL_MARGIN))
        .bg(rgba(0x0000008c))
        .track_focus(&trap)
        // While it fades out the layer lets clicks and keys through to what is under it (#1029).
        .when(crate::motion::leaving("overlay").is_none(), |d| {
            d.occlude()
                .on_key_down({
                    let trap = trap.clone();
                    let close = close.clone();
                    move |event, window, cx| {
                        if crate::tab::on_key(event, Some(&trap), window, cx) {
                            cx.stop_propagation();
                        } else if event.keystroke.key == "escape" {
                            cx.stop_propagation();
                            close(window, cx);
                        }
                    }
                })
                .on_mouse_down(MouseButton::Left, move |_, window, cx| close(window, cx))
        })
        .child(content)
        .child(focus_in);
    // The dim and the dialog fade in together, the dialog rising a few pixels into its place.
    let handed = crate::motion::handed_off();
    let layer = crate::motion::appear(layer, "overlay-in", move |el, t| {
        if let Some(gone) = crate::motion::leaving("overlay") {
            el.opacity(1.0 - gone)
        } else if handed {
            el
        } else {
            el.opacity(t).pt(px(top + 12.0 * (1.0 - t)))
        }
    })
    .e2e("div", "overlay");
    deferred(layer).with_priority(20).into_any_element()
}

/// The motion probe's key for a toast fading out (a constant, not a literal: the i18n scan reads `note("..")` as a label).
const TOAST_OUT: &str = "toast-out";

const MODAL_CLOSE: f32 = 24.0;

/// The close X of every modal (#222): top right, tooltip "Close (Esc)". One
/// component so a modal cannot go without; `on_click` closes the modal.
pub(crate) fn modal_close(
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    // A circle on the dialog corner's own cap (its radius is RADIUS_XL), so the 24 px button sits
    // 4 px from both edges (#505).
    let inset = theme::end_cap_inset(theme::RADIUS_XL, MODAL_CLOSE);
    modal_close_at(inset, inset, on_click)
}

/// [`modal_close`] at another place (the image viewer's is outside its picture).
pub(crate) fn modal_close_at(
    top: f32,
    right: f32,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    use crate::tooltip::TipExt as _;
    div()
        .id("modal-close")
        .absolute()
        .top(px(top))
        .right(px(right))
        .size(px(MODAL_CLOSE))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .cursor_pointer()
        .text_color(rgb(theme::text_muted()))
        .hover(|s| s.bg(rgba(theme::bg_hover())).text_color(rgb(theme::text())))
        .child(icon("x", 16.0))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(on_click)
        .tip(t("Close (Esc)"))
        .e2e("button", "modal-close ghost")
        .attr("title", "Close")
}

/// The close of the modal [`overlay`] drew last.
struct ModalClose(Rc<dyn Fn(&mut Window, &mut gpui::App)>);

impl gpui::Global for ModalClose {}

/// The X of a [`dialog_box`]: the close of the overlay it sits in.
fn overlay_close(window: &mut Window, cx: &mut gpui::App) {
    if let Some(ModalClose(close)) = cx.try_global::<ModalClose>() {
        let close = close.clone();
        window.defer(cx, move |window, cx| close(window, cx));
    }
}

/// `.message-dialog`: the box.
pub(crate) fn dialog_box() -> Div {
    div()
        .relative()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .w(px(440.0))
        .max_w(relative(0.9))
        .max_h(relative(1.0))
        .p(px(20.0))
        .rounded(px(theme::RADIUS_XL))
        .bg(theme::solid_sidebar())
        .shadow_lg()
        .text_color(rgb(theme::text()))
        .line_height(relative(theme::LINE_HEIGHT))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(modal_close(|_, window, cx| overlay_close(window, cx)))
}

pub(crate) fn heading(text: &str) -> impl IntoElement {
    div()
        .text_size(px(1.1 * theme::REM))
        .font_weight(FontWeight::BOLD)
        .child(text.to_owned())
        .e2e("h2", "")
        .text(text)
}

pub(crate) fn muted(text: &str, class: &str) -> impl IntoElement {
    div()
        .text_color(rgb(theme::text_muted()))
        .child(text.to_owned())
        .e2e("p", class)
        .text(text)
}

/// A button of a dialog: danger is a red block, others plain text.
pub(crate) fn dialog_button(
    id: impl Into<SharedString>,
    label: &str,
    danger: bool,
) -> Stateful<Div> {
    let id: SharedString = id.into();
    div()
        .id(ElementId::from(id))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .rounded(px(theme::RADIUS))
        .when(danger, |d| {
            d.bg(rgb(theme::danger()))
                .text_color(rgb(theme::on_danger()))
                .px(px(14.0))
                .py(px(8.0))
        })
        .when(!danger, |d| d.px(px(6.0)).py(px(1.0)))
        .child(label.to_owned())
        .tabbable()
}

pub(crate) fn actions(buttons: Vec<AnyElement>) -> impl IntoElement {
    div()
        .flex()
        .gap(px(8.0))
        .my(px(12.0))
        .children(buttons)
        .e2e("div", "settings-actions")
}

/// Whatever dialog is open, drawn over the window.
pub fn render_dialog(
    shell: &mut Shell,
    window: &mut Window,
    cx: &mut Context<Shell>,
) -> Option<AnyElement> {
    let focus = shell.dialog_focus(cx);
    if std::mem::take(&mut shell.take_dialog_focus) {
        match &shell.dialog {
            Some(
                Dialog::Confirm(..)
                | Dialog::Reactions(_)
                | Dialog::LongMessage(_)
                | Dialog::Help
                | Dialog::About,
            ) => window.focus(&focus),
            _ => {}
        }
    }
    let dialog = shell.dialog.as_ref()?;
    let close = {
        let shell = cx.weak_entity();
        move |_: &mut Window, cx: &mut gpui::App| {
            shell.update(cx, |this, cx| this.dialog_close(cx)).ok();
        }
    };
    match dialog {
        Dialog::Confirm(confirm, action) => {
            let (confirm, action) = (confirm.clone(), action.clone());
            if let Some(prompt) = open_prompt(shell, &action, &focus, cx) {
                return Some(overlay(window, cx, prompt, close));
            }
            let opens_room = matches!(
                action,
                ConfirmAction::OpenRoom(_) | ConfirmAction::OpenWelcome(_)
            );
            let go = {
                let action = action.clone();
                cx.listener(move |this, _: &gpui::ClickEvent, _, cx| {
                    this.confirmed(action.clone(), cx)
                })
            };
            let boxed = dialog_box()
                .id("confirm-dialog")
                .track_focus(&focus)
                .on_key_down(cx.listener({
                    let action = action.clone();
                    move |this, event: &gpui::KeyDownEvent, _, cx| match event
                        .keystroke
                        .key
                        .as_str()
                    {
                        "enter" => this.confirmed(action.clone(), cx),
                        _ => {}
                    }
                }))
                .child(heading(&confirm.title))
                .child(muted(&confirm.body, "muted"))
                .child(actions(vec![
                    dialog_button("confirm-cancel", ts("Cancel"), false)
                        .text_color(rgb(theme::text()))
                        .on_click(cx.listener(|this, _, _, cx| this.dialog_leave(cx)))
                        .e2e("button", "secondary confirm-cancel")
                        .text(t("Cancel"))
                        .into_any_element(),
                    dialog_button("confirm-go", &confirm.confirm, true)
                        .when(opens_room, |d| {
                            d.bg(rgb(theme::accent()))
                                .text_color(rgb(theme::on_accent()))
                        })
                        .on_click(go)
                        .e2e(
                            "button",
                            if opens_room {
                                "primary confirm-go"
                            } else {
                                "danger confirm-go"
                            },
                        )
                        .text(confirm.confirm.clone())
                        .into_any_element(),
                ]))
                .e2e("div", "message-dialog confirm-dialog")
                .attr("role", "alertdialog")
                .focusable(&focus);
            Some(overlay(window, cx, boxed.into_any_element(), close))
        }
        Dialog::LongMessage(row) => {
            let shell = cx.weak_entity();
            let links: crate::message::LinkHandler =
                std::rc::Rc::new(move |url: &str, cx: &mut gpui::App| {
                    let url = url.to_owned();
                    shell.update(cx, |this, cx| this.open_link(&url, cx)).ok();
                });
            let blocks = crate::streamer::pills(&row.blocks);
            let text = crate::view_model::rich::text_of(&blocks);
            let copy = text.clone();
            let base = crate::message::Base {
                color: theme::text(),
                italic: false,
            };
            let boxed = dialog_box()
                .id("long-message-dialog")
                .track_focus(&focus)
                .w(px(900.0))
                .h(relative(1.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .pr(px(32.0))
                        .child(heading(&row.message.sender_name))
                        .child(
                            div()
                                .text_size(px(0.8 * theme::REM))
                                .text_color(rgb(theme::text_faint()))
                                .child(row.time.clone()),
                        )
                        .child(
                            dialog_button("long-message-copy", ts("Copy"), false)
                                .text_color(rgb(theme::text_muted()))
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()));
                                }))
                                .e2e("button", "long-message-copy ghost")
                                .text(t("Copy")),
                        ),
                )
                .child(
                    div()
                        .id("long-message-body")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .child(
                            crate::message::blocks_el(&blocks, "long", base, &links)
                                .e2e("div", "long-message-text")
                                .text(text),
                        ),
                )
                .e2e("div", "message-dialog long-message-dialog");
            Some(overlay(window, cx, boxed.into_any_element(), close))
        }
        Dialog::Reactions(message) => {
            let boxed = dialog_box()
                .id("reactions-dialog")
                .track_focus(&focus)
                .child(heading(ts("Reactions")))
                .when(message.reactions.is_empty(), |d| {
                    d.child(muted("No reactions yet.", "muted"))
                })
                .children(message.reactions.iter().map(|reaction| {
                    div()
                        .flex()
                        .items_baseline()
                        .gap(px(12.0))
                        .child(
                            div()
                                .text_size(px(1.2 * theme::REM))
                                .child(reaction.key.clone())
                                .e2e("span", "reaction-key")
                                .text(reaction.key.clone()),
                        )
                        .child(
                            div()
                                .flex()
                                .text_color(rgb(theme::text_muted()))
                                .text_size(px(0.9 * theme::REM))
                                .children(reaction.senders.iter().enumerate().map(|(i, sender)| {
                                    let name = crate::streamer::name(sender.localpart());
                                    let shown = if i > 0 {
                                        format!(", {name}")
                                    } else {
                                        name.clone()
                                    };
                                    div()
                                        .child(shown)
                                        .e2e("span", "")
                                        .attr("title", crate::streamer::id(sender.as_str()))
                                        .text(name)
                                }))
                                .e2e("span", "reaction-senders"),
                        )
                        .e2e("div", "reaction-row")
                }))
                .e2e("div", "message-dialog reactions-dialog")
                .focusable(&focus);
            Some(overlay(window, cx, boxed.into_any_element(), close))
        }
        Dialog::Report(entity) => Some(entity.clone().into_any_element()),
        Dialog::Pinned(entity) => Some(entity.clone().into_any_element()),
        Dialog::Room(entity) => Some(entity.clone().into_any_element()),
        Dialog::CallInvite(entity) => Some(entity.clone().into_any_element()),
        Dialog::ScreenPicker(entity) => Some(entity.clone().into_any_element()),
        Dialog::ModView(entity) => Some(entity.clone().into_any_element()),
        Dialog::Help => {
            let help_scroll = shell.help_scroll.clone();
            let boxed = dialog_box()
                .id("help-dialog")
                .track_focus(&focus)
                .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
                    let key = event.keystroke.key.as_str();
                    let vim = crate::vim::enabled() && !event.keystroke.modifiers.modified();
                    let page = f32::from(this.help_scroll.bounds().size.height) * 0.9;
                    let by = match key {
                        "down" => 40.0,
                        "up" => -40.0,
                        "pagedown" | "space" => page,
                        "pageup" => -page,
                        "j" if vim => 40.0,
                        "k" if vim => -40.0,
                        _ => return,
                    };
                    let max = f32::from(this.help_scroll.max_offset().height);
                    let mut offset = this.help_scroll.offset();
                    offset.y = px((f32::from(offset.y) - by).clamp(-max, 0.0));
                    this.help_scroll.set_offset(offset);
                    cx.notify();
                }))
                .w(px(880.0))
                .max_h(px(680.0_f32.min(
                    f32::from(window.viewport_size().height) - modal_top(window) - MODAL_MARGIN,
                )))
                .child(heading(ts("Keyboard shortcuts")))
                .child(actions(vec![
                    crate::settings::button(
                        "help-report-bug",
                        "Report a bug",
                        crate::view_model::verification::Kind::Primary,
                        "report-bug",
                    )
                    .child(icon("bug", 16.0).text_color(rgb(theme::on_accent_solid())))
                    .child(t("Report a bug"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        let inputs = crate::diagnostics::Inputs {
                            session: this.session.as_ref(),
                            encryption: None,
                        };
                        let report = crate::diagnostics::full(window, cx, &inputs);
                        let url = morpheus_core::bug_report_url_with(
                            env!("CARGO_PKG_VERSION"),
                            &crate::data_dir(),
                            &report.text_within(2200),
                        );
                        crate::shell::open_external(&url, cx);
                    }))
                    .e2e("a", "button primary report-bug")
                    .text(t("Report a bug"))
                    .into_any_element(),
                ]))
                .child(
                    div()
                        .id("help-body")
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .track_scroll(&help_scroll)
                        .children(
                            crate::view_model::hotkeys::GROUPS
                                .iter()
                                .map(|(group, rows)| help_group(group, rows)),
                        )
                        .child({
                            let on = crate::vim::enabled();
                            div()
                                .flex()
                                .flex_col()
                                .when(!on, |d| d.opacity(0.4))
                                .children(
                                    crate::view_model::hotkeys::VIM_GROUPS
                                        .iter()
                                        .map(|(group, rows)| help_group(group, rows)),
                                )
                                .e2e("div", if on { "vim-keys on" } else { "vim-keys off" })
                        })
                        .e2e("div", "help-body")
                        .scrollable(std::rc::Rc::new(crate::e2e::HandleProbe(
                            help_scroll.clone(),
                        ))),
                )
                .child(
                    div()
                        .mt(px(10.0))
                        .child(crate::settings::pages::choice(
                            "help-vim-mode".into(),
                            "help-vim-mode",
                            "",
                            ts("Vim mode"),
                            crate::vim::enabled(),
                            true,
                            false,
                            cx.listener(|_, _, _, cx| {
                                crate::vim::set(&crate::data_dir(), !crate::vim::enabled());
                                cx.notify();
                            }),
                        ))
                        .e2e("div", "help-vim-switch"),
                )
                .e2e("div", "message-dialog help-dialog")
                .text(t("Keyboard shortcuts"))
                .focusable(&focus);
            Some(overlay(window, cx, boxed.into_any_element(), close))
        }
        Dialog::Preview(entity) => Some(entity.clone().into_any_element()),
        Dialog::JoinAddress(entity) => Some(entity.clone().into_any_element()),
        Dialog::Lightbox(entity) => Some(entity.clone().into_any_element()),
        Dialog::Video(entity) => Some(entity.clone().into_any_element()),
        Dialog::About => Some(crate::about::render(&focus, window, cx, close)),
    }
}

impl Shell {
    fn confirmed(&mut self, action: ConfirmAction, cx: &mut Context<Self>) {
        self.dialog_close(cx);
        match action {
            ConfirmAction::DeleteMessage(message) => self.delete_with_undo(*message, cx),
            ConfirmAction::SignOut => cx.emit(crate::shell::AccountEvent::SignOut),
            ConfirmAction::OpenRoom(room) => {
                self.opened_this_share.remember(room.as_str());
                self.ask_skipped |= std::mem::take(&mut self.ask_tick);
                if let Some(scope) = self.ask_scope.take()
                    && scope != self.scope
                {
                    self.set_scope(scope, cx);
                }
                self.open_room_now(room, cx);
            }
            ConfirmAction::OpenWelcome(space) => {
                self.opened_this_share.remember(space.as_str());
                self.ask_skipped |= std::mem::take(&mut self.ask_tick);
                self.show_welcome(space, cx);
            }
        }
    }
}

/// The corner's stack of toasts.
pub fn render_toasts(shell: &Shell, cx: &mut Context<Shell>) -> Option<AnyElement> {
    if shell.toasts.items.is_empty() {
        return None;
    }
    let stack = div()
        .absolute()
        .right(px(16.0))
        .bottom(px(theme::BOTTOM_H + 24.0))
        .flex()
        .flex_col()
        .gap(px(8.0))
        .max_w(px(360.0))
        .children(shell.toasts.items.iter().map(|toast| {
            let id = toast.id;
            let el = div()
                .id(ElementId::from(SharedString::from(format!("toast-{id}"))))
                .flex()
                .items_center()
                .gap(px(12.0))
                .px(px(14.0))
                .py(px(10.0))
                .rounded(px(theme::RADIUS))
                .bg(theme::fill_elevated())
                .border_l_4()
                .border_color(rgb(theme::danger()))
                .shadow_md()
                .text_size(px(0.9 * theme::REM))
                .text_color(rgb(theme::text()))
                .cursor_pointer()
                .occlude()
                .on_click(cx.listener(move |this, _, _, cx| this.dismiss_toast(id, cx)))
                .child(
                    div()
                        .flex_1()
                        .child(toast.text.clone())
                        .e2e("span", "toast-text")
                        .text(toast.text.clone()),
                )
                .when(toast.undo, |d| {
                    d.child(
                        underline_on_hover(
                            div()
                                .id(ElementId::from(SharedString::from(format!("undo-{id}"))))
                                .px(px(4.0))
                                .py(px(6.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(theme::accent()))
                                .cursor_pointer()
                                .child(t("Undo"))
                                .on_click(
                                    cx.listener(move |this, _, _, cx| this.undo_toast(id, cx)),
                                ),
                            SharedString::from(format!("undo-hover-{id}")),
                            theme::accent(),
                            7.0,
                        )
                        .e2e("button", "toast-undo")
                        .text(t("Undo")),
                    )
                });
            // Leaving (#1029): it fades and slides away; the entrance stops animating meanwhile.
            if let Some(since) = shell.leaving_toasts.get(&id) {
                let t = crate::motion::ease_out(
                    (since.elapsed().as_secs_f32() / crate::motion::EXIT.as_secs_f32()).min(1.0),
                );
                crate::motion::note(TOAST_OUT, t);
                return el
                    .opacity(1.0 - t)
                    .relative()
                    .left(px(24.0 * t))
                    .e2e("div", "toast")
                    .attr("role", "status")
                    .into_any_element();
            }
            crate::motion::slide_in(el, SharedString::from(format!("toast-in-{id}")), 24.0)
                .e2e("div", "toast")
                .attr("role", "status")
                .into_any_element()
        }))
        .e2e("div", "toast-layer")
        .attr("aria-live", "polite");
    Some(deferred(stack).with_priority(40).into_any_element())
}

// ---- report -----------------------------------------------------------------

/// "Report message": a reason, sent to the homeserver's admins.
pub struct ReportDialog {
    session: Session,
    room: OwnedRoomId,
    event_id: OwnedEventId,
    input: Entity<TextInput>,
    focus: FocusHandle,
    busy: bool,
    result: Option<Result<&'static str, String>>,
    take_focus: bool,
}

impl EventEmitter<Closed> for ReportDialog {}

impl ReportDialog {
    fn new(
        session: Session,
        room: OwnedRoomId,
        event_id: OwnedEventId,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| TextInput::new("reason", "Spam, abuse, …", false, "", cx).framed());
        cx.subscribe(&input, |this, _, _: &Submit, cx| this.submit(cx))
            .detach();
        Self {
            session,
            room,
            event_id,
            input,
            focus: cx.focus_handle(),
            busy: false,
            result: None,
            take_focus: true,
        }
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        if self.busy || matches!(self.result, Some(Ok(_))) {
            return;
        }
        self.busy = true;
        let reason = self.input.read(cx).value().to_owned();
        let reporting = self
            .session
            .report(self.room.clone(), self.event_id.clone(), reason);
        cx.spawn(async move |this, cx| {
            let result = reporting.await;
            this.update(cx, |this, cx| {
                this.busy = false;
                this.result = Some(match result {
                    Ok(()) => Ok(ts("Reported to the server admins.")),
                    Err(err) => Err(err.to_string()),
                });
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }
}

impl Render for ReportDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.take_focus) {
            self.input.read(cx).focus(window);
        }
        let reported = matches!(self.result, Some(Ok(_)));
        let mut buttons = Vec::new();
        if !reported {
            buttons.push(
                dialog_button("report-send", ts("Report"), true)
                    .when(self.busy, |d| d.opacity(0.6))
                    .on_click(cx.listener(|this, _, _, cx| this.submit(cx)))
                    .e2e("button", "danger")
                    .attr("type", "submit")
                    .text(t("Report"))
                    .into_any_element(),
            );
        }
        buttons.push(
            dialog_button("report-close", ts("Close"), false)
                .text_color(rgb(theme::text()))
                .on_click(cx.listener(|_, _, _, cx| cx.emit(Closed)))
                .e2e("button", "secondary")
                .attr("type", "button")
                .text(t("Close"))
                .into_any_element(),
        );
        let boxed = dialog_box()
            .id("report-dialog")
            .track_focus(&self.focus)
            .child(heading(ts("Report message")))
            .child(muted(
                "Tell the homeserver admins what is wrong with this message.",
                "muted",
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .text_size(px(0.85 * theme::REM))
                    .text_color(rgb(theme::text_muted()))
                    .child(t("Reason"))
                    .child(
                        div()
                            .text_size(px(theme::REM))
                            .text_color(rgb(theme::text()))
                            .child(self.input.clone()),
                    )
                    .e2e("label", "")
                    .text(t("Reason")),
            )
            .children(match &self.result {
                Some(Ok(text)) => Some(
                    div()
                        .text_color(rgb(theme::ok()))
                        .child(*text)
                        .e2e("p", "ok")
                        .text(*text)
                        .into_any_element(),
                ),
                Some(Err(text)) => Some(
                    div()
                        .text_color(rgb(theme::danger()))
                        .child(text.clone())
                        .e2e("p", "error")
                        .text(text.clone())
                        .into_any_element(),
                ),
                None => None,
            })
            .child(actions(buttons))
            .e2e("form", "message-dialog report-dialog")
            .focusable(&self.focus);
        let this = cx.weak_entity();
        overlay(window, cx, boxed.into_any_element(), {
            move |_, cx| {
                this.update(cx, |_, cx| cx.emit(Closed)).ok();
            }
        })
    }
}

// ---- pinned ----------------------------------------------------------------

/// The room's pinned messages, with unpin for each.
pub struct PinnedDialog {
    session: Session,
    room: OwnedRoomId,
    list: Option<Result<Vec<PinnedMessage>, String>>,
    focus: FocusHandle,
    take_focus: bool,
}

impl EventEmitter<Closed> for PinnedDialog {}
impl EventEmitter<PinsChanged> for PinnedDialog {}

impl PinnedDialog {
    fn new(session: Session, room: OwnedRoomId, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            session,
            room,
            list: None,
            focus: cx.focus_handle(),
            take_focus: true,
        };
        this.load(cx);
        this.watch(cx);
        this
    }

    /// Keeps the list live: while the dialog is open the room's pinned ids are
    /// read again every second (a local read), and a change, a pin made in
    /// the meantime here or from another client, loads the list again.
    fn watch(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(700))
                    .await;
                let Ok(reading) = this.update(cx, |this, _| {
                    this.session.pinned_event_ids(this.room.clone())
                }) else {
                    return;
                };
                let Ok(ids) = reading.await else { continue };
                let changed = this
                    .update(cx, |this, cx| {
                        let shown: Option<Vec<OwnedEventId>> = match &this.list {
                            Some(Ok(list)) => {
                                Some(list.iter().map(|m| m.event_id.clone()).collect())
                            }
                            _ => None,
                        };
                        if shown.as_ref() != Some(&ids) {
                            this.load(cx);
                            return true;
                        }
                        false
                    })
                    .unwrap_or(false);
                if changed {
                    this.update(cx, |_, cx| cx.emit(PinsChanged)).ok();
                }
            }
        })
        .detach();
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let reading = self.session.pinned_messages(self.room.clone());
        cx.spawn(async move |this, cx| {
            let list = reading.await.map_err(|err| err.to_string());
            this.update(cx, |this, cx| {
                this.list = Some(list);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn unpin(&mut self, event_id: OwnedEventId, cx: &mut Context<Self>) {
        let unpinning = self.session.pin(self.room.clone(), event_id, false);
        cx.spawn(async move |this, cx| {
            if let Err(err) = unpinning.await {
                eprintln!("morpheus-desktop: unpin: {err}");
            }
            this.update(cx, |this, cx| {
                this.load(cx);
                cx.emit(PinsChanged);
            })
            .ok();
        })
        .detach();
    }
}

impl Render for PinnedDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.take_focus) {
            window.focus(&self.focus);
        }
        let mut boxed = dialog_box()
            .id("pinned-dialog")
            .track_focus(&self.focus)
            .child(heading(ts("Pinned messages")));
        match &self.list {
            None => {}
            Some(Err(err)) => {
                boxed = boxed.child(
                    div()
                        .text_color(rgb(theme::danger()))
                        .child(err.clone())
                        .e2e("p", "error")
                        .text(err.clone()),
                );
            }
            Some(Ok(list)) if list.is_empty() => {
                boxed = boxed.child(muted(
                    "Nothing pinned yet. Right-click a message to pin it.",
                    "muted",
                ));
            }
            Some(Ok(list)) => {
                for item in list.iter().rev() {
                    let event_id = item.event_id.clone();
                    boxed = boxed.child(
                        div()
                            .flex()
                            .items_start()
                            .gap(px(8.0))
                            .px(px(10.0))
                            .py(px(8.0))
                            .rounded(px(theme::RADIUS))
                            .bg(theme::fill_elevated())
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .children(item.sender.as_ref().map(|sender| {
                                        div()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(sender.localpart().to_owned())
                                            .e2e("span", "sender")
                                            .text(sender.localpart().to_owned())
                                    }))
                                    .child(
                                        div()
                                            .child(item.body.clone())
                                            .e2e("p", "body")
                                            .text(item.body.clone()),
                                    )
                                    .e2e("div", "pinned-main"),
                            )
                            .child(
                                div()
                                    .id(ElementId::from(SharedString::from(format!(
                                        "unpin-{}",
                                        item.event_id
                                    ))))
                                    .cursor_pointer()
                                    .text_color(rgb(theme::text_muted()))
                                    .child("✕")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.unpin(event_id.clone(), cx)
                                    }))
                                    .e2e("button", "ghost")
                                    .attr("title", "Unpin")
                                    .text("✕"),
                            )
                            .e2e("div", "pinned-item"),
                    );
                }
            }
        }
        let boxed = boxed
            .e2e("div", "message-dialog pinned-dialog")
            .focusable(&self.focus);
        let this = cx.weak_entity();
        overlay(window, cx, boxed.into_any_element(), move |_, cx| {
            this.update(cx, |_, cx| cx.emit(Closed)).ok();
        })
    }
}

/// One group of the shortcuts dialog: its name, then a row per shortcut.
fn help_group(group: &str, rows: &[(&str, &str)]) -> impl IntoElement {
    let is_vim = group.starts_with("Vim");
    div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(
            div()
                .mt(px(8.0))
                .text_size(px(0.75 * theme::REM))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(theme::text_faint()))
                .child(group.to_string())
                .e2e("h3", "")
                .text(group.to_string()),
        )
        .children(rows.iter().map(|(keys, what)| {
            div()
                .flex()
                .gap(px(12.0))
                .child(
                    div()
                        .w(px(200.0))
                        .flex_none()
                        .child(keys_el(keys, is_vim)),
                )
                .child(
                    div()
                        .text_color(rgb(theme::text_muted()))
                        .child(what.to_string())
                        .e2e("span", "")
                        .text(what.to_string()),
                )
                .e2e("div", "help-row")
        }))
        .e2e("section", "help-group")
}

/// The key caps for `text` (a shortcut like "Ctrl+Shift+L" or "j k"): variants separated
/// by ` / `, alternatives by ` or `, and keys by `+` or space.
fn keys_el(text: &str, is_vim: bool) -> impl IntoElement {
    let variants: Vec<String> = text.split(" / ").map(|s| s.to_owned()).collect();
    div()
        .flex()
        .flex_wrap()
        .gap_x(px(8.0))
        .gap_y(px(4.0))
        .children(variants.into_iter().enumerate().map(|(i, v)| {
            let mut el = div().flex().items_center().gap(px(2.0));
            if i > 0 {
                el = el.child(div().text_color(rgb(theme::text_faint())).child("/"));
            }
            let alternatives: Vec<String> = v.split(" or ").map(|s| s.to_owned()).collect();
            el.children(alternatives.into_iter().enumerate().map(move |(j, alt)| {
                let mut ael = div().flex().items_center().gap(px(2.0));
                if j > 0 {
                    ael = ael.child(div().text_color(rgb(theme::text_faint())).child("or"));
                }
                // Vim keys are always space-separated; others use + (but + itself can be a key).
                let keys: Vec<String> = if is_vim {
                    alt.split(' ')
                        .filter(|s| !s.is_empty())
                        .map(|s| s.to_owned())
                        .collect()
                } else if alt.contains('+') && alt != "+" {
                    alt.split('+').map(|s| s.to_owned()).collect()
                } else {
                    vec![alt.to_owned()]
                };
                ael.children(keys.into_iter().map(|k| key_cap(SharedString::from(k), None)))
            }))
        }))
}

/// A shortcut as a small key cap (the Jump to present pill's, the open
/// prompt's): on a coloured fill (`Some(fill)`) the cap's text and edge are
/// the colour that reads on it, over a wash of the opposite one; else the theme's edge and hover tokens.
pub(crate) fn key_cap(label: impl Into<SharedString>, on_fill: Option<u32>) -> impl IntoElement {
    key_cap_in(label, on_fill, None)
}

/// A key cap on `fill` in a pill whose fill is `hover_fill` while the pointer is over
/// `group` (the pill): the cap follows it, so it reads in both states.
pub(crate) fn key_cap_hover(
    label: impl Into<SharedString>,
    fill: u32,
    hover_fill: u32,
    group: &'static str,
) -> impl IntoElement {
    key_cap_in(label, Some(fill), Some((hover_fill, group)))
}

fn key_cap_in(
    label: impl Into<SharedString>,
    on_fill: Option<u32>,
    hover: Option<(u32, &'static str)>,
) -> impl IntoElement {
    let label: SharedString = label.into();
    let cap = div()
        .px(px(5.0))
        .rounded(px(theme::RADIUS_SM))
        .border_1()
        .text_size(px(0.7 * theme::REM))
        .font_weight(FontWeight::BOLD)
        .child(label.clone());
    let cap = match on_fill {
        Some(fill) => {
            let c = crate::view_model::theme::cap_on(fill);
            cap.text_color(rgb(c.text))
                .border_color(rgba(c.border))
                .bg(rgba(c.bg))
        }
        None => cap
            .border_color(rgba(theme::edge()))
            .bg(rgba(theme::bg_hover())),
    };
    let cap = match hover {
        Some((hover_fill, group)) => {
            let h = crate::view_model::theme::cap_on(hover_fill);
            cap.group_hover(group, move |s| {
                s.text_color(rgb(h.text))
                    .border_color(rgba(h.border))
                    .bg(rgba(h.bg))
            })
        }
        None => cap,
    };
    cap.e2e("kbd", "key-cap").text(label.to_string())
}

/// The streamer mode question before another room (or server) opens while the
/// screen is shared: the headline names where, with its picture inline; a
/// switch turns streamer mode off (and opens it); Cancel, "Don't ask again
/// during this stream" and Open are at the bottom, Esc and Enter their keys.
fn open_prompt(
    shell: &Shell,
    action: &ConfirmAction,
    focus: &FocusHandle,
    cx: &mut Context<Shell>,
) -> Option<AnyElement> {
    let (shown, mark): (String, AnyElement) = match action {
        ConfirmAction::OpenRoom(id) => {
            let room = shell.rooms.iter().find(|room| room.id == *id)?;
            if room.is_dm {
                let title = crate::streamer::room_title(&shell.nicknames, room);
                (
                    title.clone(),
                    crate::media::avatar(shell.picture(&room.avatar, 32), &title, 28.0, None)
                        .into_any_element(),
                )
            } else {
                (
                    room.name.clone(),
                    crate::room_list::channel_glyph(room.is_voice),
                )
            }
        }
        ConfirmAction::OpenWelcome(space) => {
            let server = shell.rooms.iter().find(|room| room.id == *space)?;
            (
                server.name.clone(),
                crate::media::avatar(
                    shell.picture(&server.avatar, 32),
                    &server.name,
                    28.0,
                    Some(theme::RADIUS_SM),
                )
                .into_any_element(),
            )
        }
        _ => return None,
    };
    let go = {
        let action = action.clone();
        cx.listener(move |this, _: &gpui::ClickEvent, _, cx| this.confirmed(action.clone(), cx))
    };
    let skip = {
        let action = action.clone();
        cx.listener(move |this, _: &gpui::ClickEvent, _, cx| {
            this.ask_tick = true;
            this.confirmed(action.clone(), cx)
        })
    };
    let off = {
        let action = action.clone();
        cx.listener(move |this, _: &gpui::ClickEvent, _, cx| {
            let settings = crate::streamer::turn_off();
            if let Err(err) = settings.save(&crate::data_dir()) {
                eprintln!("morpheus-desktop: saving the streamer mode setting: {err}");
            }
            crate::streamer::set_settings(settings);
            this.streamer_changed(cx);
            this.confirmed(action.clone(), cx)
        })
    };
    let headline = div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .text_size(px(1.6 * theme::REM))
        .font_weight(FontWeight::BOLD)
        .child(t("Open"))
        .child(mark.into_any_element())
        .child(
            div()
                .min_w_0()
                .truncate()
                .child(format!("{shown}?"))
                .e2e("span", "open-prompt-name")
                .text(format!("{shown}?")),
        )
        .e2e("h2", "open-prompt-title")
        .text(crate::view_model::i18n::tf(
            "Open %{shown}?",
            &[("shown", &shown.to_string())],
        ));
    let on = true;
    let switch = div()
        .id("open-prompt-streamer")
        .flex_none()
        .w(px(38.0))
        .h(px(20.0))
        .rounded_full()
        .p(px(2.0))
        .flex()
        .justify_end()
        .bg(rgb(theme::accent_solid()))
        .cursor_pointer()
        .on_click(off)
        .child(
            div()
                .size(px(16.0))
                .rounded_full()
                .bg(rgb(theme::on(theme::accent_solid()))),
        )
        .e2e("button", "open-prompt-switch")
        .attr("data-on", on.to_string());
    let toggle_row = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .text_color(rgb(theme::text_muted()))
                .child(icon("eye-off", 16.0))
                .child(t("Streamer mode is on"))
                .e2e("span", "open-prompt-streamer-label")
                .text(t("Streamer mode is on")),
        )
        .child(switch)
        .e2e("div", "open-prompt-streamer");
    let key_button = |id: &'static str| {
        div()
            .id(id)
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(14.0))
            .py(px(8.0))
            .rounded(px(theme::RADIUS))
            .cursor_pointer()
            .tabbable()
    };
    let cancel = key_button("confirm-cancel")
        .text_color(rgb(theme::text()))
        .hover(|s| s.bg(rgba(theme::bg_hover())))
        .child(t("Cancel"))
        .child(key_cap("Esc", None))
        .on_click(cx.listener(|this, _, _, cx| this.dialog_leave(cx)))
        .e2e("button", "secondary confirm-cancel")
        .text(t("Cancel"));
    let dont_ask = key_button("confirm-dont-ask")
        .text_color(rgb(theme::text_muted()))
        .hover(|s| s.bg(rgba(theme::bg_hover())))
        .child(t("Don't ask again during this stream"))
        .on_click(skip)
        .e2e("button", "secondary confirm-dont-ask")
        .text(t("Don't ask again during this stream"));
    let open = key_button("confirm-go")
        .bg(rgb(theme::accent()))
        .text_color(rgb(theme::on_accent()))
        .font_weight(FontWeight::SEMIBOLD)
        .child(t("Open"))
        .child(key_cap("Enter", Some(theme::accent())))
        .on_click(go)
        .e2e("button", "primary confirm-go")
        .text(t("Open"));
    let actions = div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .mt(px(8.0))
        .child(cancel)
        .child(div().flex_1())
        .child(dont_ask)
        .child(open)
        .e2e("div", "settings-actions open-prompt-actions");
    let boxed = dialog_box()
        .w(px(580.0))
        .id("confirm-dialog")
        .track_focus(focus)
        .on_key_down(cx.listener({
            let action = action.clone();
            move |this, event: &gpui::KeyDownEvent, _, cx| match event.keystroke.key.as_str() {
                "enter" => this.confirmed(action.clone(), cx),
                "escape" => this.dialog_leave(cx),
                _ => {}
            }
        }))
        .child(headline)
        .child(toggle_row)
        .child(actions)
        .e2e("div", "message-dialog confirm-dialog open-prompt")
        .attr("role", "alertdialog")
        .focusable(focus);
    Some(boxed.into_any_element())
}

/// "Copy selection" before "Copy text" when text of the message is selected (#273).
fn with_selection(
    mut items: Vec<crate::view_model::menu::MenuItem>,
    selected: Option<String>,
) -> Vec<crate::view_model::menu::MenuItem> {
    if let Some(text) = selected {
        let at = items
            .iter()
            .position(|i| i.label == ts("Copy text"))
            .unwrap_or(items.len());
        items.insert(
            at,
            crate::view_model::menu::MenuItem::new("Copy selection", MenuAction::CopyText(text)),
        );
    }
    items
}
