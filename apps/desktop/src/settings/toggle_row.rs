//! The shared settings toggle row (#797): a setting that is just a switch.
//!
//! The whole row is the control: clicking anywhere on it — the label, the
//! description, the empty space, the switch itself — flips it, the pointer is
//! a pointer over all of it, and the hover fill covers the whole row. It is
//! one keyboard focus stop too: Tab reaches it, and Space or Enter flips it.
//! Every settings page builds its switches here, never a bare switch beside a
//! label.

use std::rc::Rc;

use gpui::{
    AnyElement, ClickEvent, Context, Div, ElementId, SharedString, Stateful, Window, div,
    prelude::*, px, rgb, rgba,
};

use super::{SECTION_PAD, SettingsView};
use crate::tab::Tabbable as _;
use crate::view_model::i18n::t;
use crate::{e2e::E2eExt as _, theme, tooltip::TipExt as _};

/// How far the hover fill reaches past the row's text, into the section's
/// padding: the text stays lined up with the rest of the page.
const ROW_INSET: f32 = 8.0;

/// A setting with a switch beside its name, what it does in `hint` (drawn
/// under the name when it is not empty), and a tooltip after the name.
pub(crate) fn toggle_row(
    owner: &SettingsView,
    cx: &Context<SettingsView>,
    class: &'static str,
    switch: &'static str,
    label: &'static str,
    hint: &'static str,
    on: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    toggle_row_ext(
        owner,
        cx,
        class,
        switch,
        label,
        hint,
        (!hint.is_empty()).then_some(hint),
        on,
        false,
        on_click,
    )
    .into_any_element()
}

/// [`toggle_row`] with a tooltip even when it has no hint under the name.
pub(crate) fn toggle_row_with_tip(
    owner: &SettingsView,
    cx: &Context<SettingsView>,
    class: &'static str,
    switch: &'static str,
    label: &'static str,
    hint: &'static str,
    tip: Option<&'static str>,
    on: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    toggle_row_ext(
        owner, cx, class, switch, label, hint, tip, on, false, on_click,
    )
    .into_any_element()
}

/// The whole row: the switch never takes a click of its own, so the row's
/// handler sees every one (a disabled row takes none).
#[allow(clippy::too_many_arguments)]
pub(crate) fn toggle_row_ext(
    owner: &SettingsView,
    cx: &Context<SettingsView>,
    class: &'static str,
    switch: &'static str,
    label: &'static str,
    hint: &'static str,
    tip: Option<&'static str>,
    on: bool,
    disabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> crate::e2e::Tagged<Stateful<Div>> {
    // The label, the hint under it and the tip are the row's own text: translate
    // them here, as `switch_row` did, so no page passes a translated label twice.
    let label = t(label);
    let hint = t(hint);
    let tip = tip.map(t);
    let on_click = Rc::new(on_click);
    let focus = owner.toggle_row_focus(switch, cx);
    let hovered = !disabled && owner.toggle_row_hovered(switch);
    let hover_bg = theme::bg_hover();
    // Concentric with the settings card (theme::RADIUS_XL): the fill is inset
    // the section's padding less the row's own inset, and at least the
    // theme's small radius (a hint of a corner at this inset would be a nick).
    let radius = theme::inner_radius_at_least(
        theme::RADIUS_XL,
        SECTION_PAD - ROW_INSET,
        theme::RADIUS_SM,
    );

    // The knob slides between its two ends (and the track and the knob change colour) over the
    // short ease, instead of jumping.
    let slide = crate::motion::eased(&format!("knob-{switch}"), if on { 1.0 } else { 0.0 }, cx);
    let knob = div()
        .id(ElementId::from(SharedString::from(format!("knob-{switch}"))))
        .transition_colours()
        .absolute()
        .top(px(2.0))
        .left(px(2.0 + 18.0 * slide))
        .size(px(16.0))
        .rounded_full()
        .bg(rgb(theme::on(if on {
            theme::accent_solid()
        } else {
            theme::bg_input()
        })));
    let toggle = div()
        .id(switch)
        .transition_colours()
        .relative()
        .flex_none()
        .w(px(38.0))
        .h(px(20.0))
        .rounded_full()
        .bg(if on {
            rgb(theme::accent_solid())
        } else {
            theme::fill_input()
        })
        .when(disabled, |d| d.opacity(0.5))
        .child(knob)
        .e2e("button", switch)
        .attr("id", switch)
        .attr("data-on", on.to_string())
        .when(disabled, |d| d.attr("disabled", "true"));

    let mut label_row = div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .child(
            div()
                .child(label.clone())
                .e2e("span", "toggle-row-label")
                .text(label.clone()),
        );
    if let Some(tip_text) = tip {
        label_row = label_row.child(
            div()
                .id(ElementId::from(SharedString::from(format!("tip-{switch}"))))
                .flex()
                .items_center()
                .cursor_default()
                // The tooltip is its own target: clicking it must not flip the row.
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(
                    crate::icons::icon("info", 14.0)
                        .text_color(rgb(theme::text_muted())),
                )
                .tip(tip_text.clone())
                .e2e("span", "info-icon")
                .attr("title", tip_text),
        );
    }
    let mut text_col = div()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .min_w_0()
        .child(label_row);
    if !hint.is_empty() {
        text_col = text_col.child(
            div()
                .text_size(px(0.75 * theme::REM))
                .text_color(rgb(theme::text_muted()))
                .child(hint.clone())
                .e2e("span", "toggle-row-hint")
                .text(hint.clone()),
        );
    }

    let mut row = div()
        .id(ElementId::from(SharedString::from(format!("row-{switch}"))))
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .mt(px(6.0))
        .px(px(ROW_INSET))
        .mx(px(-ROW_INSET))
        .py(px(4.0))
        .rounded(px(radius))
        .when(hovered, |d| d.bg(rgba(hover_bg)))
        .when(disabled, |d| d.cursor_not_allowed())
        .child(text_col)
        .child(toggle);
    if !disabled {
        let clicked = on_click.clone();
        row = row
            .cursor_pointer()
            .on_click(move |event, window, cx| clicked(event, window, cx))
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                let now = if *over {
                    Some(switch)
                } else if this.toggle_hovered == Some(switch) {
                    None
                } else {
                    return;
                };
                if this.toggle_hovered != now {
                    this.toggle_hovered = now;
                    cx.notify();
                }
            }))
            .tabbable()
            .track_focus(&focus);
    }
    row.e2e("div", class)
        .attr("id", format!("row-{switch}"))
        .attr("data-toggle-row", switch)
        // The noise page's switches are found by their key.
        .attr("data-key", switch)
        .attr("role", "switch")
        .attr("data-hover-bg", format!("{hover_bg:06x}"))
        .attr(
            "data-bg",
            if hovered {
                format!("{hover_bg:06x}")
            } else {
                String::new()
            },
        )
        .attr("cursor", if disabled { "not-allowed" } else { "pointer" })
        .focusable(&focus)
        .text(if hint.is_empty() {
            label.to_string()
        } else {
            format!("{label} {hint}")
        })
}

impl SettingsView {
    /// Whether the pointer is over the toggle row `switch` (its hover fill is
    /// drawn, and noted for the tests in the row's `data-bg`).
    pub(super) fn toggle_row_hovered(&self, switch: &str) -> bool {
        self.toggle_hovered == Some(switch)
    }

    /// The one keyboard focus stop of the toggle row `switch`; kept so Tab
    /// reaches it, Space and Enter flip it, and a click gives it the focus.
    pub(super) fn toggle_row_focus(
        &self,
        switch: &'static str,
        cx: &Context<Self>,
    ) -> gpui::FocusHandle {
        if let Some(focus) = self.toggle_focus.borrow().get(switch) {
            return focus.clone();
        }
        let focus = cx.focus_handle().tab_stop(true).tab_index(0);
        self.toggle_focus
            .borrow_mut()
            .insert(switch, focus.clone());
        focus
    }
}
