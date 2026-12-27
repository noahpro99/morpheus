//! The rail (`crates/ui/src/components/rail.rs`): direct messages, rooms,
//! favorites, then a badge per server (or folder of servers). A bar beside
//! the scope you are in, a dot beside one with something unread.
//! Badges drag: a server dropped between two entries moves there, onto
//! another makes a folder of the two, onto a folder goes into it
//! (`view_model::rail_drag`, `Prefs::drop_badge`).

use crate::view_model::i18n::t;
use crate::view_model::i18n::ts;
use std::{rc::Rc, sync::Arc};

use gpui::{
    Context, Div, IntoElement, MouseButton, Pixels, Point, Stateful, div, prelude::*, px, rgb,
    rgba, svg,
};
use morpheus_core::{OwnedRoomId, RoomSummary};

use crate::tooltip::TipExt as _;
use crate::{
    e2e::E2eExt as _,
    icons::icon,
    media::avatar,
    model::{Scope, layout, rooms_in_scope, scope_has_call, scope_has_unread, top_spaces},
    prefs::RailEntry,
    shell::Shell,
    theme,
    view_model::scopes::{CallBadge, scope_call_badge},
    view_model::{rail_drag, room_dialogs::RoomDialogKind},
};

/// A badge: round-cornered square, the bar `pill` at its left edge.
struct Badge {
    id: String,
    title: String,
    classes: String,
    size: f32,
    selected: bool,
    unread: bool,
    /// The number of unread messages (muted aside).
    unread_count: u64,
    /// Whether any of the unreads is a highlight (mention).
    highlight: bool,
    /// Someone is in a call here: a speaker badge at the top right.
    call: bool,
    /// Someone in a call here shares their screen: a screen badge in place of the speaker.
    screen: bool,
    /// You yourself are in this call (green if true, black if false).
    in_call: bool,
    extra: Vec<(&'static str, String)>,
    /// A right click, where.
    context: Option<Rc<dyn Fn(Point<Pixels>, &mut gpui::Window, &mut gpui::App)>>,
    /// A server badge can be dragged to a new place.
    drag: Option<DraggedBadge>,
    /// The pointer is over it, and how it tells the rail it moved on or off.
    hovered: bool,
    on_hover: Option<Rc<dyn Fn(bool, &mut gpui::App)>>,
}

/// A server being dragged on the rail.
#[derive(Clone)]
pub struct DraggedBadge {
    id: OwnedRoomId,
    name: String,
    picture: Option<Arc<gpui::Image>>,
    size: f32,
}

/// The picture of the badge that follows the pointer.
struct BadgeGhost(DraggedBadge);

impl gpui::Render for BadgeGhost {
    fn render(&mut self, _: &mut gpui::Window, _: &mut Context<Self>) -> impl IntoElement {
        let badge = &self.0;
        div().opacity(0.85).child(avatar(
            badge.picture.clone(),
            &badge.name,
            badge.size,
            Some(theme::RADIUS_XL),
        ))
    }
}

impl Badge {
    fn new(id: String, title: &str, base: &str, size: f32, selected: bool, unread: bool) -> Self {
        let mut classes = format!("rail-item {base}");
        if selected {
            classes.push_str(" selected");
        } else if unread {
            classes.push_str(" unread");
        }
        Self {
            id,
            title: title.to_owned(),
            classes,
            size,
            selected,
            unread: unread && !selected,
            unread_count: 0,
            highlight: false,
            call: false,
            screen: false,
            in_call: false,
            extra: Vec::new(),
            context: None,
            drag: None,
            hovered: false,
            on_hover: None,
        }
    }

    /// Follows the pointer: the rail remembers which badge it is over.
    fn track(mut self, shell: &Shell, cx: &mut Context<Shell>) -> Self {
        self.hovered = shell.rail_hover.as_deref() == Some(self.id.as_str());
        let (view, id) = (cx.entity(), self.id.clone());
        self.on_hover = Some(Rc::new(move |over, cx| {
            view.update(cx, |s, cx| {
                let now = if over {
                    Some(id.clone())
                } else if s.rail_hover.as_deref() == Some(id.as_str()) {
                    None
                } else {
                    return;
                };
                if s.rail_hover != now {
                    s.rail_hover = now;
                    cx.notify();
                }
            })
        }));
        self
    }

    /// The badge as a button holding `content`, which runs `on_click`.
    fn build(
        self,
        content: impl IntoElement,
        folder: bool,
        on_click: impl Fn(&mut gpui::Window, &mut gpui::App) + 'static,
    ) -> impl IntoElement {
        let pill_height = if self.selected {
            40.0
        } else if self.hovered {
            20.0
        } else if self.unread {
            8.0
        } else {
            0.0
        };
        // The mark is white (fixed, as tested), and red for news that mentions you (#778).
        let pill_colour = if self.unread && self.highlight { theme::danger() } else { 0xffffff };
        let (bg, fg) = match (folder, self.selected) {
            (_, true) => (theme::accent_strong(), theme::on_accent_strong()),
            (true, false) => (theme::alpha(theme::accent(), 0x1f), theme::accent()),
            (false, false) => (theme::bg_elevated(), theme::text_muted()),
        };
        let drag = self.drag.clone();
        let mut button: Stateful<Div> = div()
            .id(gpui::SharedString::from(self.id.clone()))
            .relative()
            .size(px(self.size))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(theme::RADIUS_XL))
            .cursor_pointer()
            .text_size(px(1.1 * theme::REM))
            .font_weight(gpui::FontWeight::BOLD)
            .text_color(rgb(fg))
            .when(folder, |d| d.bg(rgba(bg)))
            .when(!folder, |d| d.bg(rgb(bg)))
            .hover(move |s| {
                if self.selected {
                    s
                } else if folder {
                    s.bg(rgba(theme::alpha(theme::accent(), 0x33)))
                } else {
                    s.bg(rgb(theme::accent_strong()))
                        .text_color(rgb(theme::on_accent_strong()))
                }
            })
            .on_click(move |_, window, cx| on_click(window, cx));
        if let Some(dragged) = drag {
            button = button.on_drag(dragged, |dragged, _, _, cx| {
                cx.new(|_| BadgeGhost(dragged.clone()))
            });
        }
        button = crate::press::press(button, &self.id, self.on_hover.clone());
        if let Some(context) = self.context.clone() {
            let slot = crate::menu::AnchorSlot::new(crate::view_model::menu::Side::Right).outset(12.0);
            button = button.child(slot.probe());
            button = button.on_mouse_down(MouseButton::Right, move |event, window, cx| {
                slot.note();
                context(event.position, window, cx)
            });
        }
        button = button
            .child(
                // The bar is centred in a full-height lane so it can grow
                // (dot 8, hover 20, selected 40) without moving its top.
                div()
                    .absolute()
                    .left(px(-12.0))
                    .top_0()
                    .h(px(self.size))
                    .w(px(4.0))
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .w(px(4.0))
                            .h(px(crate::motion::eased(
                                &format!("pill-{}", self.id),
                                pill_height,
                            )))
                            .rounded_r(px(4.0))
                            .bg(rgb(pill_colour))
                            .e2e("span", "rail-pill")
                            .attr("data-bg", format!("#{pill_colour:06x}")),
                    ),
            )
            .child(content);
        let count_in = crate::motion::arrives_late(&format!("rail-count-{}", self.id), self.unread_count > 0);
        let call_in = crate::motion::arrives_late(&format!("rail-call-{}", self.id), self.call || self.in_call);
        if self.unread_count > 0 {
            let bg = if self.highlight {
                theme::danger()
            } else {
                theme::bg_elevated()
            };
            let fg = if self.highlight {
                theme::on_danger()
            } else {
                theme::contrast(bg)
            };
            let badge = if self.unread_count < 10 {
                div().size(px(16.0))
            } else {
                div().min_w(px(16.0)).h(px(16.0)).px(px(4.0))
            };
            button = button.child(
                badge
                    .opacity(count_in)
                    .absolute()
                    .right(px(4.0))
                    .bottom(px(4.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(rgb(bg))
                    .text_color(rgb(fg))
                    .text_size(px(0.65 * theme::REM))
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_align(gpui::TextAlign::Center)
                    .child(self.unread_count.to_string())
                    .e2e("span", "rail-badge")
                    .attr("data-bg", format!("#{bg:06x}"))
                    .attr("data-color", format!("#{fg:06x}"))
                    .text(self.unread_count.to_string()),
            );
        }
        if self.call || self.in_call {
            let badge_bg = if self.in_call {
                theme::green()
            } else {
                0x000000 // fixed: a call is going on, no one in it
            };
            button = button.child(
                div()
                    .opacity(call_in)
                    .absolute()
                    .top(px(-5.0))
                    .right(px(-5.0))
                    .size(px(22.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    // The ring is a circle of the rail's colour with the badge
                    // on top (a border round a fill let the fill's
                    // edge show beyond it).
                    .rounded_full()
                    .bg(theme::fill_rail())
                    .child(
                        div()
                            .size(px(16.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(rgb(badge_bg))
                            .child(
                                icon(
                                    if self.screen {
                                        "screen-share"
                                    } else {
                                        "volume-2"
                                    },
                                    10.0,
                                )
                                .text_color(rgb(theme::on(badge_bg))),
                            ),
                    )
                    .e2e("span", "rail-call-badge")
                    .attr(
                        "data-icon",
                        if self.screen {
                            "screen-share"
                        } else {
                            "volume-2"
                        },
                    )
                    .attr(
                        "title",
                        if self.in_call {
                            ts("In this call")
                        } else {
                            ts("In a call")
                        },
                    ),
            );
        }
        let mut tagged = button
            .tip_beside(self.title.clone())
            .e2e("button", &self.classes)
            .attr("title", &self.title);
        tagged = tagged.attr("data-radius", theme::RADIUS_XL.to_string());
        for (name, value) in self.extra {
            tagged = tagged.attr(name, value);
        }
        tagged
    }
}

/// Whether this account is currently connected to a call in `scope`.
fn in_call_in_scope(shell: &Shell, scope: &Scope) -> bool {
    let Some(call) = &shell.calls.state else {
        return false;
    };
    match scope {
        Scope::Space(space_id) => {
            if &call.room_id == space_id {
                return true;
            }
            if let Some(space_room) = shell.rooms.iter().find(|r| &r.id == space_id) {
                if space_room.space_children.contains(&call.room_id) {
                    return true;
                }
            }
            if let Some(room) = shell.rooms.iter().find(|r| r.id == call.room_id) {
                if room.parent_spaces.contains(space_id) {
                    return true;
                }
            }
            rooms_in_scope(&shell.rooms, scope)
                .iter()
                .any(|r| r.id == call.room_id)
        }
        Scope::Dms => {
            if let Some(room) = shell.rooms.iter().find(|r| r.id == call.room_id) {
                if room.is_dm {
                    return true;
                }
            }
            rooms_in_scope(&shell.rooms, scope)
                .iter()
                .any(|r| r.id == call.room_id)
        }
        _ => rooms_in_scope(&shell.rooms, scope)
            .iter()
            .any(|r| r.id == call.room_id),
    }
}

pub fn render(shell: &Shell, cx: &mut Context<Shell>) -> impl IntoElement {
    let rooms = &shell.rooms;
    let current = &shell.scope;
    let views = crate::view_model::scopes::scope_views(rooms);
    let view_for = |scope: &Scope| views.iter().find(|v| &v.scope == scope);

    let mut unread_dms = 0;
    let mut dm_highlight = false;
    if let Some(view) = view_for(&Scope::Dms) {
        unread_dms = view.unread_count;
        dm_highlight = view.highlights > 0;
    }
    let has_favorites = rooms.iter().any(|r| r.favorite && !r.invited);
    let spaces = top_spaces(rooms);
    let by_id = |id: &morpheus_core::OwnedRoomId| spaces.iter().find(|s| &s.id == id).cloned();

    let mut rail = div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(8.0))
        .w(px(theme::RAIL_W))
        .flex_none()
        .h_full()
        .pb(px(8.0));

    // Direct messages: the logo; its count of unread conversations.
    let dms_selected = *current == Scope::Dms;
    let logo_color = if dms_selected {
        theme::on_accent_strong()
    } else {
        theme::text()
    };
    let mut dms = Badge::new(
        "rail-dms".into(),
        "Direct messages",
        "rail-dms",
        48.0,
        dms_selected,
        !dms_selected && (unread_dms > 0 || view_for(&Scope::Dms).is_some_and(|v| v.has_unread)),
    );
    dms.unread_count = unread_dms as u64;
    dms.highlight = dm_highlight;
    let dms = dms.track(shell, cx);
    let in_call = in_call_in_scope(shell, &Scope::Dms);
    let dms = Badge {
        call: in_call || scope_has_call(rooms, &Scope::Dms, |r| shell.has_call_shown(r)),
        screen: scope_call_badge(rooms, &Scope::Dms, |r| shell.has_call_shown(r))
            == CallBadge::Screen,
        in_call,
        ..dms
    };
    let mut dms_content = div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(
            svg()
                .path("logo.svg")
                .size(px(40.0))
                .text_color(rgb(logo_color))
                .e2e("svg", "logo"),
        );
    rail = rail.child(dms.build(dms_content, false, {
        let view = cx.entity();
        move |_, cx| view.update(cx, |s, cx| s.pick_scope(Scope::Dms, cx))
    }));

    let rooms_selected = *current == Scope::Rooms;
    let mut rooms_badge = Badge::new(
        "rail-rooms".into(),
        "Rooms",
        "rail-rooms",
        48.0,
        rooms_selected,
        !rooms_selected && view_for(&Scope::Rooms).is_some_and(|v| v.has_unread),
    );
    if let Some(view) = view_for(&Scope::Rooms) {
        rooms_badge.unread_count = view.unread_count;
        rooms_badge.highlight = view.highlights > 0;
    }
    rail = rail.child(
        rooms_badge
            .track(shell, cx)
            .build(crate::icons::icon_inherit("hash", 22.0), false, {
                let view = cx.entity();
                move |_, cx| view.update(cx, |s, cx| s.pick_scope(Scope::Rooms, cx))
            }),
    );

    if has_favorites {
        let selected = *current == Scope::Favorites;
        let mut fav_badge = Badge::new(
            "rail-favorites".into(),
            "Favorites",
            "rail-favorites",
            48.0,
            selected,
            !selected && view_for(&Scope::Favorites).is_some_and(|v| v.has_unread),
        );
        if let Some(view) = view_for(&Scope::Favorites) {
            fav_badge.unread_count = view.unread_count;
            fav_badge.highlight = view.highlights > 0;
        }
        rail = rail.child(crate::shift::Shifted::in_window(
            "rail-favorites",
            fav_badge
                .track(shell, cx)
                .build(crate::icons::icon_inherit("star", 20.0), false, {
                    let view = cx.entity();
                    move |_, cx| view.update(cx, |s, cx| s.pick_scope(Scope::Favorites, cx))
                }),
        ));
    }

    // A badge for each network the rooms are bridged to (Discord, WhatsApp, ...).
    for id in crate::view_model::bridges::networks_in(rooms) {
        let scope = Scope::Network(id.clone());
        let selected = *current == scope;
        let name = crate::view_model::bridges::network_name(rooms, &id);
        let mut badge = Badge::new(
            format!("rail-network-{id}"),
            &name,
            "rail-network",
            48.0,
            selected,
            !selected && view_for(&scope).is_some_and(|v| v.has_unread),
        )
        .track(shell, cx);
        if let Some(view) = view_for(&scope) {
            badge.unread_count = view.unread_count;
            badge.highlight = view.highlights > 0;
        }
        badge.extra.push(("data-network", id.clone()));
        rail = rail.child(crate::shift::Shifted::in_window(
            format!("rail-network-{id}"),
            badge.build(crate::icons::icon_inherit("link", 20.0), false, {
                let view = cx.entity();
                move |_, cx| view.update(cx, |s, cx| s.pick_scope(scope.clone(), cx))
            }),
        ));
    }

    rail = rail.child(
        div()
            .w(px(32.0))
            .h(px(2.0))
            .rounded(px(1.0))
            .bg(theme::fill_elevated())
            .e2e("div", "rail-divider"),
    );

    let entries = layout(&shell.prefs, &spaces);
    let count = entries.len();
    for (index, entry) in entries.into_iter().enumerate() {
        match entry {
            RailEntry::Space(id) => {
                if let Some(space) = by_id(&id) {
                    let selected = current.space_id() == Some(&id);
                    let scope = Scope::Space(id.clone());
                    let view = view_for(&scope);
                    let badge = space_badge(
                        shell,
                        cx,
                        &space,
                        48.0,
                        selected,
                        view.is_some_and(|v| v.has_unread),
                        view,
                        Some(index),
                    );
                    rail = rail.child(crate::shift::Shifted::in_window(format!("rail-entry-{id}"), entry_slot(shell, cx, index, count, vec![id], badge)));
                }
            }
            RailEntry::Folder {
                id,
                name,
                spaces: members,
            } => {
                let open = shell.open_folders.contains(&id);
                let members: Vec<RoomSummary> = members.iter().filter_map(by_id).collect();
                let mut folder_unread = false;
                let mut folder_count = 0;
                let mut folder_highlight = false;
                for s in &members {
                    if let Some(view) = view_for(&Scope::Space(s.id.clone())) {
                        if view.has_unread {
                            folder_unread = true;
                        }
                        folder_count += view.unread_count;
                        if view.highlights > 0 {
                            folder_highlight = true;
                        }
                    }
                }

                let contains_current = members.iter().any(|s| current.space_id() == Some(&s.id));
                let mut classes = String::from("rail-folder");
                if open {
                    classes.push_str(" open");
                }
                if contains_current {
                    classes.push_str(" has-current");
                }
                let content = if open {
                    div()
                        .child(crate::icons::icon_inherit("folder", 20.0))
                        .into_any_element()
                } else {
                    let mut grid = div().flex().flex_wrap().w(px(39.0)).gap(px(3.0));
                    for space in members.iter().take(4) {
                        let picture = shell.picture(&space.avatar, 18);
                        grid = grid.child(avatar(picture, &space.name, 18.0, None));
                    }
                    grid.e2e("div", "folder-grid").into_any_element()
                };
                let mut badge = Badge::new(
                    format!("folder-{id}"),
                    &name,
                    "folder-badge",
                    48.0,
                    contains_current && !open,
                    !contains_current && folder_unread,
                )
                .track(shell, cx);
                badge.unread_count = folder_count;
                badge.highlight = folder_highlight;
                badge.in_call = members
                    .iter()
                    .any(|s| in_call_in_scope(shell, &Scope::Space(s.id.clone())));
                badge.screen = members.iter().any(|s| {
                    scope_call_badge(rooms, &Scope::Space(s.id.clone()), |r| {
                        shell.has_call_shown(r)
                    }) == CallBadge::Screen
                });
                badge.call = badge.in_call
                    || members.iter().any(|s| {
                        scope_has_call(rooms, &Scope::Space(s.id.clone()), |r| {
                            shell.has_call_shown(r)
                        })
                    });
                badge.context = Some({
                    let (view, id) = (cx.entity(), id.clone());
                    Rc::new(move |at, _, cx| {
                        view.update(cx, |s, cx| s.open_folder_menu(&id, at, cx))
                    })
                });
                let badge = badge.build(content, true, {
                    let (view, id) = (cx.entity(), id.clone());
                    move |_, cx| {
                        view.update(cx, |s, cx| {
                            if let Some(at) = s.open_folders.iter().position(|f| *f == id) {
                                s.open_folders.remove(at);
                            } else {
                                s.open_folders.push(id.clone());
                            }
                            cx.notify();
                        })
                    }
                });
                // The members slide open and shut (#1029): their column grows from nothing to its height.
                let grow = crate::motion::eased(&format!("folder-{id}"), if open { 1.0 } else { 0.0 });
                let shown = open || grow > 0.0;
                let mut folder = div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(8.0))
                    .rounded(px(theme::RADIUS_XL))
                    .when(shown, |d| d.bg(rgba(theme::bg_hover())).pb(px(8.0)))
                    .child(badge);
                if shown {
                    let mut items = div().flex().flex_col().gap(px(8.0));
                    for space in &members {
                        let selected = current.space_id() == Some(&space.id);
                        let scope = Scope::Space(space.id.clone());
                        let view = view_for(&scope);
                        items = items.child(space_badge(
                            shell,
                            cx,
                            space,
                            40.0,
                            selected,
                            view.is_some_and(|v| v.has_unread),
                            view,
                            None,
                        ));
                    }
                    let full = members.len() as f32 * 48.0 - 8.0;
                    let items = items.e2e("div", "folder-items");
                    folder = folder.child(if grow < 1.0 {
                        div()
                            .h(px(full * grow))
                            .overflow_hidden()
                            .opacity(grow)
                            .child(items)
                            .into_any_element()
                    } else {
                        items.into_any_element()
                    });
                }
                let member_ids: Vec<OwnedRoomId> = members.iter().map(|s| s.id.clone()).collect();
                let slot_key = format!("rail-entry-folder-{id}");
                let folder = folder
                    .e2e("div", &classes)
                    .attr("data-folder", id)
                    .attr("data-index", index.to_string());
                rail = rail.child(crate::shift::Shifted::in_window(slot_key, entry_slot(shell, cx, index, count, member_ids, folder)));
            }
        }
    }

    rail.child(
        div()
            .id("rail-add")
            .size(px(48.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(theme::RADIUS_XL))
            .border_2()
            .border_dashed()
            .border_color(theme::fill_elevated())
            .text_color(rgb(theme::text_faint()))
            .cursor_pointer()
            .hover(|s| {
                s.border_color(rgb(theme::accent_strong()))
                    .text_color(rgb(theme::accent()))
            })
            .child(icon("plus", 22.0).text_color(rgb(theme::text_faint())))
            .on_click(cx.listener(|this, _, _, cx| {
                this.open_room_dialog(RoomDialogKind::CreateSpace(None), cx)
            }))
            .tip_beside(t("Create a server (Ctrl+Shift+N)"))
            .e2e("button", "rail-item rail-add")
            .attr("title", "Create a server"),
    )
    .child(
        div()
            .id("rail-discover")
            .size(px(48.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(theme::RADIUS_XL))
            .bg(theme::fill_elevated())
            .text_color(rgb(theme::text_faint()))
            .cursor_pointer()
            .hover(|s| s.text_color(rgb(theme::accent())))
            .child(icon("compass", 24.0).text_color(rgb(theme::text_faint())))
            .on_click(cx.listener(|this, _, _, cx| this.open_discover(cx)))
            .tip_beside(t("Discover public servers"))
            .e2e("button", "rail-discover")
            .attr("title", "Discover public servers"),
    )
    .on_drag_move::<DraggedBadge>(cx.listener(
        |this, event: &gpui::DragMoveEvent<DraggedBadge>, _, cx| {
            // Out of the rail: nothing to drop on.
            if !event.bounds.contains(&event.event.position) && this.rail_drop.take().is_some() {
                cx.notify();
            }
        },
    ))
    .e2e("nav", "rail")
    .attr("data-bg", format!("{:06x}", theme::bg_rail()))
    .attr(
        "data-alpha",
        theme::alpha_of(theme::fill_rail()).to_string(),
    )
}

/// One top-level entry of the rail, as a slot a badge can be dropped on: the
/// gaps above and below belong to it (taken out of the layout again by the
/// negative margin), the top and bottom quarters mean before and after, the
/// middle onto. The white line shows where a drop lands.
fn entry_slot(
    shell: &Shell,
    cx: &mut Context<Shell>,
    index: usize,
    count: usize,
    members: Vec<OwnedRoomId>,
    entry: impl IntoElement,
) -> impl IntoElement {
    const GAP: f32 = 4.0;
    let dragging = cx.has_active_drag();
    let drop = shell.rail_drop.filter(|_| dragging);
    let view = cx.entity();
    let line = |at_top: bool| {
        let base = div()
            .absolute()
            .left(px(12.0))
            .w(px(theme::RAIL_W - 24.0))
            .h(px(2.0))
            .rounded(px(1.0))
            .bg(rgb(0xffffff)); // fixed: the drop line
        (if at_top {
            base.top(px(-1.0))
        } else {
            base.bottom(px(-1.0))
        })
        .e2e("div", "rail-drop-line")
        .attr("data-bg", "#ffffff")
    };
    div()
        .relative()
        .w_full()
        .flex()
        .flex_col()
        .items_center()
        .py(px(GAP))
        .my(px(-GAP))
        .when(drop == Some(rail_drag::Drop { index, onto: true }), |d| {
            d.rounded(px(theme::RADIUS_XL))
                .bg(rgba(theme::alpha(theme::accent(), 0x33)))
        })
        .when(drop == Some(rail_drag::Drop { index, onto: false }), |d| {
            d.child(line(true))
        })
        .when(
            index + 1 == count
                && drop
                    == Some(rail_drag::Drop {
                        index: count,
                        onto: false,
                    }),
            |d| d.child(line(false)),
        )
        .child(entry)
        .on_drag_move::<DraggedBadge>(move |event, _, cx| {
            if !event.bounds.contains(&event.event.position) {
                return;
            }
            let (top, bottom) = (
                f32::from(event.bounds.origin.y) + GAP,
                f32::from(event.bounds.bottom()) - GAP,
            );
            let zone = rail_drag::zone(f32::from(event.event.position.y), top, bottom);
            let own = members.contains(&event.drag(cx).id);
            let target = rail_drag::target(index, zone, own);
            view.update(cx, |shell, cx| {
                if shell.rail_drop != target {
                    shell.rail_drop = target;
                    cx.notify();
                }
            });
        })
        .on_drop::<DraggedBadge>(cx.listener(|this, dragged: &DraggedBadge, _, cx| {
            this.drop_badge(dragged.id.clone(), cx)
        }))
}

fn space_badge(
    shell: &Shell,
    cx: &mut Context<Shell>,
    space: &RoomSummary,
    size: f32,
    selected: bool,
    unread: bool,
    view: Option<&crate::view_model::scopes::ScopeView>,
    index: Option<usize>,
) -> gpui::AnyElement {
    let picture = shell.picture(&space.avatar, if size > 40.0 { 48 } else { 40 });
    let mut badge = Badge::new(
        format!("space-{}", space.id),
        &space.name,
        "space-badge",
        size,
        selected,
        unread,
    );
    if let Some(view) = view {
        badge.unread_count = view.unread_count;
        badge.highlight = view.highlights > 0;
    }
    let mut badge = badge.track(shell, cx);
    badge.in_call = in_call_in_scope(shell, &Scope::Space(space.id.clone()));
    badge.screen = scope_call_badge(&shell.rooms, &Scope::Space(space.id.clone()), |r| {
        shell.has_call_shown(r)
    }) == CallBadge::Screen;
    badge.call = badge.in_call
        || scope_has_call(&shell.rooms, &Scope::Space(space.id.clone()), |r| {
            shell.has_call_shown(r)
        });
    badge.extra.push(("data-space", space.id.to_string()));
    if let Some(index) = index {
        badge.extra.push(("data-index", index.to_string()));
    }
    badge.drag = Some(DraggedBadge {
        id: space.id.clone(),
        name: space.name.clone(),
        picture: picture.clone(),
        size,
    });
    let id = space.id.clone();
    let view_entity = cx.entity();
    // Right click: the server's menu.
    badge.context = Some({
        let (view, id) = (view_entity.clone(), id.clone());
        Rc::new(move |at, _, cx| view.update(cx, |s, cx| s.open_space_menu(&id, at, cx)))
    });
    badge
        .build(
            avatar(picture, &space.name, size, Some(theme::RADIUS_XL)),
            false,
            move |_, cx| view_entity.update(cx, |s, cx| s.pick_scope(Scope::Space(id.clone()), cx)),
        )
        .into_any_element()
}
