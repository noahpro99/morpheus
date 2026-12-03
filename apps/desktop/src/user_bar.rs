//! The pill along the bottom of the rail an sidebar
//! (`crates/ui/src/components/user_bar.rs`): your avatar and name, mute,
//! deafen and the settings gear. Not ported yet: the account menu behind the
//! chip, what the buttons do (calls and settings come with their screens).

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
/// Each button's background rounding matches the profile chip so hover highlights are consistent.
const CHIP_R: f32 = theme::RADIUS_LG - (theme::BOTTOM_H - CHIP_H) / 2.0;
const GHOST_R: f32 = CHIP_R;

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
        .rounded(px(GHOST_R))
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
        .attr("radius", theme::radius_attr(GHOST_R))
}

pub fn render(shell: &Shell, cx: &mut Context<Shell>) -> impl IntoElement {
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
        .when(shell.user_panel_open, |d| d.bg(gpui::rgba(theme::bg_selected())))
        .hover(|s| s.bg(gpui::rgba(theme::bg_hover())))
        // Click on your own chip: toggle the inline profile card.
        .on_click(cx.listener(|this, _, _, cx| {
            this.toggle_user_panel(cx)
        }))
        // Right-click: account context menu.
        .on_mouse_down(
            gpui::MouseButton::Right,
            cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                cx.stop_propagation();
                this.user_panel_open = false;
                this.open_account_menu(event.position, cx)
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
        let main = div()
            .id(id)
            .size(px(32.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_l(px(GHOST_R))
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
            .on_mouse_down(
                gpui::MouseButton::Right,
                cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.open_audio_menu(speakers, false, event.position, cx)
                }),
            )
            .tip(title.to_owned())
            .e2e("button", classes)
            .attr("data-color", if active { "#ff6b6b" } else { "#8a90a2" })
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
            .rounded_r(px(GHOST_R))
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
        .pr(px(theme::inset_in(theme::BOTTOM_H, CHIP_H)))
        .child(
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .child(chip),
        )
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
    let expanded = shell.user_panel_open.then(|| render_expanded_panel(shell, cx));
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
        .children(expanded)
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
                .child(div().w(px(theme::RAIL_W)).h_full().flex_none().bg(theme::fill_rail()))
                .child(div().h_full().flex_1().bg(theme::fill_sidebar())),
        )
        .child(pill)
        .e2e("footer", "sidebar-footer user-bar")
}

fn render_expanded_panel(shell: &Shell, cx: &mut Context<Shell>) -> impl IntoElement {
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
            profile.status.clone(),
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
    let picture = shell.picture(&media, 44);
    let (display_name, display_user_id) = (
        crate::streamer::name(&display_name),
        crate::streamer::id(&user_id),
    );

    let tint = picture
        .as_ref()
        .and_then(|image| crate::media::card_color_of(image));
    let banner = div()
        .relative()
        .h(px(52.0))
        .w_full()
        .rounded_t(px(theme::BAR_R))
        .when_some(tint, |d, color| d.bg(rgb(color)))
        .when(tint.is_none(), |d| {
            d.bg(gpui::linear_gradient(
                135.0,
                gpui::linear_color_stop(rgb(theme::accent_strong()), 0.0),
                gpui::linear_color_stop(rgb(0x2d3a9e), 1.0),
            ))
        })
        .e2e("div", "user-panel-banner");

    let avatar_el = div()
        .mt(px(-22.0))
        .ml(px(14.0))
        .p(px(2.0))
        .rounded_full()
        .bg(theme::fill_card())
        .child(avatar(picture, &display_name, 44.0, None))
        .e2e("div", "user-panel-avatar");

    let has_status = status_text.as_ref().is_some_and(|st| !st.trim().is_empty());
    let status_row = if let Some(ref st) = status_text.filter(|st| !st.trim().is_empty()) {
        div()
            .flex()
            .items_center()
            .gap(px(5.0))
            .min_w_0()
            .text_size(px(0.8 * theme::REM))
            .text_color(rgb(theme::text_muted()))
            .child(icon("smile", 14.0).text_color(rgb(theme::text_muted())))
            .child(
                div()
                    .flex_1()
                    .truncate()
                    .child(st.clone())
                    .e2e("span", "user-panel-status-text")
                    .text(st.clone()),
            )
            .e2e("div", "user-panel-status")
    } else {
        div()
            .flex()
            .items_center()
            .gap(px(5.0))
            .min_w_0()
            .text_size(px(0.8 * theme::REM))
            .text_color(rgb(theme::text_muted()))
            .child(
                div()
                    .size(px(8.0))
                    .rounded_full()
                    .bg(rgb(theme::green())),
            )
            .child(
                div()
                    .flex_1()
                    .truncate()
                    .child(if !display_user_id.is_empty() {
                        display_user_id.clone()
                    } else {
                        ts("Online").to_owned()
                    })
                    .e2e("span", "user-panel-id")
                    .text(if !display_user_id.is_empty() {
                        display_user_id.clone()
                    } else {
                        ts("Online").to_owned()
                    }),
            )
            .e2e("div", "user-panel-status")
    };

    let user_info = div()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .px(px(14.0))
        .pt(px(6.0))
        .pb(px(8.0))
        .child(
            div()
                .flex()
                .items_baseline()
                .gap(px(6.0))
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(0.95 * theme::REM))
                        .text_color(rgb(theme::text()))
                        .child(display_name.clone())
                        .e2e("span", "user-panel-name")
                        .text(display_name),
                )
                .when(!display_user_id.is_empty() && has_status, |d| {
                    d.child(
                        div()
                            .truncate()
                            .text_size(px(0.75 * theme::REM))
                            .text_color(rgb(theme::text_faint()))
                            .child(display_user_id.clone()),
                    )
                }),
        )
        .child(status_row);

    let divider = div()
        .w_full()
        .h(px(1.0))
        .bg(rgba(theme::bg_hover()));

    let action_item = |id: &'static str,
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
        let icon_color = if danger || active {
            theme::danger()
        } else {
            theme::text_muted()
        };
        div()
            .id(id)
            .w_full()
            .h(px(32.0))
            .px(px(10.0))
            .rounded(px(theme::RADIUS))
            .flex()
            .items_center()
            .gap(px(10.0))
            .cursor_pointer()
            .hover(move |s| {
                if danger {
                    s.bg(rgba((theme::danger() << 8) | 0x22))
                } else {
                    s.bg(rgba(theme::bg_hover()))
                }
            })
            .on_click(on_click)
            .child(icon(glyph, 16.0).text_color(rgb(icon_color)))
            .child(
                div()
                    .flex_1()
                    .truncate()
                    .text_size(px(0.85 * theme::REM))
                    .text_color(rgb(text_color))
                    .child(label)
                    .e2e("span", "action-label")
                    .text(label),
            )
            .e2e(
                "button",
                if danger {
                    "quick-action danger"
                } else if active {
                    "quick-action active"
                } else {
                    "quick-action"
                },
            )
            .attr("title", label)
            .attr("radius", theme::radius_attr(theme::RADIUS))
    };

    let voice = shell.calls.voice;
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
    let set_status = action_item(
        "panel-set-status",
        "smile",
        ts("Set Status"),
        false,
        false,
        Box::new(cx.listener(|this, _, _, cx| {
            this.user_panel_open = false;
            this.open_room_dialog(
                crate::view_model::room_dialogs::RoomDialogKind::SetStatus,
                cx,
            );
        })),
    );
    let settings_action = action_item(
        "panel-settings",
        "settings",
        ts("Settings"),
        false,
        false,
        Box::new(cx.listener(|this, _, _, cx| {
            this.user_panel_open = false;
            this.open_settings(SettingsFocus::None, cx);
        })),
    );
    let mute_action = action_item(
        "panel-mute",
        if voice.mic_off() { "mic-off" } else { "mic" },
        if voice.mic_off() { ts("Unmute") } else { ts("Mute") },
        false,
        voice.mic_off(),
        Box::new(cx.listener(|this, _, _, cx| {
            Shell::toggle_mute(this, cx);
        })),
    );
    let deafen_action = action_item(
        "panel-deafen",
        if voice.deafened {
            "headphone-off"
        } else {
            "headphones"
        },
        if voice.deafened {
            ts("Undeafen")
        } else {
            ts("Deafen")
        },
        false,
        voice.deafened,
        Box::new(cx.listener(|this, _, _, cx| {
            Shell::toggle_deafen(this, cx);
        })),
    );
    let switch_account = action_item(
        "panel-switch-account",
        "users",
        ts("Switch Account"),
        false,
        false,
        Box::new(cx.listener(|this, event: &gpui::ClickEvent, _, cx| {
            this.user_panel_open = false;
            this.open_account_menu(event.position(), cx);
        })),
    );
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
        .gap(px(2.0))
        .p(px(6.0))
        .child(view_profile)
        .child(set_status)
        .child(settings_action)
        .child(mute_action)
        .child(deafen_action)
        .child(switch_account)
        .child(sign_out)
        .e2e("div", "user-panel-actions");

    div()
        .w_full()
        .flex()
        .flex_col()
        .border_b_1()
        .border_color(rgba(theme::bg_hover()))
        .child(banner)
        .child(avatar_el)
        .child(user_info)
        .child(divider)
        .child(actions)
        .e2e("div", "user-panel-expanded")
}

impl Shell {
    /// The footer chip's menu: your profile and its editors, the accounts on
    /// this device, sign out.
    pub fn open_account_menu(&mut self, at: gpui::Point<gpui::Pixels>, cx: &mut Context<Self>) {
        self.user_panel_open = false;
        use crate::view_model::menu::{MenuTarget, account_menu};
        let Some(own) = self.session.as_ref().and_then(|s| s.user_id()) else {
            return;
        };
        let mut items = account_menu(&own, &self.accounts);
        // Each account on its picture and the colour of its theme.
        let mut pictures = std::collections::HashMap::new();
        for item in items.iter_mut().flat_map(|i| i.children.iter_mut()) {
            let Some(crate::view_model::menu::MenuAction::SwitchAccount(key)) = &item.action else {
                continue;
            };
            let Some(account) = self.accounts.iter().find(|a| &a.key == key) else {
                continue;
            };
            let look = looks::read(account.user_id.as_str());
            if let Some(accent) = look.accent {
                item.fill = Some(accent);
            }
            if let Some(picture) = look.picture {
                pictures.insert(key.clone(), picture);
            }
        }
        let mut menu = crate::menu::OpenMenu::new(at, items, false, MenuTarget::Other);
        menu.account_pictures = pictures;
        self.open_menu(menu, cx);
    }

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
        let stem: String = user.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
        crate::data_dir().join("account-looks").join(format!("{stem}.json"))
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
            let bytes = base64::engine::general_purpose::STANDARD.decode(json["picture"].as_str()?).ok()?;
            Some(Arc::new(gpui::Image::from_bytes(format, bytes)))
        })();
        Look { accent: json["accent"].as_u64().map(|a| a as u32), picture }
    }

    /// Remember the signed-in account's look (written when it changes).
    pub fn remember(user: &str, accent: u32, picture: Option<&Arc<gpui::Image>>) {
        static LAST: Mutex<Option<(String, u32, usize)>> = Mutex::new(None);
        let seen = (user.to_owned(), accent, picture.map_or(0, |p| Arc::as_ptr(p) as usize));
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
            json["picture"] = base64::engine::general_purpose::STANDARD.encode(&picture.bytes).into();
        }
        let _ = std::fs::write(path, json.to_string());
    }
}
