//! The pill along the bottom of the rail an sidebar
//! (`crates/ui/src/components/user_bar.rs`): your avatar and name, mute,
//! deafen and the settings gear. The old account-switcher menu behind the chip
//! is gone (#693): "Switch Account" in the expanded panel shows the hover
//! flyout instead. Calls and settings come with their screens.

use crate::view_model::i18n::ts;
use gpui::{Context, FontWeight, IntoElement, div, prelude::*, px, rgb, rgba};

use crate::tooltip::TipExt as _;
use crate::{
    e2e::E2eExt as _,
    icons::{icon, icon_inherit},
    media::avatar,
    shell::Shell,
    theme,
    view_model::keys::SettingsFocus,
};

/// The user pill's row is a rounded rectangle: the profile chip and the buttons are inset evenly in it (#505).
const CHIP_H: f32 = 40.0;
const GHOST: f32 = 32.0;
/// Width of the floating user-profile popover (matches the sidebar / card width ~240-280px).
const USER_PANEL_W: f32 = 240.0;
/// Each button's background rounding matches the profile chip so hover highlights are consistent.
const CHIP_R: f32 = theme::RADIUS_LG - (theme::BOTTOM_H - CHIP_H) / 2.0;
/// A button at the pill's end is inset evenly (as far from the end as from the bottom), rounded to match.
fn ghost_r() -> f32 {
    theme::inner_radius_at_least(
        theme::BAR_R,
        theme::inset_in(theme::BOTTOM_H, GHOST),
        theme::RADIUS_SM,
    )
}

fn ghost(
    id: &'static str,
    glyph: &str,
    title: &str,
    classes: &str,
    on_click: Option<Box<dyn Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App)>>,
) -> impl IntoElement {
    div()
        .id(id)
        .when_some(on_click, |d, f| d.on_click(f))
        .size(px(GHOST))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(ghost_r()))
        .text_color(rgb(theme::text_muted()))
        .cursor_pointer()
        .hover(|s| {
            s.bg(gpui::rgba(theme::bg_hover()))
                .text_color(rgb(theme::text()))
        })
        .child(icon_inherit(glyph, 18.0))
        .tip(title.to_owned())
        .e2e("button", classes)
        .attr("title", title)
        .attr("radius", theme::radius_attr(ghost_r()))
}

pub fn render(shell: &Shell, window: &gpui::Window, cx: &mut Context<Shell>) -> impl IntoElement {
    let user_id = shell
        .session
        .as_ref()
        .and_then(|s| s.user_id())
        .map(|id| id.to_string())
        .unwrap_or_default();
    // A display name, never the raw Matrix ID.
    let (name, media) = match &shell.profile {
        Some(profile) => (profile.name.clone(), profile.avatar.clone()),
        None => (user_id.trim_start_matches('@').to_owned(), None),
    };
    let picture = shell.picture(&media, 34);
    if !user_id.is_empty() && (media.is_none() || picture.is_some()) {
        looks::remember(&user_id, theme::accent_solid(), picture.as_ref());
    }
    let (name, user_id) = (crate::streamer::name(&name), crate::streamer::id(&user_id));
    let chip = div()
        .id("profile-chip")
        .flex_1()
        .min_w_0()
        .h(px(CHIP_H))
        .flex()
        .items_center()
        .gap(px(8.0))
        .px(px(theme::inset_in(CHIP_H, 34.0)))
        .rounded(px(CHIP_R))
        .cursor_pointer()
        .when(shell.user_panel_open, |d| {
            d.bg(gpui::rgba(theme::bg_selected()))
        })
        .hover(|s| s.bg(gpui::rgba(theme::bg_hover())))
        // Left click or right click on your own chip: toggle the inline profile card.
        .on_click(cx.listener(|this, _, _, cx| this.toggle_user_panel(cx)))
        .on_mouse_down(
            gpui::MouseButton::Right,
            cx.listener(|this, _event: &gpui::MouseDownEvent, _, cx| {
                cx.stop_propagation();
                this.toggle_user_panel(cx)
            }),
        )
        .child(avatar(picture, &name, 34.0, None))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(0.85 * theme::REM))
                .child(name.clone())
                .e2e("span", "user")
                .text(name),
        )
        .e2e("button", "profile-chip")
        .attr("title", user_id)
        .attr("radius", theme::radius_attr(CHIP_R));
    // The mic and its arrow are one thing: red together when muted.
    let voice = shell.calls.voice;
    let pair = |id: &'static str,
                glyph: &'static str,
                title: &'static str,
                classes: &'static str,
                active: bool,
                toggle: fn(&mut Shell, &mut Context<Shell>),
                speakers: bool,
                arrow_title: &'static str,
                cx: &mut Context<Shell>| {
        let colour = if active {
            theme::danger()
        } else {
            theme::text_muted()
        };
        let tint = |alpha: u32| gpui::rgba((theme::danger() << 8) | alpha);
        let slot = crate::menu::AnchorSlot::new(crate::view_model::menu::Side::Right);
        let main = div()
            .id(id)
            .size(px(GHOST))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_l(px(ghost_r()))
            .cursor_pointer()
            .when(active, |d| d.bg(tint(0x2e)))
            .hover(|s| {
                if active {
                    s.bg(tint(0x47))
                } else {
                    s.bg(gpui::rgba(theme::bg_hover()))
                }
            })
            .child(icon(glyph, 18.0).text_color(rgb(colour)))
            .on_click(cx.listener(move |this, _, _, cx| toggle(this, cx)))
            .child(slot.probe())
            .on_mouse_down(
                gpui::MouseButton::Right,
                cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    slot.note();
                    this.open_audio_menu(speakers, false, event.position, cx)
                }),
            )
            .tip(title.to_owned())
            .e2e("button", classes)
            .attr("data-color", if active { "#ff6b6b" } else { "#8a90a2" })
            .attr("radius", theme::radius_attr(ghost_r()))
            .attr("data-bg", if active { "#ff6b6b2e" } else { "" })
            .attr("title", title);
        let arrow = div()
            .id(gpui::SharedString::from(format!("{id}-menu")))
            .w(px(16.0))
            .h(px(GHOST))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_r(px(ghost_r()))
            .cursor_pointer()
            .when(active, |d| d.bg(tint(0x2e)))
            .hover(|s| {
                if active {
                    s.bg(tint(0x47))
                } else {
                    s.bg(gpui::rgba(theme::bg_hover()))
                }
            })
            .child(icon("chevron-down", 12.0).text_color(rgb(colour)))
            .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                this.open_audio_menu(speakers, true, event.position(), cx)
            }))
            .tip(arrow_title.to_owned())
            .e2e("button", "ghost device-menu-button")
            .attr("data-color", if active { "#ff6b6b" } else { "#8a90a2" })
            .attr("data-bg", if active { "#ff6b6b2e" } else { "" })
            .attr("title", arrow_title);
        div().flex().gap(px(1.0)).child(main).child(arrow).e2e(
            "div",
            if active {
                "device-pair active"
            } else {
                "device-pair"
            },
        )
    };
    let mute = pair(
        "mute",
        if voice.mic_off() { "mic-off" } else { "mic" },
        voice.mute_title(),
        if voice.mic_off() {
            "ghost mute-button active"
        } else {
            "ghost mute-button"
        },
        voice.mic_off(),
        Shell::toggle_mute,
        false,
        ts("Microphone"),
        cx,
    );
    let deafen = pair(
        "deafen",
        if voice.deafened {
            "headphone-off"
        } else {
            "headphones"
        },
        voice.deafen_title(),
        if voice.deafened {
            "ghost deafen-button active"
        } else {
            "ghost deafen-button"
        },
        voice.deafened,
        Shell::toggle_deafen,
        true,
        ts("Speaker"),
        cx,
    );
    let row = div()
        .flex()
        .items_center()
        .gap(px(4.0))
        .h(px(theme::BOTTOM_H))
        .pl(px(theme::inset_in(theme::BOTTOM_H, CHIP_H)))
        .pr(px(theme::inset_in(theme::BOTTOM_H, GHOST)))
        .child(div().flex().flex_1().min_w_0().items_center().child(chip))
        .child(mute)
        .child(deafen)
        .child(ghost(
            "settings",
            "settings",
            ts("Settings (Ctrl+,)"),
            "ghost settings-button",
            Some(Box::new(cx.listener(|this, _, _, cx| {
                this.open_settings(SettingsFocus::None, cx)
            }))),
        ))
        .e2e("div", "user-row");
    // In a call, its controls sit at the top of this card.
    let join_error = crate::call_ui::join_error(shell, cx);
    let voice_panel = crate::call_ui::voice_panel(shell, cx);
    let expanded = shell
        .user_panel_open
        .then(|| render_expanded_panel(shell, window, cx));
    let pill = div()
        .w_full()
        .flex()
        .flex_col()
        .rounded(px(theme::BAR_R))
        .bg(theme::fill_card())
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
            cx.stop_propagation();
        })
        .on_mouse_down(gpui::MouseButton::Right, |_, _, cx| {
            cx.stop_propagation();
        })
        .children(join_error)
        .children(voice_panel)
        .child(row)
        .e2e(
            "div",
            if shell.user_panel_open {
                "user-pill user-pill-expanded"
            } else {
                "user-pill"
            },
        )
        .attr("data-expanded", shell.user_panel_open.to_string())
        .attr("radius", theme::radius_attr(theme::BAR_R));
    // The band is the rail's fill under the rail and the sidebar's under the list: the
    // same flat fills as the columns above, so a see-through window shows no seam or
    // extra layer; the pill floats on it.
    div()
        .w_full()
        .flex_none()
        .relative()
        .flex()
        .flex_col()
        .px(px(8.0))
        .pb(px(theme::BOTTOM_GAP))
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .child(
                    div()
                        .w(px(theme::RAIL_W))
                        .h_full()
                        .flex_none()
                        .bg(theme::fill_rail()),
                )
                .child(div().h_full().flex_1().bg(theme::fill_sidebar())),
        )
        .child(pill)
        // The profile popover floats above the pill; it does not push the
        // bottom bar or anything above it.
        .children(expanded)
        .e2e("footer", "sidebar-footer user-bar")
}

fn render_expanded_panel(shell: &Shell, window: &gpui::Window, cx: &mut Context<Shell>) -> gpui::AnyElement {
    let user_id = shell
        .session
        .as_ref()
        .and_then(|s| s.user_id())
        .map(|id| id.to_string())
        .unwrap_or_default();
    let (name, media, status_text) = match &shell.profile {
        Some(profile) => (
            profile.name.clone(),
            profile.avatar.clone(),
            profile.status.as_deref().map(|s| crate::view_model::game::plain(s).to_owned()),
        ),
        None => (user_id.trim_start_matches('@').to_owned(), None, None),
    };
    let display_name = if name.is_empty() {
        if user_id.is_empty() {
            ts("You").to_owned()
        } else {
            user_id.trim_start_matches('@').to_owned()
        }
    } else {
        name
    };
    let picture = shell
        .picture(&media, 72)
        .or_else(|| shell.picture(&media, 34));
    let (display_name, display_user_id) = (
        crate::streamer::name(&display_name),
        crate::streamer::id(&user_id),
    );

    let tint = picture
        .as_ref()
        .and_then(|image| crate::media::card_color_of(image));
    let banner = div()
        .relative()
        .flex_none()
        .h(px(64.0))
        .w_full()
        .rounded_t(px(theme::inner_radius(theme::RADIUS_XL, 1.0)))
        // The gradient is always drawn; the picture's tint fades in over it (#1029).
        .bg(gpui::linear_gradient(
            135.0,
            gpui::linear_color_stop(rgb(theme::accent_strong()), 0.0),
            gpui::linear_color_stop(rgb(theme::banner_end()), 1.0),
        ))
        .when_some(tint, |d, color| {
            d.child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded_t(px(theme::inner_radius(theme::RADIUS_XL, 1.0)))
                    .bg(rgb(color))
                    .opacity(crate::motion::arrived("user-panel-banner-tint")),
            )
        })
        .e2e("div", "user-panel-banner");

    // Avatar circle overlapping the banner; clicking it opens the full profile
    // (same as the thread-view profile card's avatar).
    let avatar_el = div()
        .id("user-panel-avatar")
        .size(px(68.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .mt(px(-34.0))
        .ml(px(16.0))
        .rounded_full()
        .bg(theme::solid_sidebar())
        .border_4()
        .border_color(theme::solid_sidebar())
        .cursor_pointer()
        .hover(|s| s.opacity(0.9))
        .on_click(cx.listener(|this, _, _, cx| {
            if let Some(own) = this.session.as_ref().and_then(|s| s.user_id()) {
                this.open_profile(own, None, None, cx);
            }
        }))
        .child(avatar(picture, &display_name, 60.0, None))
        .e2e("button", "user-panel-avatar")
        .attr("title", ts("View Profile"));

    let (status_val, is_placeholder) =
        match status_text.as_ref().filter(|st| !st.trim().is_empty()) {
            Some(st) => (st.clone(), false),
            None => (ts("Set status").to_owned(), true),
        };
    let status_row = Some(
        div()
            .id("user-panel-status")
            .flex()
            .items_center()
            .gap(px(6.0))
            .min_w_0()
            .mt(px(4.0))
            .px(px(8.0))
            .py(px(4.0))
            .rounded(px(theme::RADIUS_SM))
            .bg(rgba(theme::bg_hover()))
            .text_size(px(0.85 * theme::REM))
            .text_color(rgb(theme::text()))
            .cursor_pointer()
            .hover(|s| s.bg(gpui::rgba(theme::bg_selected())))
            .on_click(cx.listener(|this, _, _, cx| {
                this.user_panel_open = false;
                this.open_room_dialog(
                    crate::view_model::room_dialogs::RoomDialogKind::SetStatus,
                    cx,
                );
            }))
            .child(icon("smile", 14.0).text_color(rgb(theme::text_muted())))
            .child(
                div()
                    .flex_1()
                    .truncate()
                    .text_color(crate::motion::eased_colour(
                        "user-panel-status-tint",
                        is_placeholder,
                        rgb(theme::text()),
                        rgb(theme::text_muted()),
                    ))
                    .child(status_val.clone())
                    .e2e("span", "user-panel-status-text")
                    .text(status_val),
            )
            .child(icon("pencil", 14.0).text_color(rgb(theme::text_muted())))
            .e2e("div", "user-panel-status"),
    );

    let copy_id = if !display_user_id.is_empty() {
        display_user_id.clone()
    } else {
        format!("@{user_id}")
    };

    let user_info = div()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .px(px(16.0))
        .pt(px(8.0))
        .pb(px(12.0))
        .child(
            div()
                .font_weight(FontWeight::BOLD)
                .text_size(px(1.2 * theme::REM))
                .text_color(rgb(theme::text()))
                .child(display_name.clone())
                .e2e("span", "user-panel-name")
                .text(display_name),
        )
        .child(
            div()
                .id("user-panel-id")
                .text_size(px(0.85 * theme::REM))
                .text_color(rgb(theme::text_muted()))
                .cursor_pointer()
                .hover(|s| s.underline())
                .on_click(cx.listener({
                    let copy_id = copy_id.clone();
                    move |this, _, _, cx| {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(copy_id.clone()));
                        this.toast(ts("Copied to clipboard"), cx);
                    }
                }))
                .child(if !display_user_id.is_empty() {
                    display_user_id.clone()
                } else {
                    format!("@{user_id}")
                })
                .e2e("span", "user-panel-id")
                .text(if !display_user_id.is_empty() {
                    display_user_id.clone()
                } else {
                    format!("@{user_id}")
                }),
        )
        .children(status_row);

    let divider = div().w_full().h(px(1.0)).bg(rgba(theme::bg_hover()));

    let action_item =
        |id: &'static str,
         glyph: &'static str,
         label: &'static str,
         danger: bool,
         active: bool,
         on_click: Box<dyn Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App)>| {
            let text_color = if danger || active {
                theme::danger()
            } else {
                theme::text()
            };
            // A row of the shared menu item (#757): the same base, padding and full-width
            // highlight as every right-click menu.
            crate::menu::item_base(id.into())
                .w_full()
                .px(px(10.0))
                .cursor_pointer()
                .text_color(rgb(text_color))
                .hover(move |s| crate::menu::lit(s, danger))
                .on_click(on_click)
                .child(crate::icons::icon_inherit(glyph, 16.0))
                .child(
                    div()
                        .flex_1()
                        .truncate()
                        .text_size(px(0.9 * theme::REM))
                        .child(label)
                        .e2e("span", "action-label")
                        .text(label),
                )
                .e2e(
                    "button",
                    &format!(
                        "{} {}",
                        if danger {
                            "quick-action context-item danger"
                        } else if active {
                            "quick-action context-item active"
                        } else {
                            "quick-action context-item"
                        },
                        id
                    ),
                )
                .attr("id", id)
                .attr("title", label)
                .attr("radius", theme::radius_attr(theme::menu_item_radius()))
        };

    let view_profile = action_item(
        "panel-view-profile",
        "user",
        ts("View Profile"),
        false,
        false,
        Box::new(cx.listener(|this, _, _, cx| {
            this.user_panel_open = false;
            if let Some(own) = this.session.as_ref().and_then(|s| s.user_id()) {
                this.open_profile(own, None, None, cx);
            }
        })),
    );

    // "Switch Account": hovering shows the account switcher flyout beside it
    // (#684); clicking only toggles/locks that flyout open — it never opens
    // the old account-switcher menu (#693).
    let switch_account = crate::menu::item_base("panel-switch-account".into())
        .w_full()
        .px(px(10.0))
        .cursor_pointer()
        .text_color(rgb(theme::text()))
        .hover(|s| crate::menu::lit(s, false))
        .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
            this.set_hover_switch_account(*hovered, cx);
        }))
        .on_click(cx.listener(|this, _, _, cx| {
            this.toggle_account_flyout(cx);
        }))
        .child(crate::icons::icon_inherit("users", 16.0))
        .child(
            div()
                .flex_1()
                .truncate()
                .text_size(px(0.85 * theme::REM))
                .child(ts("Switch Account"))
                .e2e("span", "action-label")
                .text(ts("Switch Account")),
        )
        .child(crate::icons::icon_inherit("chevron-right", 14.0))
        .when(shell.account_flyout_open, |d| {
            d.child(render_account_flyout(shell, window, cx))
        })
        .e2e("button", "quick-action context-item panel-switch-account")
        .attr("id", "panel-switch-account")
        .attr("title", ts("Switch Account"))
        .attr("radius", theme::radius_attr(theme::menu_item_radius()));

    let sign_out = action_item(
        "panel-sign-out",
        "log-out",
        ts("Sign Out"),
        true,
        false,
        Box::new(cx.listener(|this, _, _, cx| {
            this.user_panel_open = false;
            this.dialog_open(
                crate::dialogs::Dialog::Confirm(
                    crate::view_model::menu::confirm_sign_out(),
                    crate::view_model::menu::ConfirmAction::SignOut,
                ),
                cx,
            );
        })),
    );

    let actions = div()
        .flex()
        .flex_col()
        .flex_none()
        .gap(px(2.0))
        .p(px(6.0))
        .child(view_profile)
        .child(switch_account)
        .child(sign_out)
        .e2e("div", "user-panel-actions");

    // Floating vertical card menu, like a right-click menu, not an inline
    // expansion of the bottom pill.
    // Anchored so its bottom sits flush above the profile button / user bar,
    // above the pill, aligned to its left edge (#698).
    let card = div()
        .occlude()
        .absolute()
        .bottom(px(theme::BOTTOM_H + theme::BOTTOM_GAP))
        .left(px(8.0))
        .w(px(USER_PANEL_W))
        .flex()
        .flex_col()
        .rounded(px(theme::RADIUS_XL))
        .bg(theme::solid_sidebar())
        .border_1()
        .border_color(rgba(theme::edge()))
        .shadow_lg()
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
            cx.stop_propagation();
        })
        .on_mouse_down(gpui::MouseButton::Right, |_, _, cx| {
            cx.stop_propagation();
        })
        .child(banner)
        .child(avatar_el)
        .child(user_info)
        .child(divider)
        .child(actions);
    let card = crate::motion::appear(card, "user-panel-in", |el, t| {
        el.opacity(t)
            .bottom(px(theme::BOTTOM_H + theme::BOTTOM_GAP - crate::motion::RISE * (1.0 - t)))
    })
    .e2e("div", "user-panel-expanded");

    gpui::deferred(card).with_priority(30).into_any_element()
}

/// Width of the account-switcher flyout beside "Switch Account" (#684).
const ACCOUNT_FLYOUT_W: f32 = 220.0;

/// Width of the transparent hit-area bridge across the gap between the
/// "Switch Account" row and the flyout, so moving the cursor between them
/// never drops hover (#693).
const ACCOUNT_FLYOUT_BRIDGE_W: f32 = 8.0;

/// The hover flyout beside "Switch Account" (#684): every account stored on
/// this device (name, handle, picture; click to switch) plus "Add Account".
fn render_account_flyout(shell: &Shell, window: &gpui::Window, cx: &mut Context<Shell>) -> gpui::AnyElement {
    let own = shell
        .session
        .as_ref()
        .and_then(|s| s.user_id())
        .map(|id| id.to_string());

    const MARGIN: f32 = 8.0;
    let viewport = window.viewport_size();
    let win_w = f32::from(viewport.width);
    let win_h = f32::from(viewport.height);

    // Switch Account row is inside `card` at the bottom of the window:
    // card has bottom 58px (BOTTOM_H 50 + BOTTOM_GAP 8).
    // actions has padding 6px, and contains sign_out (36px) + gap (2px) below Switch Account.
    // So Switch Account bottom is at `win_h - 102.0` in window coordinates.
    // Aligning the flyout's bottom with Switch Account (#709):
    // default offset is -2px (overhangs 2px below switch account bottom, matching previous top offset).
    let mut bottom_offset = -2.0_f32;
    // Ensure flyout bottom does not overflow window bottom:
    let flyout_bottom_in_window = win_h - 102.0 - bottom_offset;
    if flyout_bottom_in_window > win_h - MARGIN {
        bottom_offset = (MARGIN - 102.0).max(bottom_offset);
    }
    let flyout_bottom_in_window = win_h - 102.0 - bottom_offset;

    // The flyout opens upward (#709): its top must not overflow the top of the window (>= MARGIN).
    // Clamp max height to the space available from the top margin down to flyout bottom (#709).
    let max_h = (flyout_bottom_in_window - MARGIN).max(40.0);

    // Horizontal placement:
    // card left is 8.0, actions padding is 6.0, so switch_account left in window is 14.0.
    // flyout right in window is `14.0 + left_offset + ACCOUNT_FLYOUT_W`.
    // Clamp left_offset so it stays inside window right bounds (win_w - MARGIN).
    let max_left = win_w - MARGIN - ACCOUNT_FLYOUT_W - 14.0;
    let min_left = MARGIN + ACCOUNT_FLYOUT_BRIDGE_W - 14.0;
    let left_offset = USER_PANEL_W.min(max_left).max(min_left);
    let max_w = (win_w - 2.0 * MARGIN).max(80.0);

    let mut col = div()
        .id("account-flyout")
        .occlude()
        .absolute()
        // No dead gap between the row and the flyout (#693): start flush at
        // the panel edge (was `USER_PANEL_W + 4.0`, a 4px dead gap)...
        .left(px(left_offset))
        // Open upward by default (#709): align bottom with Switch Account row
        // so it extends into ample space above the user bar.
        .bottom(px(bottom_offset))
        .max_h(px(max_h))
        .max_w(px(max_w + ACCOUNT_FLYOUT_BRIDGE_W))
        .overflow_y_scroll()
        // ...and keep a transparent hit-area bridge across the gap (shift
        // back left, then re-pad so content stays put; nothing is painted).
        .ml(px(-ACCOUNT_FLYOUT_BRIDGE_W))
        .pl(px(ACCOUNT_FLYOUT_BRIDGE_W))
        .w(px(ACCOUNT_FLYOUT_W + ACCOUNT_FLYOUT_BRIDGE_W))
        .flex()
        .flex_col()
        .gap(px(2.0))
        .p(px(6.0))
        .rounded(px(theme::RADIUS_LG))
        .bg(theme::solid_sidebar())
        .border_1()
        .border_color(rgba(theme::edge()))
        .shadow_lg()
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(gpui::MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
            this.set_hover_account_flyout(*hovered, cx);
        }));

    for account in &shell.accounts {
        let key = account.key.clone();
        let click_key = key.clone();
        let user_id = account.user_id.to_string();
        let handle = crate::streamer::id(&user_id);
        let name = crate::streamer::name(
            user_id
                .trim_start_matches('@')
                .split(':')
                .next()
                .unwrap_or(user_id.as_str()),
        );
        let name = if name.trim().is_empty() {
            handle.clone()
        } else {
            name
        };
        let active = account.active || own.as_deref() == Some(user_id.as_str());
        let picture = looks::read(user_id.as_str()).picture;
        let fallback = name.clone();
        col = col.child(
            crate::menu::item_base(gpui::SharedString::from(format!("account-option-{key}")).into())
                .w_full()
                .px(px(10.0))
                .cursor_pointer()
                .text_color(rgb(theme::text()))
                .when(active, |d| d.bg(rgba(theme::bg_selected())))
                .hover(|s| crate::menu::lit(s, false))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.user_panel_open = false;
                    this.reset_account_flyout();
                    cx.notify();
                    cx.emit(crate::shell::AccountEvent::Switch(click_key.clone()));
                }))
                .child(avatar(picture, &fallback, 28.0, None))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .truncate()
                                .text_size(px(0.85 * theme::REM))
                                .child(name.clone())
                                .e2e("span", "account-name")
                                .text(name.clone()),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(px(0.78 * theme::REM))
                                .opacity(0.75)
                                .child(handle.clone())
                                .e2e("span", "account-handle")
                                .text(handle.clone()),
                        ),
                )
                .when(active, |d| {
                    d.child(crate::icons::icon_inherit("check", 14.0))
                })
                .e2e(
                    "button",
                    if active {
                        "account-option context-item active"
                    } else {
                        "account-option context-item"
                    },
                )
                .attr("id", format!("account-option-{key}"))
                .attr("title", handle.clone())
                .attr("data-key", key.clone()),
        );
    }

    // A separator, then "Add Account".
    col = col.child(
        div()
            .w_full()
            .h(px(1.0))
            .my(px(2.0))
            .bg(rgba(theme::bg_hover())),
    );
    col = col.child(
        crate::menu::item_base("account-add".into())
            .w_full()
            .px(px(10.0))
            .cursor_pointer()
            .text_color(rgb(theme::text()))
            .hover(|s| crate::menu::lit(s, false))
            .on_click(cx.listener(|this, _, _, cx| {
                this.user_panel_open = false;
                this.reset_account_flyout();
                cx.notify();
                cx.emit(crate::shell::AccountEvent::Add);
            }))
            .child(crate::icons::icon_inherit("user-plus", 16.0))
            .child(
                div()
                    .flex_1()
                    .truncate()
                    .text_size(px(0.85 * theme::REM))
                    .child(ts("Add Account"))
                    .e2e("span", "action-label")
                    .text(ts("Add Account")),
            )
            .e2e("button", "account-add context-item")
            .attr("id", "account-add")
            .attr("title", ts("Add Account")),
    );

    crate::motion::fade_in(col, "account-flyout-in")
        .e2e("div", "account-flyout")
        .attr("id", "account-flyout")
        .into_any_element()
}

impl Shell {
    /// Reads your own name, picture and status again (they were edited).
    pub fn reload_own_profile(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        let profile = session.own_profile();
        cx.spawn(async move |this, cx| {
            if let Ok(profile) = profile.await {
                this.update(cx, |this, cx| {
                    this.profile = Some(profile);
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }
}

/// What an account looks like in the account switcher: its picture and the
/// colour of its theme, remembered on this device as each account is used, so
/// the others show at once (#275).
pub mod looks {
    use std::sync::{Arc, Mutex};

    use base64::Engine as _;

    #[derive(Clone, Default)]
    pub struct Look {
        pub accent: Option<u32>,
        pub picture: Option<Arc<gpui::Image>>,
    }

    fn file(user: &str) -> std::path::PathBuf {
        let stem: String = user
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        crate::data_dir()
            .join("account-looks")
            .join(format!("{stem}.json"))
    }

    pub fn read(user: &str) -> Look {
        let Ok(text) = std::fs::read_to_string(file(user)) else {
            return Look::default();
        };
        let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else {
            return Look::default();
        };
        let picture = (|| {
            let format = gpui::ImageFormat::from_mime_type(json["mime"].as_str()?)?;
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(json["picture"].as_str()?)
                .ok()?;
            Some(Arc::new(gpui::Image::from_bytes(format, bytes)))
        })();
        Look {
            accent: json["accent"].as_u64().map(|a| a as u32),
            picture,
        }
    }

    /// Remember the signed-in account's look (written when it changes).
    pub fn remember(user: &str, accent: u32, picture: Option<&Arc<gpui::Image>>) {
        static LAST: Mutex<Option<(String, u32, usize)>> = Mutex::new(None);
        let seen = (
            user.to_owned(),
            accent,
            picture.map_or(0, |p| Arc::as_ptr(p) as usize),
        );
        let Ok(mut last) = LAST.lock() else {
            return;
        };
        if last.as_ref() == Some(&seen) {
            return;
        }
        *last = Some(seen);
        let path = file(user);
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let mut json = serde_json::json!({ "accent": accent });
        if let Some(picture) = picture {
            json["mime"] = picture.format.mime_type().into();
            json["picture"] = base64::engine::general_purpose::STANDARD
                .encode(&picture.bytes)
                .into();
        }
        let _ = std::fs::write(path, json.to_string());
    }
}
