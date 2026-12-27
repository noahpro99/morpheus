//! The chat area (`crates/ui/src/components/shell.rs`, `ChatRoom`): a header
//! with the open room's name, its encryption state and topic; the timeline
//! (task 5) and composer (task 6) come later. With no room open, the
//! "Pick a room" placeholder.

use crate::view_model::i18n::t;
use crate::view_model::i18n::ts;
use gpui::{Context, ExternalPaths, FontWeight, IntoElement, div, prelude::*, px, rgb};

use crate::tooltip::TipExt as _;
use crate::{
    e2e::E2eExt as _, icons::icon, media::avatar, shell::Shell, theme,
    view_model::room_dialogs::RoomDialogKind,
};

pub fn render(shell: &Shell, window: &gpui::Window, cx: &mut Context<Shell>) -> impl IntoElement {
    let friends = shell.friends_page.clone().filter(|_| shell.friends_open);
    let welcome = shell
        .welcome
        .as_ref()
        .and_then(|id| shell.rooms.iter().find(|r| &r.id == id))
        .cloned();
    let body = match shell.current().filter(|_| friends.is_none()) {
        _ if welcome.is_some() => match &welcome {
            Some(space) => {
                let mut body = div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(crate::welcome::render(shell, cx, space));
                if shell.members_shown()
                    && let Some((id, members)) = &shell.welcome_members
                    && id == &space.id
                {
                    body = body.child(side_pane(members.clone().into_any_element(), false));
                }
                let header = div()
                    .flex()
                    .items_center()
                    .h(px(48.0))
                    .px(px(16.0))
                    .flex_none()
                    .child(div().flex_1())
                    .child(members_toggle(shell, cx))
                    .e2e("header", "chat-header");
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .child(header)
                    .child(body)
                    .into_any_element()
            }
            None => div().into_any_element(),
        },
        _ if friends.is_some() => friends
            .into_iter()
            .next()
            .map_or_else(|| div().into_any_element(), |page| page.into_any_element()),
        Some(room) if room.invited => crate::invites::invite_card(shell, cx, room),
        None if shell
            .preview
            .as_ref()
            .is_some_and(|p| Some(&p.id) == shell.selected.as_ref()) =>
        {
            match &shell.preview {
                Some(room) => crate::invites::join_card(shell, cx, room),
                None => div().into_any_element(),
            }
        }
        // A locked room: a lock screen, nothing of its content.
        Some(room) if crate::locks::is_locked(&room.id) => {
            crate::locks::lock_screen(shell, cx, room)
        }
        // A server's voice channel is all call: no top bar, only its chat
        // button in the corner.
        Some(room) if room.is_voice && !room.is_dm => {
            let mut chat = div().flex().flex_col().flex_1().min_h_0();
            if let Some((id, timeline)) = &shell.timeline
                && id == &room.id
            {
                chat = chat.child(timeline.clone());
            }
            if let Some((id, composer)) = &shell.composer
                && id == &room.id
            {
                chat = chat.child(composer.clone());
            }
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .child(crate::call_ui::voice_channel(
                    shell,
                    cx,
                    room,
                    Some(chat.into_any_element()),
                    window,
                ))
                .into_any_element()
        }
        // An open thread takes the room's whole area (#805): its own header
        // with a back arrow, the room itself waits under it as it was.
        Some(room)
            if shell
                .thread
                .as_ref()
                .is_some_and(|(id, _)| id == &room.id) =>
        {
            match &shell.thread {
                Some((_, thread)) => div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .child(thread.clone())
                    .into_any_element(),
                None => div().into_any_element(),
            }
        }
        Some(room) => {
            let mut header = header_left(shell, cx, room);
            // The rest of the header sits at the right: the room's menu, the
            // member list's toggle, the pinned messages.
            header = header.child(members_toggle(shell, cx));
            // Calls belong to DMs and voice channels, as in Discord.
            if room.is_dm {
                header = header.child(crate::call_ui::header_call_button(shell, cx, room));
            }
            let pins_colour = bar_colour(shell, "pin-toggle", theme::text_muted());
            header = header.child(
                div()
                    .id("pin-toggle")
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .px(px(8.0))
                    .h(px(28.0))
                    .rounded(px(theme::RADIUS_SM))
                    .text_size(px(0.85 * theme::REM))
                    .text_color(rgb(pins_colour))
                    .cursor_pointer()
                    .on_hover(bar_hover(cx, "pin-toggle"))
                    .child(icon("pin", 16.0).text_color(rgb(pins_colour)))
                    .on_click(cx.listener(|this, _, _, cx| this.open_pinned(cx)))
                    .tip(t("Pinned messages (Ctrl+P)"))
                    .e2e("button", "ghost pin-toggle")
                    .attr("title", "Pinned messages (Ctrl+P)")
                    .attr("data-color", format!("{pins_colour:06x}"))
                    .attr("data-bg", ""),
            );
            // The search box at the right end: it widens in place while it
            // has the caret or text; Enter shows the results in the side
            // column.
            if let Some(input) = &shell.search_input {
                const REST_W: f32 = 144.0;
                // Its glyph and clear button are inset evenly, the button rounded to match (#505).
                const SEARCH_R: f32 = theme::RADIUS_SM;
                const SEARCH_H: f32 = 28.0;
                const SEARCH_ICON: f32 = 16.0;
                const SEARCH_CLEAR: f32 = 22.0;
                const WIDE_W: f32 = 240.0;
                let (focused, text) = {
                    let input = input.read(cx);
                    (input.is_focused(window), input.value().to_owned())
                };
                let wide = focused || !text.is_empty();
                let was_wide = shell.search_was_wide.replace(wide);
                let target = if wide { WIDE_W } else { REST_W };
                let from = if wide { REST_W } else { WIDE_W };
                let target_input = input.clone();
                let clear_colour = bar_colour(shell, "search-clear", theme::text_muted());
                let mut bar = div()
                    .id(if wide {
                        "search-bar-wide"
                    } else {
                        "search-bar"
                    })
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(6.0))
                    .h(px(SEARCH_H))
                    .pl(px(8.0))
                    .pr(px(crate::motion::eased(
                        "search-bar-pr",
                        if text.is_empty() { theme::inset_in(SEARCH_H, SEARCH_ICON) } else { 0.0 },
                    )))
                    .rounded(px(SEARCH_R))
                    .bg(theme::fill_input())
                    .text_size(px(0.85 * theme::REM))
                    .text_color(rgb(theme::text()))
                    .overflow_hidden()
                    .cursor_text()
                    .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                        target_input.read(cx).focus(window);
                        cx.stop_propagation();
                    })
                    .child(div().flex_1().min_w_0().child(input.clone()))
                    .child(if text.is_empty() {
                        crate::motion::fade_in(
                        div()
                            .size(px(SEARCH_ICON))
                            .flex_none()
                            .child(icon("search", SEARCH_ICON).text_color(rgb(theme::text_muted()))),
                            "search-glyph-in",
                        )
                            .e2e("span", "search-glyph")
                            .into_any_element()
                    } else {
                        crate::motion::fade_in(
                        div()
                            .id("search-clear")
                            .flex()
                            .items_center()
                            .size(px(SEARCH_CLEAR))
                            .flex_none()
                            .justify_center()
                            .mr(px(theme::inset_in(SEARCH_H, SEARCH_CLEAR)))
                            .rounded(px(theme::inner_radius(
                                SEARCH_R,
                                theme::inset_in(SEARCH_H, SEARCH_CLEAR),
                            )))
                            .cursor_pointer()
                            .text_color(rgb(clear_colour))
                            .on_hover(bar_hover(cx, "search-clear"))
                            .child(icon("x", 16.0).text_color(rgb(clear_colour)))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.clear_search(cx);
                                this.focus_search(window, cx);
                            })),
                            "search-clear-in",
                        )
                            .e2e("button", "ghost search-clear")
                            .attr("title", "Clear search")
                            .attr(
                                "radius",
                                theme::radius_attr(theme::inner_radius(
                                    SEARCH_R,
                                    theme::inset_in(SEARCH_H, SEARCH_CLEAR),
                                )),
                            )
                            .attr("data-color", format!("{clear_colour:06x}"))
                            .attr("data-bg", "")
                            .into_any_element()
                    });
                header = header.child(if was_wide == wide && !wide {
                    bar.w(px(REST_W))
                        .e2e("div", "search-bar")
                        .attr("radius", theme::radius_attr(SEARCH_R))
                        .into_any_element()
                } else if was_wide == wide {
                    bar.w(px(WIDE_W))
                        .e2e("div", "search-bar")
                        .attr("radius", theme::radius_attr(SEARCH_R))
                        .into_any_element()
                } else {
                    use gpui::{Animation, AnimationExt as _};
                    bar = bar.w(px(from));
                    bar.with_animation(
                        if wide { "widen" } else { "narrow" },
                        Animation::new(std::time::Duration::from_millis(150))
                            .with_easing(gpui::ease_out_quint()),
                        move |el, delta| el.w(px(from + (target - from) * delta)),
                    )
                    .e2e("div", "search-bar")
                    .attr("radius", theme::radius_attr(SEARCH_R))
                    .into_any_element()
                });
            }
            // The messages and the message box; the member list beside them,
            // under the header, which runs over both.
            let mut content = div().flex().flex_col().flex_1().min_w_0().min_h_0();
            content = content.children(crate::call_ui::call_stage(shell, cx, &room.id, window));
            if let Some((id, timeline)) = &shell.timeline
                && id == &room.id
            {
                content = content.child(timeline.clone());
            }
            if let Some((id, composer)) = &shell.composer
                && id == &room.id
            {
                // The line where who is typing shows: room for it, empty here.
                if let Some((typing_room, typing)) = &shell.typing
                    && typing_room == &room.id
                {
                    content = content.child(typing.clone());
                } else {
                    content =
                        content.child(div().h(px(20.0)).flex_none().e2e("div", "typing empty"));
                }
                content = content.child(composer.clone());
            }
            // A room switch eases the new room in from a little dim over the old one fading out (the header, the messages, the
            // message box and the member list: nothing moves; input is not held up, the new room takes every pointer event).
            let ghost = shell
                .leaving_room
                .as_ref()
                .filter(|g| g.active() && g.summary.id != room.id)
                .map(|g| g.element(shell, cx));
            let dim = |el: gpui::Div, what: &str| {
                crate::motion::appear(
                    el,
                    gpui::SharedString::from(format!("chat-{what}-in-{}", room.id)),
                    |el, t| el.opacity(0.2 + 0.8 * t),
                )
            };
            let content = dim(content, "content");
            let mut body = div().flex().flex_1().min_h_0().child(content);
            // The side column: the search results, else the member list.
            let searching = shell.search.as_ref().is_some_and(|(id, _)| id == &room.id);
            let side = if let Some((id, search)) = &shell.search
                && id == &room.id
            {
                Some(search.clone().into_any_element())
            } else if shell.members_shown()
                && let Some((id, members)) = &shell.members
                && id == &room.id
            {
                Some(members.clone().into_any_element())
            } else {
                None
            };
            let side_in = crate::motion::arrives_late("side-pane", side.is_some());
            if let Some(side) = side {
                body = body.child(dim(side_pane(side, searching).opacity(side_in), "side"));
            }
            let live = div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .when(ghost.is_some(), |d| d.occlude())
                .child(dim(div().flex_none().child(header.e2e("header", "chat-header")), "head"))
                .child(body);
            let column = div()
                .relative()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .children(ghost)
                .child(live);
            column.into_any_element()
        }
        None => div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(8.0))
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .child(t("Pick a room"))
                    .e2e("h2", "")
                    .text(t("Pick a room")),
            )
            .child(
                div()
                    .text_color(rgb(theme::text_muted()))
                    .child(t("Your conversations will show up here."))
                    .e2e("p", "muted")
                    .text(t("Your conversations will show up here.")),
            )
            .e2e("div", "empty-state")
            .into_any_element(),
    };
    let composer = shell.composer.as_ref().map(|(_, c)| c.clone());
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .h_full()
        .bg(theme::fill_room())
        // Files dropped anywhere on the chat wait on the message being written.
        .on_drop::<ExternalPaths>(move |paths, _, cx| {
            if let Some(composer) = &composer {
                crate::composer::dropped(composer, paths, cx);
            }
        })
        .child(body)
        .e2e("main", "chat")
}

/// A top-bar button's colour: the normal text colour while the pointer is
/// over it, else `rest`. Top-bar buttons never paint a background.
pub fn bar_colour(shell: &Shell, key: &'static str, rest: u32) -> u32 {
    if shell.bar_hover == Some(key) {
        theme::text()
    } else {
        rest
    }
}

/// An `on_hover` handler that remembers which top-bar button the pointer is over.
pub fn bar_hover(
    cx: &mut Context<Shell>,
    key: &'static str,
) -> impl Fn(&bool, &mut gpui::Window, &mut gpui::App) + 'static {
    let view = cx.entity();
    move |over, _, cx| {
        view.update(cx, |s, cx| {
            let now = if *over {
                Some(key)
            } else if s.bar_hover == Some(key) {
                None
            } else {
                return;
            };
            if s.bar_hover != now {
                s.bar_hover = now;
                cx.notify();
            }
        })
    }
}

/// The header's member-list toggle (a channel's and a server overview's).
pub fn members_toggle(shell: &Shell, cx: &mut Context<Shell>) -> gpui::AnyElement {
    let open = shell.members_shown();
    let disabled = !shell.members_fit;
    let members_colour = if disabled {
        theme::text_muted()
    } else if open {
        theme::text()
    } else {
        bar_colour(shell, "member-toggle", theme::text_muted())
    };
    div()
        .id("member-toggle")
        .flex()
        .items_center()
        .gap(px(5.0))
        .px(px(8.0))
        .h(px(28.0))
        .rounded(px(theme::RADIUS_SM))
        .text_size(px(0.85 * theme::REM))
        .text_color(rgb(members_colour))
        .when(disabled, |d| d.opacity(0.4))
        .when(!disabled, |d| d.cursor_pointer())
        .on_hover(bar_hover(cx, "member-toggle"))
        .child(icon("users", 16.0).text_color(rgb(members_colour)))
        .on_click(cx.listener(|this, _, _, cx| this.toggle_members(cx)))
        .tip(if disabled {
            t("The window is too narrow for the member list")
        } else {
            t("Member list (Ctrl+U)")
        })
        .e2e(
            "button",
            if disabled {
                "ghost member-toggle disabled"
            } else if open {
                "ghost member-toggle active"
            } else {
                "ghost member-toggle"
            },
        )
        .attr("title", "Member list (Ctrl+U)")
        .attr("data-color", format!("{members_colour:06x}"))
        .attr("data-bg", "")
        .into_any_element()
}

/// The side column's frame (a channel's and a server overview's).
pub fn side_pane(side: gpui::AnyElement, searching: bool) -> gpui::Div {
    div()
        .w(px(crate::motion::eased(
            "side-pane-w",
            if searching { theme::SEARCH_W } else { theme::MEMBERS_W },
        )))
        .flex_none()
        .flex()
        .flex_col()
        .pt(px(8.0))
        .pr(px(8.0))
        .pb(px(theme::BOTTOM_GAP))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .rounded(px(theme::RADIUS_LG))
                .overflow_hidden()
                .bg(theme::fill_sidebar())
                .child(side)
                .e2e("div", "side-pane")
                .attr("data-radius", theme::RADIUS_LG.to_string()),
        )
}

/// A room just left, kept for a moment: its content (messages, typing line, message box) fades out under the new room's
/// fade-in (#1029), a kept picture the reader can do nothing with (the new content is drawn over it and takes every pointer
/// event; the test bridge sees none of its elements).
pub struct LeavingRoom {
    pub number: u64,
    pub summary: morpheus_core::RoomSummary,
    pub since: std::time::Instant,
    pub timeline: gpui::Entity<crate::timeline::TimelineView>,
    pub composer: Option<gpui::Entity<crate::composer::Composer>>,
    pub typing: Option<gpui::Entity<crate::typing::TypingView>>,
    pub members: Option<gpui::Entity<crate::members::MembersView>>,
}

impl LeavingRoom {
    /// Whether it is still fading out.
    pub fn active(&self) -> bool {
        self.since.elapsed() < crate::motion::EXIT + std::time::Duration::from_millis(60)
    }

    /// The old room's header (its name, lock and topic), messages, message box and member list, drawn over the whole area of the new
    /// room; it fades to nothing (see [`crate::motion::fade_out`]).
    fn element(&self, shell: &Shell, cx: &mut Context<Shell>) -> gpui::AnyElement {
        let mut content = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(self.timeline.clone());
        content = match &self.typing {
            Some(typing) => content.child(typing.clone()),
            None => content.child(div().h(px(20.0)).flex_none()),
        };
        if let Some(composer) = &self.composer {
            content = content.child(composer.clone());
        }
        let mut body = div().flex().flex_1().min_h_0().child(content);
        if let Some(members) = &self.members {
            body = body.child(side_pane(members.clone().into_any_element(), false));
        }
        let column = div()
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .child(header_left(shell, cx, &self.summary))
            .child(body);
        crate::e2e::ghost(crate::motion::fade_out(
            column,
            gpui::SharedString::from(format!("chat-out-{}", self.number)),
        ))
        .into_any_element()
    }
}

/// The left of a room's header bar: its lock, its name and its topic (the rest is the live room's alone). The header of a room just left is
/// drawn from this too, fading out.
fn header_left(shell: &Shell, cx: &mut Context<Shell>, room: &morpheus_core::RoomSummary) -> gpui::Div {
    let mut header = div()
        .h(px(48.0))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(8.0))
        .pl(px(6.0))
        .pr(px(16.0))
        .border_b_1()
        .border_color(gpui::rgba(0x0000004d));
    let title = crate::streamer::room_title(&shell.nicknames, room);
    // The icon (a DM's picture, a channel's #) and the name are one
    // button, as tall as the bar and with a hover background, as in
    // Discord: any of it opens the room's menu, under the name.
    let head_colour = bar_colour(shell, "room-head", theme::text_muted());
    // A DM keeps its picture in the name button; the lock (#518, #788) is its own button before it.
    let icon_el = room
        .is_dm
        .then(|| avatar(shell.picture(&room.avatar, 24), &title, 24.0, None).into_any_element());
    let lock_colour = bar_colour(shell, "e2e-badge", theme::text_muted());
    header = header.child(
        div()
            .id("e2e-badge")
            .px(px(8.0))
            .h(px(28.0))
            .flex()
            .items_center()
            .rounded(px(theme::RADIUS_SM))
            .cursor_pointer()
            .on_hover(bar_hover(cx, "e2e-badge"))
            .on_click({
                let id = room.id.clone();
                cx.listener(move |this, _, _, cx| {
                    this.open_room_dialog(RoomDialogKind::Privacy(id.clone()), cx)
                })
            })
            .child(
                icon(
                    if room.is_encrypted {
                        "lock"
                    } else {
                        "lock-open"
                    },
                    14.0,
                )
                .text_color(rgb(lock_colour)),
            )
            .tip(if room.is_encrypted {
                ts("End-to-end encrypted")
            } else {
                ts("Not encrypted")
            })
            .e2e(
                "button",
                if room.is_encrypted {
                    "ghost e2e-badge on"
                } else {
                    "ghost e2e-badge off"
                },
            )
            .attr(
                "title",
                if room.is_encrypted {
                    ts("End-to-end encrypted")
                } else {
                    ts("Not encrypted")
                },
            )
            .attr("data-color", format!("{lock_colour:06x}"))
            .attr("data-bg", ""),
    );
    let anchor = shell.title_bounds.clone();
    let menu_room = room.clone();
    header = header.child(
        div()
            .id("room-head")
            .h(px(32.0))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .px(px(10.0))
            .rounded(px(theme::RADIUS_SM))
            .cursor_pointer()
            .text_color(rgb(head_colour))
            .on_hover(bar_hover(cx, "room-head"))
            .children(icon_el)
            .child(
                div()
                    .relative()
                    .font_weight(FontWeight::BOLD)
                    .child(title.clone())
                    .child(
                        gpui::canvas(
                            {
                                let anchor = anchor.clone();
                                move |bounds, _, _| anchor.set(bounds)
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .size_full(),
                    )
                    .e2e("h2", "room-title")
                    .text(title.clone()),
            )
            .on_click(cx.listener(move |this, _: &gpui::ClickEvent, _, cx| {
                let b = anchor.get();
                let at = gpui::point(b.origin.x, b.origin.y + b.size.height + px(2.0));
                this.open_room_menu(menu_room.clone(), at, cx)
            }))
            .e2e("button", "ghost room-head")
            .attr("data-color", format!("{head_colour:06x}"))
            .attr("data-bg", ""),
    );
    let topic_el = room.topic.clone().map(|topic| {
        // One line whatever the topic holds (#789): its lines joined by spaces, ellipsised to the
        // room left beside the name and the buttons, the whole text in a tooltip.
        let one_line = topic.split_whitespace().collect::<Vec<_>>().join(" ");
        div()
            .id("room-topic")
            .ml(px(8.0))
            .pl(px(12.0))
            .min_w_0()
            .truncate()
            .border_l_1()
            .border_color(theme::fill_elevated())
            .text_color(rgb(theme::text_muted()))
            .text_size(px(0.85 * theme::REM))
            .child(one_line.clone())
            .tip(topic.clone())
            .e2e("span", "topic")
            .text(one_line)
    });
    // The topic shares the bar's free middle with the spacer. The middle's width is measured
    // as it is laid out; with too little room the topic is not drawn at all (no clipped
    // sliver), and the name and the buttons stay where they are with or without one (#789).
    let room_left = shell.topic_room.clone();
    let shows_topic = room_left.get() >= theme::TOPIC_MIN_W;
    header = header.child(
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .overflow_hidden()
            .child(
                gpui::canvas(
                    move |bounds, window, _| {
                        let width = f32::from(bounds.size.width);
                        let was = room_left.replace(width) >= theme::TOPIC_MIN_W;
                        if was != (width >= theme::TOPIC_MIN_W) {
                            window.refresh();
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .children(topic_el.filter(|_| shows_topic)),
    );
    header
}
