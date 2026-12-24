//! The colour menu of Settings > Appearance (#315, #354): the Custom theme tile opens it as a
//! popover under the tile. It holds the hex box, the picker and the recent colours, in that
//! order; Escape or a click outside closes it.

use std::{cell::Cell, rc::Rc};

use gpui::{
    AnyElement, App, Corner, FocusHandle, IntoElement, KeyDownEvent, MouseButton, MouseUpEvent,
    Window, anchored, deferred, div, prelude::*, px, rgba,
};

use crate::{e2e::E2eExt as _, theme, tooltip::TipExt as _};

/// The tooltip of the Custom tile's palette icon.
pub fn tip() -> &'static str {
    crate::view_model::i18n::ts("Pick a colour")
}

/// The popover around `content`; `close` runs on Escape and `click_outside` once a click outside
/// it is done (pressed and released outside), and `focus` is the popover's, so Escape reaches it.
/// It closes on the release, not the press: closing at the press redraws the page before the
/// release, and the click that closed it, on another button, was lost (#359). `pressed_outside`
/// is the popover's memory of a press outside, across redraws.
pub fn popover(
    content: AnyElement,
    focus: &FocusHandle,
    pressed_outside: Rc<Cell<bool>>,
    close: impl Fn(&mut Window, &mut App) + 'static + Clone,
    click_outside: impl Fn(&MouseUpEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let (outside, inside) = (pressed_outside.clone(), pressed_outside.clone());
    let close_btn = close.clone();
    let close_button = div()
        .id("colour-popover-close")
        .absolute()
        .top(px(10.0))
        .right(px(10.0))
        .size(px(24.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(theme::RADIUS_SM))
        .cursor_pointer()
        .text_color(rgba(theme::text_muted()))
        .hover(|s| s.bg(rgba(theme::bg_hover())).text_color(rgba(theme::text())))
        .child(crate::icons::icon("x", 14.0))
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            cx.stop_propagation();
            close_btn(window, cx);
        })
        .tip(crate::view_model::i18n::ts("Close (Esc)"))
        .e2e("button", "colour-popover-close")
        .attr("title", "Close");
    let panel = div()
        .id("colour-popover")
        .relative()
        .track_focus(focus)
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            if event.keystroke.key == "escape" {
                cx.stop_propagation();
                close(window, cx);
            }
        })
        .on_mouse_down_out(move |event, _, _| outside.set(event.button == MouseButton::Left))
        .on_mouse_up_out(MouseButton::Left, move |event, window, cx| {
            if pressed_outside.take() {
                click_outside(event, window, cx);
            }
        })
        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
            inside.set(false);
            cx.stop_propagation();
        })
        .mt(px(6.0))
        .p(px(12.0))
        .pr(px(36.0))
        .rounded(px(theme::RADIUS_LG))
        .bg(theme::solid_rail())
        .border_1()
        .border_color(rgba(theme::edge()))
        .shadow_lg()
        .child(content)
        .child(close_button);
    let panel = crate::motion::rise_in(panel, "colour-popover-in")
        .e2e("div", "colour-popover custom-colour")
        .focusable(focus);
    deferred(
        anchored()
            .anchor(Corner::TopLeft)
            .snap_to_window_with_margin(px(8.0))
            .child(panel),
    )
    .with_priority(30)
    .into_any_element()
}
