//! Settings > Voice > Input Mode (#804): voice activity or push to talk, and
//! how long the microphone stays open after the talk key is let go. The key
//! itself is bound outside the app or by the platform's global shortcut.

use crate::view_model::{
    i18n::{t, tf, ts},
    ptt::{InputMode, MAX_RELEASE_DELAY_MS, PttPrefs, read_prefs, write_prefs},
};
use gpui::{AnyElement, Context, MouseButton, div, prelude::*, px, rgb};

use super::{SettingsView, section_classed_with_tip, toggle_row};
use crate::{e2e::E2eExt as _, theme};

/// What one press of the delay's buttons changes it by.
const STEP_MS: u64 = 50;

impl SettingsView {
    pub(super) fn input_mode_section(&self, cx: &mut Context<Self>) -> AnyElement {
        let prefs = read_prefs(&self.data_dir);
        let on = prefs.mode == InputMode::PushToTalk;
        let mut rows = vec![toggle_row(self, cx,
            "ptt-mode",
            "ptt-mode-switch",
            "Push to talk",
            "",
            on,
            {
                let prefs = prefs.clone();
                cx.listener(move |this, _, _, cx| {
                    this.save_ptt(
                        PttPrefs {
                            mode: if on {
                                InputMode::VoiceActivity
                            } else {
                                InputMode::PushToTalk
                            },
                            ..prefs.clone()
                        },
                        cx,
                    )
                })
            },
        )];
        if on {
            rows.push(self.delay_row(&prefs, cx));
            rows.push(self.shortcut_help(cx));
        }
        section_classed_with_tip(
            "Input Mode",
            "input-mode",
            Some(
                "With push to talk your microphone is silent unless the talk key is held. Mute and deafen still win.",
            ),
            rows,
            self.hl("input-mode"),
            "voice-input-mode",
        )
        .into_any_element()
    }

    fn delay_row(&self, prefs: &PttPrefs, cx: &mut Context<Self>) -> AnyElement {
        let step = |id: &'static str, glyph: &'static str, up: bool, cx: &mut Context<Self>| {
            let prefs = prefs.clone();
            div()
                .id(id)
                .flex_none()
                .size(px(26.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(theme::RADIUS_SM))
                .bg(theme::fill_input())
                .cursor_pointer()
                .child(glyph)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, _, cx| {
                    let delay = if up {
                        (prefs.release_delay_ms + STEP_MS).min(MAX_RELEASE_DELAY_MS)
                    } else {
                        prefs.release_delay_ms.saturating_sub(STEP_MS)
                    };
                    this.save_ptt(
                        PttPrefs {
                            release_delay_ms: delay,
                            ..prefs.clone()
                        },
                        cx,
                    )
                }))
                .e2e("button", id)
        };
        let less = step("ptt-delay-less", "\u{2212}", false, cx);
        let more = step("ptt-delay-more", "+", true, cx);
        div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .py(px(6.0))
            .child(div().flex_1().child(ts("Release delay")))
            .child(less)
            .child(
                div()
                    .min_w(px(60.0))
                    .text_color(rgb(theme::text_muted()))
                    .flex()
                    .justify_center()
                    .child(format!("{} ms", prefs.release_delay_ms))
                    .e2e("span", "ptt-delay-value")
                    .text(format!("{} ms", prefs.release_delay_ms)),
            )
            .child(more)
            .e2e("div", "ptt-delay")
            .into_any_element()
    }

    fn save_ptt(&mut self, prefs: PttPrefs, cx: &mut Context<Self>) {
        if let Err(err) = write_prefs(&self.data_dir, &prefs) {
            eprintln!("morpheus-desktop: saving the push to talk setting: {err}");
        }
        cx.emit(super::PttChanged);
        cx.notify();
    }
}

impl SettingsView {
    /// How to bind the talk key: Hyprland (and any compositor without a
    /// binding dialog) needs a line in the compositor's config, shown with a
    /// copy button and whether a press has reached the app yet.
    fn shortcut_help(&self, cx: &mut Context<Self>) -> AnyElement {
        use crate::global_shortcut::{Portal, portal, press_seen};
        use crate::view_model::ptt::{hyprland_snippet, is_hyprland};
        let portal_ok = portal() == Portal::Registered;
        let mut column = div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .py(px(6.0))
            .child(div().child(ts("Shortcut")))
            .child(
                div()
                    .text_color(rgb(theme::text_muted()))
                    .child(if portal_ok {
                        ts("Your desktop delivers the shortcut: bind it where it asks, or in its keyboard settings.")
                    } else {
                        ts("Bind a key in your system or compositor to run \"morpheus ptt press\" when pressed and \"morpheus ptt release\" when let go.")
                    }),
            );
        if is_hyprland(std::env::var("HYPRLAND_INSTANCE_SIGNATURE").ok().as_deref()) {
            let snippet = hyprland_snippet(portal_ok, "mouse:276", &std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "morpheus-desktop".into()));
            let copy = snippet.clone();
            column = column
                .child(
                    div()
                        .text_color(rgb(theme::text_muted()))
                        .child(ts("Hyprland: add this to hyprland.conf (use any key in place of mouse:276).")),
                )
                .child(
                    div()
                        .p(px(8.0))
                        .rounded(px(theme::RADIUS_SM))
                        .bg(theme::fill_input())
                        .font_family("monospace")
                        .child(snippet.trim_end().to_owned())
                        .e2e("pre", "ptt-hyprland-snippet")
                        .text(snippet.trim_end().to_owned()),
                )
                .child(
                    div()
                        .id("ptt-copy-snippet")
                        .flex_none()
                        .px(px(14.0))
                        .py(px(7.0))
                        .rounded(px(theme::RADIUS_SM))
                        .cursor_pointer()
                        .bg(rgb(theme::accent_solid()))
                        .text_color(rgb(theme::on(theme::accent_solid())))
                        .child(ts("Copy"))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(copy.clone()));
                        }))
                        .e2e("button", "ptt-copy-snippet"),
                );
        }
        if cfg!(target_os = "linux") {
            let (kind, text) = match portal() {
                Portal::Unknown => ("starting", t("Shortcut portal: connecting\u{2026}")),
                Portal::Registered => (
                    "registered",
                    tf(
                        "Shortcut portal: registered as %{app}:push-to-talk",
                        &[("app", crate::view_model::ptt::PORTAL_APP_ID)],
                    ),
                ),
                Portal::Failed(why) => (
                    "failed",
                    tf("Shortcut portal not available: %{reason}", &[("reason", &why)]),
                ),
            };
            column = column.child(
                div()
                    .text_color(rgb(theme::text_muted()))
                    .child(text.clone())
                    .e2e("div", "ptt-portal-status")
                    .attr("data-status", kind)
                    .text(text),
            );
        }
        column
            .child(
                div()
                    .text_color(rgb(theme::text_muted()))
                    .child(if press_seen() {
                        ts("The shortcut works: a press reached Morpheus.")
                    } else {
                        ts("Press your shortcut to check that it reaches Morpheus.")
                    })
                    .e2e("div", "ptt-shortcut-status")
                    .attr("data-seen", press_seen().to_string()),
            )
            .e2e("div", "ptt-shortcut")
            .into_any_element()
    }
}
