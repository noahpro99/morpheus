//! The right-click menu (`crates/ui/src/components/context_menu.rs`): a
//! styled panel at the pointer over a backdrop that closes it, quick
//! reactions on top for a message, rows with an icon, flyouts opened by
//! hovering a row, Escape and a click outside to close. What it offers is
//! `view_model::menu`; this draws it and hands the chosen action to the
//! shell (`Shell::run_menu_action`).

use std::{cell::Cell, rc::Rc};

use gpui::{
    AnyElement, ClickEvent, Context, FocusHandle, FontWeight, IntoElement, MouseButton, Pixels,
    Point, ScrollHandle, Window, anchored, canvas, deferred, div, prelude::*, px, relative, rgb,
    rgba,
};

use crate::{
    e2e::{E2eExt as _, HandleProbe},
    icons::icon,
    shell::Shell,
    theme,
    view_model::menu::{
        Frame, MenuAction, MenuItem, MenuTarget, QUICK_REACTIONS, Side, place_anchored, place_flyout,
    },
};

/// The open menu.
pub struct OpenMenu {
    pub at: Point<Pixels>,
    pub items: Vec<MenuItem>,
    /// Quick reactions on top (messages that were sent).
    pub react: bool,
    pub target: MenuTarget,
    /// The row whose flyout is shown.
    pub open: Option<usize>,
    /// The row under the pointer: (row, row in its flyout).
    pub hover: Option<(usize, Option<usize>)>,
    /// The pointer has moved away from where the menu opened.
    pub moved: bool,
    /// Focus the menu on the next frame, so Escape reaches it.
    pub take_focus: bool,
    /// A long flyout scrolls.
    pub flyout_scroll: ScrollHandle,
    /// Where the open row was drawn last frame, and the size its flyout had (with
    /// the row it belongs to), so the flyout can be placed inside the window.
    pub row_frame: Rc<Cell<gpui::Bounds<Pixels>>>,
    pub flyout_size: Rc<Cell<Option<(usize, gpui::Size<Pixels>)>>>,
    /// The element the menu was opened on and the side it prefers (#1032): it is
    /// placed beside it, not at the pointer. `None` for a menu at the pointer.
    pub anchor: Option<(Frame, Side)>,
    /// The size the panel had last frame, to place it beside its anchor.
    pub panel_size: Rc<Cell<Option<gpui::Size<Pixels>>>>,
    /// The servers' pictures for the invite flyout, as the rail has them (set
    /// each frame by [`render`]).
    pub pictures: std::collections::HashMap<morpheus_core::OwnedRoomId, MenuPic>,
    /// The pictures of the accounts the switcher lists, by account key.
    pub account_pictures: std::collections::HashMap<String, std::sync::Arc<gpui::Image>>,
}

/// A server's picture in a menu row: there, on its way (a skeleton), or none.
#[derive(Clone)]
pub enum MenuPic {
    Image(std::sync::Arc<gpui::Image>),
    Waiting,
    None,
}

impl OpenMenu {
    pub fn new(at: Point<Pixels>, items: Vec<MenuItem>, react: bool, target: MenuTarget) -> Self {
        Self {
            at,
            items,
            react,
            target,
            open: None,
            hover: None,
            moved: false,
            take_focus: true,
            flyout_scroll: ScrollHandle::new(),
            row_frame: Rc::default(),
            flyout_size: Rc::default(),
            anchor: None,
            panel_size: Rc::default(),
            pictures: Default::default(),
            account_pictures: Default::default(),
        }
    }

    /// The item a path (row, row in its flyout) names.
    pub fn item(&self, (row, sub): (usize, Option<usize>)) -> Option<&MenuItem> {
        let item = self.items.get(row)?;
        match sub {
            None => Some(item),
            Some(sub) => item.children.get(sub),
        }
    }
}

impl Shell {
    pub fn open_menu(&mut self, mut menu: OpenMenu, cx: &mut Context<Self>) {
        // The element that was right-clicked, if it noted itself (see [`AnchorSlot`]).
        if menu.anchor.is_none() {
            menu.anchor = take_noted(menu.at);
        }
        crate::motion::cancel("context-menu");
        self.user_panel_open = false;
        self.calls.audio_menu = None;
        self.menu = Some(menu);
        cx.notify();
    }

    /// Closes the menu the way a click away or Escape does: it fades out first (#1029).
    pub fn dismiss_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.is_none() {
            return;
        }
        let shell = cx.entity();
        crate::motion::leave(window, cx, "context-menu", move |_, cx| {
            shell.update(cx, |this, cx| this.close_menu(cx));
        });
    }

    pub fn close_menu(&mut self, cx: &mut Context<Self>) {
        if self.menu.take().is_some() {
            cx.notify();
        }
    }

    /// A row was chosen: an item with an action runs it and closes the menu;
    /// a row with a flyout opens it.
    fn menu_pick(&mut self, path: (usize, Option<usize>), shift: bool, cx: &mut Context<Self>) {
        let Some(menu) = &mut self.menu else { return };
        let Some(item) = menu.item(path) else { return };
        match item.action.clone() {
            Some(action) if !item.has_submenu() => {
                let menu = self.menu.take().expect("open");
                self.menu_at = menu.at;
                cx.notify();
                match (action, menu.target) {
                    // Shift held: delete without asking, as the bin does.
                    (MenuAction::Delete, MenuTarget::Message { message, .. }) if shift => {
                        self.delete_message(*message, true, cx)
                    }
                    (action, target) => self.run_menu_action(action, target, cx),
                }
            }
            _ => {
                menu.open = Some(path.0);
                cx.notify();
            }
        }
    }

    fn menu_react(&mut self, key: &'static str, cx: &mut Context<Self>) {
        if let Some(menu) = self.menu.take() {
            cx.notify();
            self.run_menu_action(MenuAction::React(key.to_owned()), menu.target, cx);
        }
    }

    fn menu_hover(
        &mut self,
        path: (usize, Option<usize>),
        pointer: gpui::Point<gpui::Pixels>,
        cx: &mut Context<Self>,
    ) {
        let Some(menu) = &mut self.menu else { return };
        // A menu that opens under a still pointer highlights nothing until the
        // pointer really moves: a real pointer jitters a pixel or two, and the
        // window reports the position it already had.
        if !menu.moved {
            let (dx, dy) = (
                f32::from(pointer.x - menu.at.x),
                f32::from(pointer.y - menu.at.y),
            );
            if dx.abs() + dy.abs() < 6.0 {
                return;
            }
            menu.moved = true;
        }
        if menu.hover == Some(path) {
            return;
        }
        menu.hover = Some(path);
        if path.1.is_none() {
            // Another row of the menu: its flyout (if any) replaces the last.
            menu.open = menu
                .items
                .get(path.0)
                .filter(|item| item.has_submenu())
                .map(|_| path.0);
        }
        cx.notify();
    }
}

// The element a right-click landed on, noted by its handler just before the
// menu opens, so the menu is placed beside it (#1032).
thread_local! {
    static NOTED: Cell<Option<(Frame, Side)>> = const { Cell::new(None) };
}

/// Take what the right-clicked element noted, if the pointer `at` is on it.
fn take_noted(at: Point<Pixels>) -> Option<(Frame, Side)> {
    let (frame, side) = NOTED.with(Cell::take)?;
    let (x, y) = (f32::from(at.x), f32::from(at.y));
    (x >= frame.x - 1.0 && x <= frame.right() + 1.0 && y >= frame.y - 1.0 && y <= frame.bottom() + 1.0)
        .then_some((frame, side))
}

/// Lets an element anchor the menu opened by its right-click: add
/// [`AnchorSlot::probe`] as a child (it records where the element is drawn) and
/// call [`AnchorSlot::note`] in the right-click handler before opening the menu.
#[derive(Clone)]
pub struct AnchorSlot {
    bounds: Rc<Cell<gpui::Bounds<Pixels>>>,
    side: Side,
    /// How far past the element, sideways, the menu keeps (a panel's padding, so a
    /// row's menu opens outside the panel and not on its edge).
    outset: f32,
}

impl AnchorSlot {
    pub fn new(side: Side) -> Self {
        Self {
            bounds: Rc::default(),
            side,
            outset: 0.0,
        }
    }

    /// The menu keeps `by` more pixels clear of the element on both sides.
    pub fn outset(mut self, by: f32) -> Self {
        self.outset = by;
        self
    }

    /// An invisible child covering the element, which records its bounds.
    pub fn probe(&self) -> AnyElement {
        let cell = self.bounds.clone();
        canvas(move |bounds, _, _| cell.set(bounds), |_, _, _, _| {})
            .absolute()
            .inset_0()
            .into_any_element()
    }

    /// The element was right-clicked: the menu about to open goes beside it.
    pub fn note(&self) {
        let b = self.bounds.get();
        if b.size.width > px(0.0) {
            NOTED.with(|n| {
                n.set(Some((
                    Frame {
                        x: f32::from(b.origin.x) - self.outset,
                        y: f32::from(b.origin.y),
                        w: f32::from(b.size.width) + 2.0 * self.outset,
                        h: f32::from(b.size.height),
                    },
                    self.side,
                )))
            });
        }
    }
}

/// Where the panel's top-left goes beside its anchor, from its last measured size
/// (a guess until then).
fn anchored_origin(menu: &OpenMenu, frame: Frame, side: Side, width: f32, height: f32) -> Point<Pixels> {
    let size = menu.panel_size.get().map_or(
        (
            200.0,
            (menu.items.len() as f32 * 35.0 + 14.0 + if menu.react { 44.0 } else { 0.0 }).min(height),
        ),
        |s| (f32::from(s.width), f32::from(s.height)),
    );
    let at = (f32::from(menu.at.x), f32::from(menu.at.y));
    let (x, y) = place_anchored(frame, side, at, size, (width, height), 8.0);
    gpui::point(px(x), px(y))
}

/// The menu over the window, if one is open.
pub fn render(
    shell: &mut Shell,
    window: &mut Window,
    cx: &mut Context<Shell>,
) -> Option<AnyElement> {
    shell.menu.as_ref()?;
    let focus = shell.menu_focus(cx);
    let viewport = window.viewport_size();
    // The servers an invite flyout lists, with the rail's pictures.
    let mut pictures = std::collections::HashMap::new();
    if let Some(menu) = shell.menu.as_ref() {
        for item in menu.items.iter().flat_map(|i| i.children.iter()) {
            if let Some(MenuAction::Invite(id, _)) = &item.action
                && let Some(room) = shell.rooms.iter().find(|r| &r.id == id)
            {
                let pic = match &room.avatar {
                    None => MenuPic::None,
                    Some(media) => match shell.picture(&room.avatar, 40) {
                        Some(image) => MenuPic::Image(image),
                        None if shell.avatars.waiting(media, 40) => MenuPic::Waiting,
                        None => MenuPic::None,
                    },
                };
                pictures.insert(id.clone(), pic);
            }
        }
    }
    let menu = shell.menu.as_mut()?;
    menu.pictures = pictures;
    if std::mem::take(&mut menu.take_focus) {
        window.focus(&focus);
    }
    let (width, height) = (f32::from(viewport.width), f32::from(viewport.height));
    // Beside the element it was opened on, or at the pointer.
    // (Placed from the size it had last frame; the first frame, a guess, is not shown.)
    let at = match menu.anchor {
        Some((frame, side)) => anchored_origin(menu, frame, side, width, height),
        None => menu.at,
    };
    let panel = panel(
        menu,
        &focus,
        f32::from(viewport.width),
        f32::from(viewport.height),
        cx,
        false,
    );
    // While the menu fades out the layer lets clicks through to what is under it (#1029).
    let live = crate::motion::leaving("context-menu").is_none();
    let backdrop = div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .when(live, |d| {
            d.occlude()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| this.dismiss_menu(window, cx)),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|this, _, window, cx| this.dismiss_menu(window, cx)),
                )
        })
        .child(
            anchored()
                .position(at)
                .snap_to_window_with_margin(px(8.0))
                .child(panel),
        )
        .e2e("div", "context-backdrop");
    Some(deferred(backdrop).with_priority(30).into_any_element())
}

/// The panel: the quick-reaction row and the items (or, for a flyout, its items).
fn panel(
    menu: &OpenMenu,
    focus: &FocusHandle,
    width: f32,
    height: f32,
    cx: &mut Context<Shell>,
    _flyout: bool,
) -> AnyElement {
    let mut column = div()
        .id("context-menu")
        .track_focus(focus)
        .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
            if event.keystroke.key == "escape" {
                this.dismiss_menu(window, cx);
            }
        }))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .occlude()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .min_w(px(match menu.anchor {
            // A server's menu is as wide as its header.
            Some((frame, Side::Below)) => frame.w.max(188.0),
            _ => 188.0,
        }))
        .p(px(theme::MENU_PAD))
        .rounded(px(theme::RADIUS_LG))
        .bg(theme::solid_rail())
        .border_1()
        .border_color(rgba(theme::edge()))
        .shadow_lg()
        .text_size(px(0.9 * theme::REM))
        .line_height(relative(theme::LINE_HEIGHT));
    if menu.react {
        column = column.child(
            div()
                .flex()
                .gap(px(4.0))
                .px(px(4.0))
                .pt(px(2.0))
                .pb(px(6.0))
                .mb(px(4.0))
                .border_b_1()
                .border_color(theme::fill_elevated())
                .children(QUICK_REACTIONS.into_iter().map(|key| {
                    div()
                        .id(gpui::ElementId::from(gpui::SharedString::from(format!(
                            "react-{key}"
                        ))))
                        .px(px(8.0))
                        .py(px(4.0))
                        .rounded(px(theme::RADIUS_SM))
                        .text_size(px(1.1 * theme::REM))
                        .cursor_pointer()
                        .hover(|s| s.bg(rgba(theme::bg_selected())))
                        .child(key)
                        .on_click(cx.listener(move |this, _, _, cx| this.menu_react(key, cx)))
                        .e2e("button", "context-reaction")
                        .attr("title", format!("React with {key}"))
                        .text(key)
                }))
                .e2e("div", "context-reactions"),
        );
    }
    for (row, item) in menu.items.iter().enumerate() {
        column = column.child(item_el(menu, row, None, item, width, height, cx));
    }
    let size_cell = menu.panel_size.clone();
    column = column.child(
        canvas(
            move |bounds, window, _| {
                if size_cell.get().is_none_or(|s| {
                    (s.width - bounds.size.width).abs() > px(0.5)
                        || (s.height - bounds.size.height).abs() > px(0.5)
                }) {
                    size_cell.set(Some(bounds.size));
                    window.refresh();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0(),
    );
    // Beside its anchor the panel is placed from its measured size: until that is
    // known it is laid out unseen (and not offered to the e2e probes), and the entrance
    // starts only once it stands where it will stay (#1032).
    if menu.anchor.is_some() && menu.panel_size.get().is_none() {
        return column.opacity(0.0).into_any_element();
    }
    crate::motion::rise_in_leaving(column, "context-menu-in", "context-menu")
        .e2e("div", "context-menu")
        .attr("radius", theme::radius_attr(theme::RADIUS_LG))
        .attr(
            "data-alpha",
            theme::alpha_of(theme::solid_rail()).to_string(),
        )
        .attr("role", "menu")
        .focusable(focus)
        .into_any_element()
}

/// One row; a row with children draws its flyout beside it while open.
/// The picture of the server an invite row is for.
fn menu_pic(menu: &OpenMenu, item: &MenuItem) -> MenuPic {
    match &item.action {
        Some(MenuAction::Invite(id, _)) => menu.pictures.get(id).cloned().unwrap_or(MenuPic::None),
        Some(MenuAction::SwitchAccount(key)) => menu
            .account_pictures
            .get(key)
            .map_or(MenuPic::None, |image| MenuPic::Image(image.clone())),
        _ => MenuPic::None,
    }
}

/// What a hovered row of a menu looks like: the highlight fill (the danger red for a
/// destructive row, else the accent) with its text and glyphs by contrast. Every menu-like
/// list (the profile popover, the account flyout) hovers with this (#757).
pub fn lit(s: gpui::StyleRefinement, danger: bool) -> gpui::StyleRefinement {
    use gpui::Styled as _;
    let fill = if danger { theme::danger() } else { theme::accent_strong() };
    s.bg(rgb(fill)).text_color(rgb(theme::on(fill)))
}

/// The row every context menu is made of, the spell-check menu included: it
/// fills the menu's inner width (no fixed width, so the column stretches it)
/// and is highlighted across all of it. The caller adds the text, the
/// padding and what it does.
pub fn item_base(id: gpui::ElementId) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .relative()
        .flex()
        .items_center()
        .gap(px(10.0))
        .py(px(7.0))
        .rounded(px(theme::menu_item_radius()))
}

fn item_el(
    menu: &OpenMenu,
    row: usize,
    sub: Option<usize>,
    item: &MenuItem,
    width: f32,
    height: f32,
    cx: &mut Context<Shell>,
) -> AnyElement {
    if let Some(slider) = &item.slider {
        return menu_slider_el(row, &item.label, slider, cx);
    }
    let path = (row, sub);
    let hovered = menu.hover == Some(path);
    let glyph = item.glyph();
    let colour = if item.danger {
        theme::danger()
    } else {
        theme::text_muted()
    };
    let in_grid = sub.is_some() && menu.items.get(row).is_some_and(|parent| parent.grid);
    let lit = hovered || (sub.is_none() && menu.open == Some(row));
    let highlight = if item.danger {
        theme::danger()
    } else {
        theme::accent_strong()
    };
    let label = crate::view_model::menu::translated_label(&item.label);
    let mut classes = String::from("context-item");
    if item.danger {
        classes.push_str(" danger");
    }
    if item.checked {
        classes.push_str(" checked");
    }
    if item.has_submenu() {
        classes.push_str(" has-submenu");
    }
    let iconless = glyph.is_none() && item.avatar.is_none();
    if iconless {
        classes.push_str(" no-icon");
    }
    let id = gpui::ElementId::from(gpui::SharedString::from(format!(
        "ctx-{row}-{}",
        sub.map_or(-1, |s| s as i64)
    )));
    let mut el = item_base(id)
        .when(sub.is_none(), |d| d.w_full())
        .cursor_pointer()
        .text_color(rgb(if lit { theme::on(highlight) } else { colour }))
        .when(lit, |d| d.bg(rgb(highlight)))
        // An account in the switcher sits on its own colour, its text by contrast.
        .when(!lit && item.fill.is_some(), |d| {
            let fill = item.fill.unwrap_or_default();
            d.bg(rgb(fill)).text_color(rgb(theme::on(fill)))
        })
        // Every move over the row, not the hover state: a pointer that was already
        // on the row when the menu opened never changes that state.
        .on_mouse_move(
            cx.listener(move |this, event: &gpui::MouseMoveEvent, _, cx| {
                this.menu_hover(path, event.position, cx);
            }),
        )
        .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
            this.menu_pick(path, event.modifiers().shift, cx)
        }));
    el = if in_grid {
        // Emoji in a grid: a square cell, centred.
        el.w(px(36.0))
            .px(px(0.0))
            .py(px(6.0))
            .justify_center()
            .text_size(px(1.1 * theme::REM))
    } else if iconless {
        el.pl(px(36.0)).pr(px(10.0))
    } else {
        el.px(px(10.0))
    };
    if let Some(name) = &item.avatar {
        // A server's or room's picture (its letter, until pictures are fetched here).
        el = el.child(
            div()
                .size(px(20.0))
                .flex_none()
                .child(match menu_pic(menu, item) {
                    MenuPic::Image(image) => {
                        crate::media::avatar(Some(image), name, 20.0, Some(5.0))
                            .text(String::new())
                            .into_any_element()
                    }
                    MenuPic::Waiting => {
                        crate::media::avatar_waiting(20.0, Some(5.0)).into_any_element()
                    }
                    MenuPic::None => crate::media::avatar(None, name, 20.0, Some(5.0))
                        .text(String::new())
                        .into_any_element(),
                })
                .e2e("span", "menu-avatar"),
        );
    }
    if let Some(glyph) = glyph {
        el = el.child(icon(glyph, 16.0).text_color(rgb(if lit || hovered {
            theme::on(highlight)
        } else {
            theme::text_faint()
        })));
    }
    let text = div()
        .child(label.clone())
        .e2e("span", "menu-label")
        .text(label);
    el = if in_grid {
        el.child(text)
    } else {
        el.child(div().flex_1().child(text))
    };
    if item.checked {
        let tick = item.fill.map_or_else(theme::accent, theme::on);
        el = el.child(div().text_color(rgb(tick)).child("✓"));
    }
    if item.has_submenu() {
        el = el.child(div().ml(px(12.0)).child("›").text_color(rgb(if lit {
            theme::on(highlight)
        } else {
            theme::text_faint()
        })));
        if menu.open == Some(row) {
            let cell = menu.row_frame.clone();
            el = el.child(
                canvas(
                    move |bounds, window, _| {
                        if cell.get() != bounds {
                            cell.set(bounds);
                            window.refresh();
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            );
            el = el.child(flyout(menu, row, item, width, height, cx));
        }
    }
    el.e2e(if item.has_submenu() { "div" } else { "button" }, &classes)
        .attr("role", "menuitem")
        .attr("radius", theme::radius_attr(theme::menu_item_radius()))
        .attr("data-lit", lit.to_string())
        .attr(
            "data-bg",
            item.fill.map_or(String::new(), |f| format!("{f:06x}")),
        )
        .attr(
            "data-color",
            item.fill
                .map_or(String::new(), |f| format!("{:06x}", theme::on(f))),
        )
        .attr("data-icon", glyph.unwrap_or(""))
        .into_any_element()
}

/// The flyout of row `row`, beside it (on the other side near the window's edge).
fn flyout(
    menu: &OpenMenu,
    row: usize,
    item: &MenuItem,
    width: f32,
    height: f32,
    cx: &mut Context<Shell>,
) -> AnyElement {
    // Placed from where the row and the flyout were last drawn (a guess until then).
    let guess = gpui::size(
        px(if item.grid { 236.0 } else { 188.0 }),
        px((item.children.len() as f32 * 35.0 + 14.0).min(0.6 * height)),
    );
    let measured = menu
        .flyout_size
        .get()
        .filter(|(r, _)| *r == row)
        .map(|(_, s)| s);
    let size = measured.unwrap_or(guess);
    let frame = menu.row_frame.get();
    let (x, y) = place_flyout(
        Frame {
            x: f32::from(frame.origin.x),
            y: f32::from(frame.origin.y),
            w: f32::from(frame.size.width),
            h: f32::from(frame.size.height),
        },
        (f32::from(size.width), f32::from(size.height)),
        (width, height),
        8.0,
    );
    // Until measured it waits far off to the side, so it is neither drawn nor hit over its menu.
    let (dx, dy) = if measured.is_some() {
        (x - f32::from(frame.origin.x), y - f32::from(frame.origin.y))
    } else {
        (-20000.0, 0.0)
    };
    let size_cell = menu.flyout_size.clone();
    let mut list = div()
        .id("context-flyout")
        .absolute()
        .left(px(dx))
        .top(px(dy))
        .flex()
        .gap(px(2.0))
        .min_w(px(188.0))
        .max_h(px(0.6 * height))
        .p(px(6.0))
        .rounded(px(theme::RADIUS_LG))
        .bg(theme::solid_rail())
        .border_1()
        .border_color(rgba(theme::edge()))
        .shadow_lg()
        .overflow_y_scroll()
        .track_scroll(&menu.flyout_scroll)
        .occlude()
        .font_weight(FontWeight::NORMAL);
    // Hidden until measured, then placed on the next frame.
    if measured.is_none() {
        list = list.opacity(0.0);
    }
    list = list.child(
        canvas(
            move |bounds, window, _| {
                let now = Some((row, bounds.size));
                if size_cell.get().is_none_or(|(r, s)| {
                    r != row
                        || (s.width - bounds.size.width).abs() > px(0.5)
                        || (s.height - bounds.size.height).abs() > px(0.5)
                }) {
                    size_cell.set(now);
                    window.refresh();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0(),
    );
    list = if item.grid {
        list.flex_row().flex_wrap().w(px(236.0))
    } else {
        list.flex_col()
    };
    for (sub, child) in item.children.iter().enumerate() {
        list = list.child(item_el(menu, row, Some(sub), child, width, height, cx));
    }
    list.e2e("div", "context-menu context-submenu")
        .attr("role", "menu")
        .scrollable(std::rc::Rc::new(HandleProbe(menu.flyout_scroll.clone())))
        .into_any_element()
}

/// An interactive volume slider row in a menu.
fn menu_slider_el(
    row: usize,
    label: &str,
    slider: &crate::view_model::menu::MenuSlider,
    cx: &mut Context<Shell>,
) -> AnyElement {
    use std::rc::Rc;
    let max = morpheus_call::MAX_VOLUME;
    let volume = slider.value();
    let percent = (volume * 100.0).round() as u32;
    let bar: Rc<std::cell::Cell<gpui::Bounds<gpui::Pixels>>> = Rc::default();
    let set_at = {
        let bar = bar.clone();
        move |x: gpui::Pixels| -> Option<f32> {
            let bounds = bar.get();
            let width = f32::from(bounds.size.width);
            (width > 0.0).then(|| (f32::from(x - bounds.origin.x) / width).clamp(0.0, 1.0) * max)
        }
    };
    let (down_set, move_set) = (set_at.clone(), set_at);
    let down_kind = slider.clone();
    let move_kind = slider.clone();

    let path = (row, None);
    let id_prefix = match slider {
        crate::view_model::menu::MenuSlider::InputVolume(_) => "input-volume",
        crate::view_model::menu::MenuSlider::OutputVolume(_) => "output-volume",
        crate::view_model::menu::MenuSlider::UserVolume(..) => "user-volume",
        crate::view_model::menu::MenuSlider::StreamVolume(..) => "stream-volume",
    };

    let label_str = label.to_owned();
    div()
        .id(gpui::ElementId::from(gpui::SharedString::from(format!(
            "ctx-slider-{row}"
        ))))
        .relative()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .w_full()
        .px(px(10.0))
        .py(px(6.0))
        .rounded(px(theme::RADIUS_SM))
        // Every move over the row, not the hover state: a pointer that was already
        // on the row when the menu opened never changes that state.
        .on_mouse_move(
            cx.listener(move |this, event: &gpui::MouseMoveEvent, _, cx| {
                this.menu_hover(path, event.position, cx);
            }),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .text_size(px(0.8 * theme::REM))
                .text_color(rgb(theme::text_muted()))
                .child(label_str)
                .child(
                    div()
                        .child(format!("{percent}%"))
                        .e2e("span", "slider-percent"),
                ),
        )
        .child(
            div()
                .id(gpui::ElementId::from(gpui::SharedString::from(format!(
                    "ctx-bar-{row}"
                ))))
                .relative()
                .w_full()
                .h(px(14.0))
                .flex()
                .items_center()
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        if let Some(vol) = (if event.click_count >= 2 {
                            Some(1.0)
                        } else {
                            down_set(event.position.x)
                        }) {
                            match &down_kind {
                                crate::view_model::menu::MenuSlider::InputVolume(_) => {
                                    this.set_input_volume(vol, cx);
                                }
                                crate::view_model::menu::MenuSlider::OutputVolume(_) => {
                                    this.set_output_volume(vol, cx);
                                }
                                crate::view_model::menu::MenuSlider::UserVolume(user, _) => {
                                    this.set_user_volume(user, vol, cx);
                                }
                                crate::view_model::menu::MenuSlider::StreamVolume(user, identity, _) => {
                                    this.set_screen_volume(user, identity, vol, cx);
                                }
                            }
                        }
                    }),
                )
                .on_mouse_move(
                    cx.listener(move |this, event: &gpui::MouseMoveEvent, _, cx| {
                        if event.pressed_button == Some(MouseButton::Left)
                            && let Some(vol) = move_set(event.position.x)
                        {
                            match &move_kind {
                                crate::view_model::menu::MenuSlider::InputVolume(_) => {
                                    this.set_input_volume(vol, cx);
                                }
                                crate::view_model::menu::MenuSlider::OutputVolume(_) => {
                                    this.set_output_volume(vol, cx);
                                }
                                crate::view_model::menu::MenuSlider::UserVolume(user, _) => {
                                    this.set_user_volume(user, vol, cx);
                                }
                                crate::view_model::menu::MenuSlider::StreamVolume(user, identity, _) => {
                                    this.set_screen_volume(user, identity, vol, cx);
                                }
                            }
                        }
                    }),
                )
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(
                    canvas(move |bounds, _, _| bar.set(bounds), |_, _, _, _| {})
                        .absolute()
                        .inset_0(),
                )
                .child(
                    slider_bar(4.0, volume / max)
                    .e2e("div", "slider-track"),
                )
                .e2e("div", &format!("menu-slider {id_prefix}"))
                .attr("data-value", percent.to_string()),
        )
        .e2e("div", &format!("context-slider {id_prefix}"))
        .into_any_element()
}

/// A whole slider bar, the one every slider uses (#1060): the track `h` px high, its
/// unfilled part, the filled part up to `fraction` (0 to 1) and the thumb, all in the colours
/// the theme derives with a 3:1 floor against any surface (`theme::slider`).
pub(crate) fn slider_bar(h: f32, fraction: f32) -> gpui::Div {
    let colours = theme::slider();
    slider_track(
        h,
        div().size_full().bg(rgb(colours.unfilled)).child(
            div()
                .h_full()
                .w(gpui::relative(fraction.clamp(0.0, 1.0)))
                .bg(rgb(colours.filled)),
        ),
    )
    .child(slider_handle(fraction, h))
}

/// The round knob on a slider's track, `fraction` of the way along, centred on a track `h`
/// px high; a ring in the filled colour round a face that reads on it.
pub(crate) fn slider_handle(fraction: f32, h: f32) -> impl IntoElement {
    let colours = theme::slider();
    div()
        .absolute()
        .top(px((h - 16.0) / 2.0))
        .left(gpui::relative(fraction.clamp(0.0, 1.0)))
        .ml(px(-8.0))
        .size(px(16.0))
        .rounded_full()
        .shadow_sm()
        .bg(rgb(colours.thumb))
        .border_2()
        .border_color(rgb(colours.filled))
        .e2e("div", "slider-handle")
}

/// The track of a slider: `h` px high, fully rounded, with `track` (usually a gradient or
/// a fill) clipped to those ends.
pub(crate) fn slider_track(h: f32, track: impl IntoElement) -> gpui::Div {
    div()
        .relative()
        .w_full()
        .h(px(h))
        .rounded_full()
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded_full()
                .overflow_hidden()
                .child(track),
        )
}
