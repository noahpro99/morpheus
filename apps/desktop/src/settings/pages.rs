//! The settings pages that are not about keys: Notifications, Appearance,
//! Voice & Video, Startup and Help & Feedback, and what the search does
//! (`crates/ui/src/components/settings.rs`). What they offer and say is in
//! `view_model::settings`; this draws it and runs the calls.

use crate::view_model::i18n::{t, ts};
use std::time::Duration;

use gpui::{
    AnyElement, ClickEvent, Context, ElementId, FontWeight, IntoElement, MouseButton, SharedString,
    Window, canvas, div, prelude::*, px, rgb, rgba,
};
use morpheus_core::NotifyMode;

use super::{
    Kind, SettingsView, ThemeChosen, button, muted, note, section, section_classed_with_tip,
    section_with_tip, toggle_row, toggle_row_ext, toggle_row_with_tip,
};
use crate::crop_view::{cropped_png, picked_from};
use crate::{
    e2e::E2eExt as _,
    icons::icon,
    theme,
    tooltip::TipExt as _,
    view_model::settings::{
        self as vm, Autostart, DESKTOP_NOTIFICATION_NOTE, NOTIFY_DEFAULT_CHOICES,
        NotificationContent, ROOM_DEFAULTS_BLURB, SettingEntry, Theme,
    },
};

/// How long a setting opened by the search flashes.
const HIGHLIGHT: Duration = Duration::from_millis(2500);

/// A radio button or checkbox with its words: `.notify-choice`, with an optional info tooltip.
#[allow(clippy::too_many_arguments)]
pub(crate) fn choice_with_tip(
    id: String,
    group: &str,
    value: &str,
    label: &str,
    checked: bool,
    checkbox: bool,
    disabled: bool,
    tip: Option<&str>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let label = t(label);
    let label = label.as_str();
    let ring = rgb(if checked {
        theme::accent()
    } else {
        theme::text_muted()
    });
    let mark = div()
        .size(px(18.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .border_2()
        .border_color(ring)
        .map(|d| {
            if checkbox {
                d.rounded(px(3.0))
            } else {
                d.rounded_full()
            }
        })
        .when(checked, |d| {
            d.child(
                div()
                    .size(px(8.0))
                    .map(|d| {
                        if checkbox {
                            d.rounded(px(3.0))
                        } else {
                            d.rounded_full()
                        }
                    })
                    .bg(rgb(theme::accent())),
            )
        })
        .e2e("input", "")
        .attr("type", if checkbox { "checkbox" } else { "radio" })
        .attr("name", group)
        .attr("value", value);
    let mark = if checked {
        mark.attr("checked", "true")
    } else {
        mark
    };
    let mark = if disabled {
        mark.attr("disabled", "true")
    } else {
        mark
    };
    let mut label_row = div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .child(div().child(label.to_owned()).e2e("span", "").text(label));
    if let Some(tip_text) = tip {
        let text = t(tip_text);
        label_row = label_row.child(
            div()
                .id(ElementId::from(SharedString::from(format!("{id}-tip"))))
                .flex()
                .items_center()
                .cursor_default()
                .on_click(|_, _, cx| cx.stop_propagation())
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    icon("info", 14.0)
                        .text_color(rgb(theme::text_muted())),
                )
                .tip(text.clone())
                .e2e("span", "info-icon")
                .attr("title", text),
        );
    }
    div()
        .id(ElementId::from(SharedString::from(id)))
        .flex()
        .items_center()
        .gap(px(8.0))
        .when(disabled, |d| d.opacity(0.4))
        .when(!disabled, |d| d.cursor_pointer().on_click(on_click))
        .child(mark)
        .child(label_row)
        .e2e("label", "notify-choice")
        .into_any_element()
}

pub(crate) fn choice(
    id: String,
    group: &str,
    value: &str,
    label: &str,
    checked: bool,
    checkbox: bool,
    disabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    choice_with_tip(
        id, group, value, label, checked, checkbox, disabled, None, on_click,
    )
}

/// A group of choices under a legend (`fieldset.notify-default`).
fn group(
    legend: &str,
    kind: &str,
    anchor: Option<&'static str>,
    highlighted: bool,
    children: Vec<AnyElement>,
) -> AnyElement {
    let legend = t(legend);
    let legend = legend.as_str();
    let el = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x(px(16.0))
        .gap_y(px(6.0))
        .mt(px(12.0))
        .mb(px(4.0))
        .child(
            div()
                .w_full()
                .font_weight(FontWeight::SEMIBOLD)
                .child(legend.to_owned())
                .e2e("legend", "")
                .text(legend),
        )
        .children(children)
        .when(highlighted, |d| d.bg(gpui::rgba(theme::accent_tint())))
        .e2e(
            "fieldset",
            match (anchor.is_some(), highlighted) {
                (true, true) => "notify-default notification-content setting-highlight",
                (true, false) => "notify-default notification-content",
                _ => "notify-default",
            },
        );
    let el = if kind.is_empty() {
        el
    } else {
        el.attr("data-kind", kind)
    };
    match anchor {
        Some(anchor) => el.attr("data-setting", anchor).into_any_element(),
        None => el.into_any_element(),
    }
}

impl SettingsView {
    /// Whether `anchor` is the setting the search just opened.
    pub(super) fn hl(&self, anchor: &str) -> bool {
        self.highlight == Some(anchor)
    }

    /// How many settings the search finds now.
    pub(super) fn result_count(&self, cx: &gpui::App) -> usize {
        crate::view_model::settings::find_settings(&self.search.read(cx).value(), true).len()
    }

    /// Opens the result at `cursor` (clamped to the list), as Enter does (#830).
    pub(super) fn open_result(&mut self, cursor: usize, cx: &mut Context<Self>) {
        let query = self.search.read(cx).value().to_owned();
        let results = crate::view_model::settings::find_settings(&query, true);
        if let Some(entry) = results
            .get(cursor.min(results.len().saturating_sub(1)))
            .copied()
        {
            self.show_setting(entry, cx);
        }
    }

    /// Shows one page.
    pub(crate) fn show_page(
        &mut self,
        page: crate::view_model::settings::SettingsPage,
        cx: &mut Context<Self>,
    ) {
        if page != crate::view_model::settings::SettingsPage::VoiceVideo {
            self.stop_video(cx);
        }
        self.page = page;
        cx.notify();
    }

    /// Flashes the setting `anchor` for a moment.
    pub(crate) fn flash(&mut self, anchor: &'static str, cx: &mut Context<Self>) {
        self.highlight = Some(anchor);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(HIGHLIGHT).await;
            this.update(cx, |this, cx| {
                if this.highlight == Some(anchor) {
                    this.highlight = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Opens a page on the setting a search found, flashing it a moment.
    pub(crate) fn show_setting(&mut self, entry: &'static SettingEntry, cx: &mut Context<Self>) {
        if entry.page != crate::view_model::settings::SettingsPage::VoiceVideo {
            self.stop_video(cx);
        }
        self.page = entry.page;
        self.highlight = Some(entry.anchor);
        // Its section is scrolled to on the next frame, once its page has
        // been laid out (#800).
        self.scroll_to_highlight = true;
        self.scroll_attempts = 0;
        self.result_cursor = 0;
        self.search.update(cx, |input, cx| input.set_value("", cx));
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(HIGHLIGHT).await;
            this.update(cx, |this, cx| {
                if this.highlight == Some(entry.anchor) {
                    this.highlight = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// The server's defaults for direct messages and group rooms.
    pub(super) fn load_notify_defaults(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        for (slot, dm) in [(0usize, true), (1, false)] {
            let reading = session.default_notify_mode(dm);
            cx.spawn(async move |this, cx| {
                if let Ok(mode) = reading.await {
                    this.update(cx, |this, cx| {
                        this.notify_defaults[slot] = Some(mode);
                        cx.notify();
                    })
                    .ok();
                }
            })
            .detach();
        }
    }

    fn set_notify_default(&mut self, slot: usize, mode: NotifyMode, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        self.notify_defaults[slot] = Some(mode);
        self.notify_notes[slot] = None;
        let saving = session.set_default_notify_mode(slot == 0, mode);
        cx.spawn(async move |this, cx| {
            let result = saving.await;
            this.update(cx, |this, cx| {
                this.notify_notes[slot] = Some(match result {
                    Ok(()) => Ok(ts("Saved")),
                    Err(err) => Err(err.to_string()),
                });
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn notify_default(&self, slot: usize, cx: &mut Context<Self>) -> AnyElement {
        let (kind, title) = vm::notify_default_kind(slot == 0);
        let mut children: Vec<AnyElement> = NOTIFY_DEFAULT_CHOICES
            .iter()
            .map(|(mode, value, label)| {
                let mode = *mode;
                choice(
                    format!("notify-{kind}-{value}"),
                    &format!("notify-{kind}"),
                    value,
                    label,
                    self.notify_defaults[slot] == Some(mode),
                    false,
                    false,
                    cx.listener(move |this, _, _, cx| this.set_notify_default(slot, mode, cx)),
                )
            })
            .collect();
        match &self.notify_notes[slot] {
            Some(Ok(text)) => children.push(
                div()
                    .text_color(rgb(theme::ok()))
                    .child(*text)
                    .e2e("span", "ok")
                    .text(*text)
                    .into_any_element(),
            ),
            Some(Err(text)) => children.push(
                div()
                    .text_color(rgb(theme::danger()))
                    .child(text.clone())
                    .e2e("span", "error")
                    .text(text.clone())
                    .into_any_element(),
            ),
            None => {}
        }
        group(title, kind, None, false, children)
    }

    pub(super) fn notifications_page(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let defaults = section_with_tip(
            "Default for rooms",
            "room-defaults",
            Some(ROOM_DEFAULTS_BLURB),
            vec![
                self.notify_default(0, cx),
                self.notify_default(1, cx),
            ],
            self.hl("room-defaults"),
        );
        vec![defaults.into_any_element(), self.notifications_device_section(cx)]
    }

    /// Notifications' "This device" section: this computer's notifications, sounds and what they show.
    /// Shared with the first-run setup's Notifications step (#934).
    pub(super) fn notifications_device_section(&self, cx: &mut Context<Self>) -> AnyElement {
        let on_here = self.on_here;
        let sounds_here = self.sounds_here;
        let mut device = vec![
            toggle_row_with_tip(self, cx,
                "device-notifications",
                "device-notifications-switch",
                ts("Notifications on this device"),
                "",
                Some(DESKTOP_NOTIFICATION_NOTE),
                on_here,
                cx.listener(move |this, _, _, cx| {
                    let want = !this.on_here;
                    match vm::set_notifications_enabled(&this.data_dir, want) {
                        Ok(()) => this.on_here = want,
                        Err(err) => {
                            eprintln!("morpheus-desktop: saving the notification setting: {err}")
                        }
                    }
                    cx.notify();
                }),
            ),
            toggle_row_with_tip(self, cx,
                "message-sounds",
                "message-sounds-switch",
                ts("Message sounds"),
                "",
                Some("Play an audible notification chime when new messages arrive."),
                sounds_here,
                cx.listener(move |this, _, _, cx| {
                    let want = !this.sounds_here;
                    match vm::set_message_sounds_enabled(&this.data_dir, want) {
                        Ok(()) => this.sounds_here = want,
                        Err(err) => {
                            eprintln!("morpheus-desktop: saving the message sound setting: {err}")
                        }
                    }
                    cx.notify();
                }),
            ),
        ];
        let shows = NotificationContent::ALL
            .into_iter()
            .map(|content| {
                choice(
                    format!("content-{}", content.key()),
                    "notification-content",
                    content.key(),
                    &t(content.label()),
                    self.content == content,
                    false,
                    false,
                    cx.listener(move |this, _, _, cx| {
                        match vm::set_notification_content(&this.data_dir, content) {
                            Ok(()) => this.content = content,
                            Err(err) => {
                                eprintln!("morpheus-desktop: saving what notifications show: {err}")
                            }
                        }
                        cx.notify();
                    }),
                )
            })
            .collect();
        device.push(group(
            "What notifications show",
            "",
            Some("notification-content"),
            self.hl("notification-content"),
            shows,
        ));
        section_with_tip(
            "This device",
            "device-notifications",
            Some("Configure desktop notifications and sound alerts on this computer."),
            device,
            self.hl("device-notifications") || self.hl("notification-content"),
        )
        .into_any_element()
    }

    /// Appearance's theme row: the built-in themes, the newest custom colour, then Custom with its
    /// picker popover. Shared with the first-run setup's Theme step (#934).
    pub(super) fn theme_section(&self, cx: &mut Context<Self>) -> AnyElement {
        use crate::view_model::{
            theme_history::Look,
            theme_row::{ThemeRowKind, theme_row},
        };
        // One row (#490), no scrolling: the built-in themes, the newest custom colour, then
        // Custom (its panel has the picker and the whole history).
        let items = theme_row(
            Look {
                theme: self.theme,
                colour: self.custom,
            },
            &self.history,
            false,
            false,
        );
        let options = items
            .into_iter()
            .filter_map(|item| match item.kind {
                ThemeRowKind::Builtin => Some(self.theme_tile(item.theme, item.selected, cx)),
                ThemeRowKind::Recent => item
                    .colour
                    .map(|colour| self.recent_tile(item.theme, colour, item.selected, cx)),
                ThemeRowKind::Custom => Some(self.custom_tile(cx)),
                ThemeRowKind::MaterialYou => None,
            })
            .collect::<Vec<_>>();
        let row = div()
            .id("theme-options")
            .flex()
            .flex_row()
            .gap(px(12.0))
            .children(options)
            .e2e("div", "theme-options");
        // The colour menu hangs under the row (absolute, so it takes no room in the page).
        let row = div()
            .relative()
            .child(row)
            .children(self.custom_popover(cx).map(|popover| {
                div()
                    .absolute()
                    .top(gpui::relative(1.0))
                    .left(px(0.0))
                    .child(popover)
            }));
        section_with_tip(
            "Theme",
            "theme",
            Some("Choose a color scheme or customize accent colors and backgrounds."),
            vec![row.into_any_element()],
            self.hl("theme"),
        )
        .into_any_element()
    }

    pub(super) fn appearance_page(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.theme_section(cx);
        let vim_on = crate::vim::enabled();
        let vim = toggle_row_with_tip(self, cx,
            "vim-mode",
            "vim-mode-switch",
            ts("Vim mode"),
            "",
            Some("Modal editing as in vim. The message box starts in insert mode; Esc goes to normal mode, Enter sends from there."),
            vim_on,
            cx.listener(|this, _, _, cx| {
                crate::vim::set(&this.data_dir, !crate::vim::enabled());
                cx.emit(super::StreamerChanged);
                cx.notify();
            }),
        );
        let spell_on = crate::spell::enabled();
        let spell = toggle_row_with_tip(self, cx,
            "spell-check",
            "spell-check-switch",
            ts("Spell check"),
            "",
            Some("Underlines misspelled words in the message box in red; right-click one for corrections, to add it to your dictionary or to ignore it. Checked locally, nothing sent."),
            spell_on,
            cx.listener(|this, _, _, cx| {
                crate::spell::set_enabled(&this.data_dir, !crate::spell::enabled());
                cx.notify();
            }),
        );
        let keyboard = section_with_tip(
            "Keyboard",
            "keyboard",
            Some("Text input and editing preferences for writing messages."),
            vec![vim, spell],
            self.hl("keyboard"),
        );
        let previews_now = crate::link_previews::settings();
        let previews = toggle_row_with_tip(self, cx,
            "link-previews",
            "link-previews-switch",
            ts("Link previews"),
            "",
            Some("A card under a message with a link: the site, title, description and picture. They come through your homeserver, so this device never contacts the site."),
            previews_now.enabled,
            cx.listener(|_, _, _, cx| {
                crate::link_previews::set_enabled(!crate::link_previews::settings().enabled);
                cx.notify();
            }),
        );
        let previews_encrypted = toggle_row_with_tip(self, cx,
            "link-previews-encrypted",
            "link-previews-encrypted-switch",
            ts("Also in encrypted rooms"),
            "",
            Some("In encrypted rooms the homeserver would learn the link, which end-to-end encryption otherwise keeps from it, so previews stay off there unless you turn this on."),
            previews_now.in_encrypted,
            cx.listener(|_, _, _, cx| {
                crate::link_previews::set_in_encrypted(
                    !crate::link_previews::settings().in_encrypted,
                );
                cx.notify();
            }),
        );
        let previews_section = section_with_tip(
            ts("Link previews"),
            "link-previews-section",
            Some("Rich link preview cards showing title, description, and thumbnail for URLs."),
            vec![previews, previews_encrypted],
            self.hl("link-previews-section"),
        );
        let sections = vec![
            theme,
            self.glass_section(cx).into_any_element(),
            self.zoom_section(cx).into_any_element(),
            self.clock_section(cx).into_any_element(),
            self.bubbles_section(cx).into_any_element(),
            self.language_section(cx).into_any_element(),
            self.share_section(cx).into_any_element(),
            keyboard.into_any_element(),
            previews_section.into_any_element(),
        ];
        sections
    }

    pub(super) fn overlay_section(&self, cx: &mut Context<Self>) -> AnyElement {
        let on = self.overlay_settings.enabled;
        let row = toggle_row_with_tip(self, cx,
            "voice-overlay",
            "voice-overlay-switch",
            ts("Voice Overlay"),
            ts("Show a floating overlay window during active calls."),
            None,
            on,
            cx.listener(move |this, _, _, cx| this.set_overlay_enabled(!on, cx)),
        );
        section_classed_with_tip(
            "Voice Overlay",
            "voice-overlay",
            Some("Display an always-on-top overlay window of participants and speakers while in calls."),
            vec![row],
            self.hl("voice-overlay"),
            "voice-overlay-section",
        )
        .into_any_element()
    }

    pub(crate) fn set_overlay_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.overlay_settings.enabled = enabled;
        let dir = self.session.as_ref().map(|s| &s.dir).unwrap_or(&self.data_dir);
        if let Err(err) = morpheus_view_model::settings::save_overlay_settings(dir, self.overlay_settings) {
            eprintln!("morpheus-desktop: saving overlay settings: {err}");
        }
        if let Some(session) = &self.session {
            if session.dir != self.data_dir {
                let _ = morpheus_view_model::settings::save_overlay_settings(&self.data_dir, self.overlay_settings);
            }
        }
        let in_call = cx
            .try_global::<crate::MainRoot>()
            .and_then(|root| {
                let r = root.0.read(cx);
                if let crate::Screen::Rooms(shell) = &r.screen {
                    Some(shell.read(cx).calls.state.is_some())
                } else {
                    None
                }
            })
            .unwrap_or(false);
        // After this update: opening the window lays out the overlay, which
        // reads the shell (see `Shell::sync_overlay`, #752).
        cx.defer(move |cx| crate::overlay::sync_overlay(cx, in_call, enabled));
        cx.notify();
    }

    pub(super) fn voice_page(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        use crate::view_model::menu::DeviceKind;
        let mut children: Vec<AnyElement> = Vec::new();
        match &self.voice {
            None => children.push(muted("Looking for devices…", "muted").into_any_element()),
            Some(found) if found.microphones.is_empty() && found.speakers.is_empty() => {
                children.push(muted(vm::VOICE_NO_DEVICES, "muted").into_any_element())
            }
            Some(found) => {
                children.push(self.device_picker(
                    DeviceKind::Microphone,
                    "microphone",
                    "mic",
                    ts("Microphone"),
                    Some("Choose the microphone used for voice and video calls."),
                    &found.microphones,
                    self.voice_prefs.microphone.as_deref(),
                    cx,
                ));
                children.push(self.volume_slider(
                    ts("Input Volume"),
                    "input-volume",
                    self.voice_prefs.input_volume,
                    true,
                    cx,
                ));
                children.push(self.device_picker(
                    DeviceKind::Speaker,
                    "speaker",
                    "volume-2",
                    ts("Speaker"),
                    Some("Choose the speaker or headphones used for call audio."),
                    &found.speakers,
                    self.voice_prefs.speaker.as_deref(),
                    cx,
                ));
                children.push(self.volume_slider(
                    ts("Output Volume"),
                    "output-volume",
                    self.voice_prefs.output_volume,
                    false,
                    cx,
                ));
                if !found.cameras.is_empty() {
                    children.push(self.device_picker(
                        DeviceKind::Camera,
                        "camera",
                        "video",
                        ts("Camera"),
                        Some("Choose the camera used for video calls."),
                        &found.cameras,
                        self.voice_prefs.camera.as_deref(),
                        cx,
                    ));
                }
            }
        }
        let mut noise = crate::noise::controls(
            cx,
            |_: &mut Self, mode, cx| cx.emit(super::NoiseChosen(mode)),
            |_: &mut Self, on, cx| cx.emit(super::MicTest(on)),
        );
        noise.push(crate::noise_model::picker(cx, |_: &mut Self, model, cx| {
            cx.emit(super::NoiseModelChosen(model))
        }));
        noise.extend(crate::noise::sensitivity(self, cx));
        noise.extend(crate::noise::advanced(
            self,
            cx,
            self.noise_advanced,
            |this: &mut Self, cx| {
                this.noise_advanced = !this.noise_advanced;
                cx.notify();
            },
        ));
        let input_mode = self.input_mode_section(cx);
        let video = self.video_section(cx);
        let graphics = self.graphics_section(cx);
        let screen_share = self.screen_share_section(cx);
        let overlay = self.overlay_section(cx);
        vec![
            section_classed_with_tip(
                "Devices",
                "audio-devices",
                Some("Used for calls on this device; a call going now switches over."),
                children,
                self.hl("audio-devices"),
                "voice-devices",
            )
            .into_any_element(),
            input_mode,
            section_classed_with_tip(
                "Noise suppression",
                "noise-suppression",
                Some("Filter out background noise, keyboard clicks, and echo from your microphone during calls."),
                noise,
                self.hl("noise-suppression"),
                "voice-noise",
            )
            .into_any_element(),
            video,
            graphics,
            screen_share,
            overlay,
        ]
    }

    /// One device list: the current choice, and the others below it when
    /// opened. Drawn by the app rather than the system.
    #[allow(clippy::too_many_arguments)]
    fn device_picker(
        &self,
        kind: crate::view_model::menu::DeviceKind,
        name: &'static str,
        glyph: &'static str,
        label: &'static str,
        tip: Option<&'static str>,
        devices: &[(String, String)],
        current: Option<&str>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let rows = crate::view_model::calls::device_rows(
            devices,
            current.filter(|id| devices.iter().any(|(d, _)| d == id)),
        );
        let shown = rows
            .iter()
            .find(|row| row.checked)
            .map_or_else(|| t("System default"), |row| row.name.clone());
        let open = self.picker_open == Some(name);
        let current_id = current.unwrap_or_default().to_owned();
        let head = div()
            .id(SharedString::from(format!("device-current-{name}")))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .px(px(12.0))
            .py(px(8.0))
            .rounded(px(theme::RADIUS_SM))
            .bg(theme::fill_input())
            .cursor_pointer()
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _, _, cx| {
                this.picker_open = if this.picker_open == Some(name) {
                    None
                } else {
                    Some(name)
                };
                cx.notify();
            }))
            .child(div().child(shown.clone()).e2e("span", "").text(shown))
            .child(icon("chevron-down", 16.0).text_color(rgb(theme::text_muted())))
            .e2e(
                "button",
                if open {
                    "device-current open"
                } else {
                    "device-current"
                },
            )
            .attr("data-id", current_id);
        let mut label_row = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .text_color(rgb(theme::text_muted()))
            .child(icon(glyph, 16.0))
            .child(div().child(label).e2e("span", "device-label").text(label));
        if let Some(tip_text) = tip {
            let text = t(tip_text);
            label_row = label_row.child(
                div()
                    .id(ElementId::from(SharedString::from(format!("tip-device-{name}"))))
                    .flex()
                    .items_center()
                    .cursor_default()
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        icon("info", 14.0)
                            .text_color(rgb(theme::text_muted())),
                    )
                    .tip(text.clone())
                    .e2e("span", "info-icon")
                    .attr("title", text),
            );
        }
        let mut choice = div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(label_row)
            .child(head);
        if open {
            let options = rows.iter().map(|row| {
                let id = row.id.clone();
                let selected = row.checked;
                div()
                    .id(SharedString::from(format!(
                        "device-option-{name}-{}",
                        row.id.clone().unwrap_or_default()
                    )))
                    .px(px(12.0))
                    .py(px(8.0))
                    .rounded(px(theme::RADIUS_SM))
                    .cursor_pointer()
                    .text_color(rgb(theme::text()))
                    .when(selected, |d| d.bg(rgba(theme::bg_selected())))
                    .hover(|s| s.bg(rgba(theme::bg_hover())))
                    .child(row.name.clone())
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.pick_voice(kind, id.clone(), cx)),
                    )
                    .e2e(
                        "button",
                        if selected {
                            "device-option selected"
                        } else {
                            "device-option"
                        },
                    )
                    .attr("data-id", row.id.clone().unwrap_or_default())
                    .attr("data-color", "#e6e8ee")
                    .text(row.name.clone())
            });
            choice = choice.child(
                crate::motion::rise_in(
                div()
                    .flex()
                    .flex_col()
                    .p(px(4.0))
                    .rounded(px(theme::RADIUS_SM))
                    .bg(theme::fill_elevated())
                    .children(options),
                    SharedString::from(format!("device-options-in-{name}")),
                )
                    .e2e("div", "device-options")
                    .attr("role", "listbox")
                    .attr("data-bg", "#222736"),
            );
        }
        choice
            .e2e("div", "device-choice")
            .attr("data-kind", name)
            .into_any_element()
    }

    /// An input or output volume slider in Settings.
    fn volume_slider(
        &self,
        label: &'static str,
        class: &'static str,
        volume: f32,
        is_input: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        use std::rc::Rc;
        let max = morpheus_call::MAX_VOLUME;
        let percent = (volume * 100.0).round() as u32;
        let bar: Rc<std::cell::Cell<gpui::Bounds<gpui::Pixels>>> = Rc::default();
        let set_at = {
            let bar = bar.clone();
            move |x: gpui::Pixels| -> Option<f32> {
                let bounds = bar.get();
                let width = f32::from(bounds.size.width);
                (width > 0.0)
                    .then(|| (f32::from(x - bounds.origin.x) / width).clamp(0.0, 1.0) * max)
            }
        };
        let (down_set, move_set) = (set_at.clone(), set_at);

        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .w_full()
            .mt(px(2.0))
            .mb(px(8.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(px(0.85 * theme::REM))
                    .text_color(rgb(theme::text_muted()))
                    .child(label)
                    .child(
                        div()
                            .text_color(rgb(theme::text_faint()))
                            .child(format!("{percent}%"))
                            .e2e("span", "volume-percent"),
                    ),
            )
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(20.0))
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
                                if is_input {
                                    this.voice_prefs.input_volume = vol;
                                    cx.emit(super::InputVolumeChanged(vol));
                                } else {
                                    this.voice_prefs.output_volume = vol;
                                    cx.emit(super::OutputVolumeChanged(vol));
                                }
                                cx.notify();
                            }
                        }),
                    )
                    .on_mouse_move(
                        cx.listener(move |this, event: &gpui::MouseMoveEvent, _, cx| {
                            if event.pressed_button == Some(MouseButton::Left)
                                && let Some(vol) = move_set(event.position.x)
                            {
                                if is_input {
                                    this.voice_prefs.input_volume = vol;
                                    cx.emit(super::InputVolumeChanged(vol));
                                } else {
                                    this.voice_prefs.output_volume = vol;
                                    cx.emit(super::OutputVolumeChanged(vol));
                                }
                                cx.notify();
                            }
                        }),
                    )
                    .child(
                        canvas(move |bounds, _, _| bar.set(bounds), |_, _, _, _| {})
                            .absolute()
                            .inset_0(),
                    )
                    .child(
                        crate::menu::slider_track(
                            6.0,
                            div()
                                .bg(rgba(theme::bg_selected()))
                                .child(
                                    div()
                                        .h_full()
                                        .w(gpui::relative((volume / max).clamp(0.0, 1.0)))
                                        .bg(rgb(theme::accent())),
                                ),
                        )
                        .child(crate::menu::slider_handle(volume / max, 3.0))
                        .e2e("div", "slider-track"),
                    )
                    .e2e("div", &format!("volume-slider {class}"))
                    .attr("data-value", percent.to_string()),
            )
            .into_any_element()
    }

    /// A device picked in Settings: kept, used by the next call (a call
    /// going now switches too, as the shell hears).
    fn pick_voice(
        &mut self,
        kind: crate::view_model::menu::DeviceKind,
        id: Option<String>,
        cx: &mut Context<Self>,
    ) {
        use crate::view_model::menu::DeviceKind;
        self.picker_open = None;
        match kind {
            DeviceKind::Microphone => self.voice_prefs.microphone = id.clone(),
            DeviceKind::Speaker => self.voice_prefs.speaker = id.clone(),
            DeviceKind::Camera => {
                self.voice_prefs.camera = id.clone();
                morpheus_call::choose_camera(id);
            }
        }
        if let Err(err) =
            crate::view_model::calls::write_device_prefs(&self.data_dir, &self.voice_prefs)
        {
            eprintln!("morpheus-desktop: saving the audio devices: {err}");
        }
        cx.emit(super::DevicesChosen(kind));
        cx.notify();
    }

    /// Looks for the microphones, speakers and cameras the page lists.
    pub(super) fn load_voice(&mut self, cx: &mut Context<Self>) {
        self.voice = None;
        self.picker_open = None;
        self.voice_prefs = crate::view_model::calls::read_device_prefs(&self.data_dir);
        let mode = morpheus_call::AudioMode::from_env();
        let cameras: Vec<(String, String)> = morpheus_call::cameras(mode)
            .into_iter()
            .map(|c| (c.id, c.name))
            .collect();
        let finding = morpheus_call::audio_devices(mode);
        cx.spawn(async move |this, cx| {
            let found = finding.await;
            this.update(cx, |this, cx| {
                this.voice = Some(super::VoiceLists {
                    microphones: found
                        .microphones
                        .into_iter()
                        .map(|d| (d.id, d.name))
                        .collect(),
                    speakers: found.speakers.into_iter().map(|d| (d.id, d.name)).collect(),
                    cameras,
                });
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn set_autostart(&mut self, wanted: Autostart, cx: &mut Context<Self>) {
        match vm::write_autostart(wanted) {
            Ok(()) => {
                self.autostart = vm::read_autostart();
                self.startup_note = None;
            }
            Err(err) => self.startup_note = Some(err.to_string()),
        }
        cx.notify();
    }

    pub(super) fn startup_page(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut children: Vec<AnyElement> = Vec::new();
        let keep = crate::tray::keeps_running();
        match self.autostart {
            None => children.push(muted(vm::STARTUP_UNAVAILABLE, "muted").into_any_element()),
            Some(state) => {
                children.push(toggle_row_with_tip(self, cx,
                    "autostart",
                    "autostart-switch",
                    ts("Open Morpheus"),
                    "",
                    None,
                    state.enabled,
                    cx.listener(move |this, _, _, cx| {
                        this.set_autostart(
                            Autostart {
                                enabled: !state.enabled,
                                hidden: state.hidden,
                            },
                            cx,
                        )
                    }),
                ));
                let start_hidden_tip = (!keep).then_some(vm::START_HIDDEN_NEEDS_BACKGROUND);
                children.push(toggle_row_ext(self, cx,
                    "start-hidden",
                    "start-hidden-switch",
                    ts("Start hidden in the tray"),
                    "",
                    start_hidden_tip,
                    state.hidden,
                    !state.hidden_selectable_with(keep),
                    cx.listener(move |this, _, _, cx| {
                        this.set_autostart(
                            Autostart {
                                enabled: state.enabled,
                                hidden: !state.hidden,
                            },
                            cx,
                        )
                    }),
                )
                .into_any_element());
            }
        }
        if let Some(text) = &self.startup_note {
            children.push(note(text, "error", theme::danger()).into_any_element());
        }
        let background = section(
            "In the background",
            "background",
            vec![
                choice_with_tip(
                    "keep-running".into(),
                    "keep-running",
                    "",
                    ts("Keep running in the background"),
                    keep,
                    true,
                    false,
                    Some(vm::KEEP_RUNNING_HINT),
                    cx.listener(move |this, _, _, cx| {
                        crate::tray::set_keep_running(&this.data_dir, !keep);
                        cx.notify();
                    }),
                ),
            ],
            self.hl("background"),
        )
        .into_any_element();
        vec![
            background,
            section(
                "When you sign in to your computer",
                "startup",
                children,
                self.hl("startup"),
            )
            .into_any_element(),
        ]
    }

    pub(super) fn help_page(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let version = vm::version_line();
        let encryption = self.status.as_ref().and_then(|s| s.as_ref().ok()).cloned();
        let inputs = crate::diagnostics::Inputs {
            session: self.session.as_ref(),
            encryption: encryption.as_ref(),
        };
        let diagnostics = crate::diagnostics::full(window, cx, &inputs);
        if !self.diag_timer {
            self.diag_timer = true;
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(crate::diagnostics::REFRESH)
                        .await;
                    let keep = this
                        .update(cx, |this, cx| {
                            let showing = this.open
                                && this.page == crate::view_model::settings::SettingsPage::Help;
                            if showing {
                                cx.notify();
                            } else {
                                this.diag_timer = false;
                            }
                            showing
                        })
                        .unwrap_or(false);
                    if !keep {
                        break;
                    }
                }
            })
            .detach();
        }
        let text = diagnostics.text();
        let report_text = diagnostics.text_within(2200);
        let data_dir = self.data_dir.clone();
        let report = button("report-bug", "Report a bug", Kind::Primary, "report-bug")
            .child(icon("bug", 16.0).text_color(rgb(theme::on_accent_solid())))
            .child(t("Report a bug"))
            .on_click(cx.listener(move |this, _, _, cx| {
                let url = morpheus_core::bug_report_url_with(
                    env!("CARGO_PKG_VERSION"),
                    &this.data_dir,
                    &report_text,
                );
                crate::shell::open_external(&url, cx);
            }))
            .e2e("a", "button primary report-bug")
            .text(t("Report a bug"));
        let copy = button("diag-copy", "Copy all", Kind::Secondary, "diag-copy")
            .child(icon("copy", 16.0).text_color(rgb(theme::text())))
            .child(t("Copy all"))
            .on_click(cx.listener(move |_, _, _, cx| {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.clone()));
            }))
            .e2e("a", "button secondary diag-copy")
            .text(t("Copy all"));
        let folder = button(
            "diag-open-folder",
            "Open folder",
            Kind::Secondary,
            "diag-open-folder",
        )
        .child(icon("folder", 16.0).text_color(rgb(theme::text())))
        .child(t("Open folder"))
        .on_click(cx.listener(move |_, _, _, cx| {
            if std::env::var_os("MORPHEUS_E2E_PORT").is_none() {
                cx.reveal_path(&data_dir);
            }
        }))
        .e2e("a", "button secondary diag-open-folder")
        .text(t("Open folder"));
        let mut diag_children: Vec<AnyElement> = vec![
            div()
                .flex()
                .gap(px(8.0))
                .child(copy)
                .child(folder)
                .into_any_element(),
        ];
        let diag_open = self.diag_open;
        let toggle = button(
            "diag-toggle",
            ts("Show debug info"),
            Kind::Secondary,
            "diag-toggle",
        )
        .child(
            icon(
                if diag_open {
                    "chevron-down"
                } else {
                    "chevron-right"
                },
                16.0,
            )
            .text_color(rgb(theme::text())),
        )
        .child(if diag_open {
            ts("Hide debug info")
        } else {
            ts("Show debug info")
        })
        .on_click(cx.listener(move |this, _, _, cx| {
            this.diag_open = !this.diag_open;
            cx.notify();
        }))
        .e2e("button", "button secondary diag-toggle")
        .text(if diag_open {
            ts("Hide debug info")
        } else {
            ts("Show debug info")
        });
        diag_children.push(div().mt(px(10.0)).flex().child(toggle).into_any_element());
        for section in diagnostics.sections.iter().filter(|_| diag_open) {
            diag_children.push(
                div()
                    .mt(px(10.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t(&section.title))
                    .e2e("div", "diag-heading")
                    .text(t(&section.title))
                    .into_any_element(),
            );
            for (label, value) in &section.lines {
                diag_children.push(crate::diagnostics::line_element(
                    label,
                    value,
                    theme::text_muted(),
                ));
            }
        }
        let whats_new_btn = button(
            "whats-new-button",
            "What's new in this version",
            Kind::Secondary,
            "whats-new-button",
        )
        .child(icon("star", 16.0).text_color(rgb(theme::text())))
        .child(t("What's new in this version"))
        .on_click(cx.listener(|_, _, _, cx| {
            cx.emit(crate::settings::WhatsNewRequested);
        }))
        .e2e("button", "secondary whats-new-button")
        .text(t("What's new in this version"));
        let notes_link = button(
            "patch-notes-link",
            "View release on GitHub",
            Kind::Secondary,
            "patch-notes-link",
        )
        .child(icon("link", 16.0).text_color(rgb(theme::text())))
        .child(t("View release on GitHub"))
        .on_click(cx.listener(|_, _, _, cx| {
            crate::shell::open_external(&crate::patch_notes::release_page(), cx);
        }))
        .e2e("a", "button secondary patch-notes-link")
        .text(t("View release on GitHub"));
        let get_help_btn = button("help-get-help", "Get help", Kind::Primary, "help-get-help")
            .child(icon("message-circle", 16.0).text_color(rgb(theme::on_accent_solid())))
            .child(t("Get help"))
            .on_click(cx.listener(|_, _, _, cx| {
                cx.emit(super::LinkClicked(crate::view_model::about::help_space_link().to_owned()));
            }))
            .e2e("button", "primary help-get-help")
            .text(t("Get help"));
        let setup_btn = button("help-onboarding", "Set up your app again", Kind::Secondary, "help-onboarding")
            .child(icon("palette", 16.0).text_color(rgb(theme::text())))
            .child(t("Set up your app again"))
            .on_click(cx.listener(|this, _, _, cx| this.start_onboarding(cx)))
            .e2e("button", "secondary help-onboarding")
            .text(t("Set up your app again"));
        vec![
            section(
                "Get help",
                "get-help",
                vec![
                    muted(vm::HELP_SPACE_BLURB, "muted").into_any_element(),
                    div().flex().child(get_help_btn).into_any_element(),
                ],
                self.hl("get-help"),
            )
            .into_any_element(),
            section(
                "Setup",
                "setup",
                vec![
                    muted(
                        &t("Theme, layout, profile and notifications, as when you first signed in"),
                        "muted",
                    )
                    .into_any_element(),
                    div().flex().child(setup_btn).into_any_element(),
                ],
                self.hl("setup"),
            )
            .into_any_element(),
            section(
                "Report a bug",
                "report-bug",
                vec![
                    muted(vm::REPORT_BUG_BLURB, "muted").into_any_element(),
                    div().flex().child(report).into_any_element(),
                ],
                self.hl("report-bug"),
            )
            .into_any_element(),
            section(
                "Version",
                "version",
                vec![
                    div()
                        .child(version.clone())
                        .e2e("p", "")
                        .text(version)
                        .into_any_element(),
                    muted(&morpheus_core::device(), "muted").into_any_element(),
                ],
                self.hl("version"),
            )
            .into_any_element(),
            section(
                "What's new",
                "patch-notes",
                vec![
                    muted(
                        &t("See what's new in this version, with highlights and changes."),
                        "muted",
                    )
                    .into_any_element(),
                    div()
                        .flex()
                        .gap(px(10.0))
                        .child(whats_new_btn)
                        .child(notes_link)
                        .into_any_element(),
                ],
                self.hl("patch-notes"),
            )
            .into_any_element(),
            section(
                "Diagnostics",
                "diagnostics",
                diag_children,
                self.hl("diagnostics"),
            )
            .into_any_element(),
        ]
    }
}

/// 36% of the swatch: the side list's share.
fn relative_36() -> gpui::DefiniteLength {
    gpui::relative(0.36)
}

impl SettingsView {
    /// Keep a change to the streamer mode choices and tell the shell.
    fn save_streamer(
        &mut self,
        settings: crate::view_model::streamer::StreamerSettings,
        cx: &mut Context<Self>,
    ) {
        if let Err(err) = settings.save(&self.data_dir) {
            eprintln!("morpheus-desktop: saving the streamer mode setting: {err}");
        }
        crate::streamer::set_settings(settings);
        cx.emit(super::StreamerChanged);
        cx.notify();
    }

    pub(super) fn streamer_page(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        use crate::view_model::streamer::StreamerSettings;
        let s = crate::streamer::settings();
        let switch =
            |class: &'static str, switch_id: &'static str, label: &'static str, checked: bool, change: fn(&mut StreamerSettings)| {
                toggle_row(self, cx,
                    class,
                    switch_id,
                    label,
                    "",
                    checked,
                    cx.listener(move |this, _, _, cx| {
                        let mut now = crate::streamer::settings();
                        change(&mut now);
                        this.save_streamer(now, cx);
                    }),
                )
            };
        let children = vec![
            switch("streamer-auto", "streamer-auto-switch", ts("Turn on by itself while I share my screen"), s.auto, |s| s.auto = !s.auto),
            toggle_row(self, cx,
                "streamer-now",
                "streamer-now-switch",
                ts("Turn on now"),
                "",
                crate::streamer::active(),
                cx.listener(|this, _, _, cx| {
                    let next = if crate::streamer::active() {
                        crate::streamer::turn_off()
                    } else {
                        crate::streamer::turn_on()
                    };
                    this.save_streamer(next, cx);
                }),
            ),
            group(
                "What to hide",
                "",
                None,
                false,
                vec![
                    switch("streamer-names", "streamer-names-switch", ts("People's names (shortened to a letter)"), s.names, |s| s.names = !s.names),
                    switch("streamer-notifications", "streamer-notifications-switch", ts("What notifications say"), s.notifications, |s| {
                        s.notifications = !s.notifications
                    }),
                    switch("streamer-ids", "streamer-ids-switch", ts("IDs, e-mail addresses, phone numbers and links"), s.ids, |s| s.ids = !s.ids),
                ],
            ),
            switch("streamer-ask", "streamer-ask-switch", ts("Ask before opening another channel while I share"), s.ask, |s| s.ask = !s.ask),
            switch(
                "streamer-remember-opened",
                "streamer-remember-opened-switch",
                ts("Don't ask again for channels you've already opened this stream"),
                s.remember_opened,
                |s| s.remember_opened = !s.remember_opened,
            ),
        ];
        vec![section_with_tip(
            "Streamer mode",
            "streamer",
            Some("Hides what could give you or others away while you share your screen, as in Discord: names are shortened to a first letter, IDs and links are dotted out, notifications say nothing."),
            children,
            self.hl("streamer"),
        ).into_any_element()]
    }
}

impl SettingsView {
    /// Security > Locked chats: how long an unlocked chat that is not looked
    /// at stays unlocked.
    pub(super) fn locked_chats_section(&self, cx: &mut Context<Self>) -> AnyElement {
        use crate::view_model::locks::{AutoLock, TimeUnit, describe_secs};
        let now = crate::locks::auto_lock();
        let custom = self.lock_custom_open || now.is_custom();
        let mut children = Vec::new();
        let open = self.picker_open == Some("locked-chats");
        let shown = if custom {
            match now {
                AutoLock::After(secs) if now.is_custom() => {
                    crate::view_model::i18n::tf(
                        "Custom (%{time})",
                        &[("time", &describe_secs(secs))],
                    )
                }
                _ => t("Custom"),
            }
        } else {
            match now {
                AutoLock::Immediately => t("Immediately"),
                AutoLock::After(secs) => describe_secs(secs),
                AutoLock::Never => t("Never"),
            }
        };

        let head = div()
            .id("locked-chats-current")
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .px(px(12.0))
            .py(px(8.0))
            .rounded(px(theme::RADIUS_SM))
            .bg(theme::fill_input())
            .cursor_pointer()
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _, window, cx| {
                this.picker_open = if this.picker_open == Some("locked-chats") {
                    None
                } else {
                    Some("locked-chats")
                };
                if this.picker_open == Some("locked-chats") {
                    this.locked_chats_upward = true;
                }
                cx.notify();
            }))
            .child(div().child(shown.clone()).e2e("span", "").text(shown))
            .child(icon("chevron-down", 16.0).text_color(rgb(theme::text_muted())))
            .e2e(
                "button",
                if open {
                    "locked-chats-current open"
                } else {
                    "locked-chats-current"
                },
            )
            .attr("id", "locked-chats-current");

        let label_row = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .text_color(rgb(theme::text_muted()))
            .child(icon("lock", 16.0))
            .child(
                div()
                    .child(t("Auto-lock timeout"))
                    .e2e("span", "locked-chats-label")
                    .text(t("Auto-lock timeout")),
            );

        let mut dropdown = div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(label_row)
            .child(head);

        if open {
            let options: [(&str, String, Option<AutoLock>, bool); 10] = [
                (
                    "now",
                    t("Immediately"),
                    Some(AutoLock::Immediately),
                    !custom && now == AutoLock::Immediately,
                ),
                (
                    "60",
                    describe_secs(60),
                    Some(AutoLock::After(60)),
                    !custom && now == AutoLock::After(60),
                ),
                (
                    "300",
                    describe_secs(300),
                    Some(AutoLock::After(300)),
                    !custom && now == AutoLock::After(300),
                ),
                (
                    "900",
                    describe_secs(900),
                    Some(AutoLock::After(900)),
                    !custom && now == AutoLock::After(900),
                ),
                (
                    "3600",
                    describe_secs(3600),
                    Some(AutoLock::After(3600)),
                    !custom && now == AutoLock::After(3600),
                ),
                (
                    "14400",
                    describe_secs(14400),
                    Some(AutoLock::After(14400)),
                    !custom && now == AutoLock::After(14400),
                ),
                (
                    "28800",
                    describe_secs(28800),
                    Some(AutoLock::After(28800)),
                    !custom && now == AutoLock::After(28800),
                ),
                (
                    "86400",
                    describe_secs(86400),
                    Some(AutoLock::After(86400)),
                    !custom && now == AutoLock::After(86400),
                ),
                (
                    "never",
                    t("Never"),
                    Some(AutoLock::Never),
                    !custom && now == AutoLock::Never,
                ),
                (
                    "custom",
                    t("Custom"),
                    None,
                    custom,
                ),
            ];

            let option_elements = options.into_iter().map(|(key, label, target, selected)| {
                div()
                    .id(SharedString::from(format!("locked-chats-option-{key}")))
                    .px(px(12.0))
                    .py(px(8.0))
                    .rounded(px(theme::RADIUS_SM))
                    .cursor_pointer()
                    .text_color(rgb(theme::text()))
                    .when(selected, |d| d.bg(rgba(theme::bg_selected())))
                    .hover(|s| s.bg(rgba(theme::bg_hover())))
                    .child(label.clone())
                    .on_mouse_down(gpui::MouseButton::Left, cx.listener(move |this, _, _, cx| {
                        this.picker_open = None;
                        this.lock_custom_open = target.is_none();
                        this.lock_custom_error = None;
                        if let Some(to) = target {
                            crate::locks::set_auto_lock(to);
                        } else {
                            this.apply_lock_custom(cx);
                        }
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.picker_open = None;
                        this.lock_custom_open = target.is_none();
                        this.lock_custom_error = None;
                        if let Some(to) = target {
                            crate::locks::set_auto_lock(to);
                        } else {
                            this.apply_lock_custom(cx);
                        }
                        cx.notify();
                    }))
                    .e2e(
                        "button",
                        if selected {
                            "locked-chats-option selected"
                        } else {
                            "locked-chats-option"
                        },
                    )
                    .attr("id", format!("locked-chats-option-{key}"))
                    .attr("data-value", key)
                    .text(label)
            });

            let options_div = crate::motion::fade_in(
                div()
                .id("locked-chats-options")
                .flex()
                .flex_col()
                .p(px(4.0))
                .rounded(px(theme::RADIUS_SM))
                .bg(theme::fill_elevated())
                .children(option_elements)
                .absolute()
                .bottom(px(42.0))
                .left_0()
                .right_0()
                .shadow_lg()
                .border_1()
                .border_color(rgba(theme::edge())),
                "locked-chats-options-in",
            )
                .e2e("div", "locked-chats-options")
                .attr("id", "locked-chats-options")
                .attr("role", "listbox");

            dropdown = dropdown.child(options_div);
        }

        children.push(dropdown.into_any_element());

        if custom {
            let mut row = div().flex().items_center().gap(px(12.0)).child(
                div()
                    .w(px(90.0))
                    .child(self.lock_custom_input.clone())
                    .e2e("div", "lock-custom-number"),
            );
            for unit in TimeUnit::ALL {
                row = row.child(choice(
                    format!("lock-unit-{}", unit.label()),
                    "lock-unit",
                    unit.label(),
                    unit.label(),
                    self.lock_unit == unit,
                    false,
                    false,
                    cx.listener(move |this, _, _, cx| {
                        this.lock_unit = unit;
                        this.apply_lock_custom(cx);
                    }),
                ));
            }
            let mut block = div().flex().flex_col().gap(px(6.0)).child(row);
            if let Some(message) = &self.lock_custom_error {
                block = block.child(
                    crate::motion::fade_in(
                    div()
                        .text_color(rgb(theme::danger()))
                        .child(message.clone()),
                        "lock-custom-error-in",
                    )
                        .e2e("div", "lock-custom-error")
                        .text(message.clone()),
                );
            }
            children.push(fade_in_any("lock-custom-in", block.e2e("div", "lock-custom").into_any_element()));
        }
        section_with_tip(
            "Auto-lock timeout for locked chats",
            "locked-chats",
            Some("A chat locked with a password (its menu, Lock with a password) opens again with the password only. Unlocked, it locks itself when you have not been looking at it for a while."),
            children,
            self.hl("locked-chats"),
        )
        .into_any_element()
    }
}

// ---- Edit Profile -----------------------------------------------------------------

impl SettingsView {
    /// Puts the account's current display name in the name box.
    pub(super) fn load_own_name(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        let managing = session.account_management_url();
        cx.spawn(async move |this, cx| {
            let url = managing.await.ok().flatten();
            this.update(cx, |this, cx| {
                this.manage_url = url;
                cx.notify();
            })
            .ok();
        })
        .detach();
        self.picked = None;
        self.profile_note = None;
        let profile = session.own_profile();
        cx.spawn(async move |this, cx| {
            if let Ok(profile) = profile.await {
                this.update(cx, |this, cx| {
                    let name = profile.name;
                    this.name_input
                        .update(cx, |input, cx| input.set_value(&name, cx));
                })
                .ok();
            }
        })
        .detach();
    }

    /// Runs a profile call; its note says how it went and the shell reads the profile again.
    fn run_profile(
        &mut self,
        call: impl std::future::Future<Output = Result<(), String>> + 'static,
        done: &'static str,
        cx: &mut Context<Self>,
    ) {
        if self.profile_busy {
            return;
        }
        self.profile_busy = true;
        self.profile_note = None;
        cx.spawn(async move |this, cx| {
            let result = call.await;
            this.update(cx, |this, cx| {
                this.profile_busy = false;
                match result {
                    Ok(()) => {
                        this.profile_note = Some(Ok(done.to_owned()));
                        cx.emit(super::OwnProfileChanged);
                    }
                    Err(err) => this.profile_note = Some(Err(err)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub(super) fn save_name(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        self.editing_name = false;
        let name = self.name_input.read(cx).value().to_owned();
        self.own.0 = name.clone();
        let call = session.set_display_name(name);
        self.run_profile(
            async move { call.await.map_err(|err| err.to_string()) },
            ts("Saved."),
            cx,
        );
    }

    fn pick_picture(&mut self, cx: &mut Context<Self>) {
        // Tests cannot drive the system's file dialog: they name the file.
        #[cfg(feature = "e2e")]
        if let Ok(path) = std::env::var("MORPHEUS_E2E_PICK") {
            self.picture_picked(std::path::PathBuf::from(path), cx);
            return;
        }
        let picking = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(ts("Choose a picture").into()),
            filters: crate::view_model::room_dialogs::picture_filters(),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picking.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            this.update(cx, |this, cx| this.picture_picked(path, cx))
                .ok();
        })
        .detach();
    }

    /// Shows the picked file as a preview; nothing changes until "Set as avatar".
    fn picture_picked(&mut self, path: std::path::PathBuf, cx: &mut Context<Self>) {
        match std::fs::read(&path).ok().and_then(picked_from) {
            Some(picked) => {
                self.picked = Some(picked);
                self.profile_note = None;
            }
            None => {
                self.picked = None;
                self.profile_note = Some(Err(t("That file is not a picture Morpheus can show.")));
            }
        }
        cx.notify();
    }

    fn set_picture(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        let Some(picked) = self.picked.take() else {
            return;
        };
        let rect = picked.crop.source_rect();
        let bytes = picked.image.bytes.clone();
        let cut = cx.background_spawn(async move {
            cropped_png(&bytes, rect, crate::view_model::crop::OUTPUT_SIDE)
        });
        self.run_profile(
            async move {
                let png = cut.await?;
                let path = std::env::temp_dir().join(format!(
                    "morpheus-avatar-{}-{}.png",
                    std::process::id(),
                    rect.x ^ rect.y
                ));
                std::fs::write(&path, png).map_err(|err| err.to_string())?;
                let done = session.set_avatar(path.clone()).await;
                let _ = std::fs::remove_file(&path);
                done.map_err(|err| err.to_string())
            },
            ts("Picture updated."),
            cx,
        );
    }

    fn remove_picture(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        self.picked = None;
        let call = session.remove_avatar();
        self.run_profile(
            async move { call.await.map_err(|err| err.to_string()) },
            ts("Picture removed."),
            cx,
        );
    }

    /// The Profile section: the picture and the display name (#808), shared with the first-run setup's
    /// Your profile step (#934).
    pub(super) fn profile_section(&self, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.profile_busy;
        let note = self.profile_note.as_ref().map(|note| match note {
            Ok(text) => super::note(text, "ok", theme::ok()).into_any_element(),
            Err(text) => super::note(text, "error", theme::danger()).into_any_element(),
        });

        let mut profile_children: Vec<AnyElement> = Vec::new();

        if let Some(picked) = &self.picked {
            let crop_view = crate::crop_view::crop_view(
                picked,
                |this: &mut SettingsView| this.picked.as_mut(),
                cx,
            );
            let set = button("set-picture", "Set as avatar", Kind::Primary, "")
                .when(busy, |d| d.opacity(0.5))
                .child(icon("check", 14.0))
                .child(t("Set as avatar"))
                .on_click(cx.listener(|this, _, _, cx| this.set_picture(cx)))
                .e2e("button", "primary set-picture")
                .text(t("Set as avatar"));
            let cancel = button("cancel-picture", "Cancel", Kind::Secondary, "")
                .child(icon("x", 14.0).text_color(rgb(theme::text())))
                .child(t("Cancel"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.picked = None;
                    cx.notify();
                }))
                .e2e("button", "secondary cancel-picture")
                .text(t("Cancel"));
            let crop_box = div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(crop_view)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(set)
                        .child(cancel),
                );
            profile_children.push(fade_in_any("settings-crop-in", crop_box.into_any_element()));
        } else {
            let avatar_badge = div()
                .absolute()
                .bottom_0()
                .right_0()
                .size(px(24.0))
                .rounded_full()
                .bg(rgb(theme::accent_solid()))
                .text_color(rgb(theme::on_accent_solid()))
                .border_2()
                .border_color(theme::fill_elevated())
                .flex()
                .items_center()
                .justify_center()
                .child(icon("pencil", 14.0))
                .e2e("button", "avatar-pencil-badge pick-picture");

            let avatar_box = div()
                .id("profile-avatar-container")
                .relative()
                .size(px(72.0))
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.pick_picture(cx)))
                .child(crate::media::avatar(
                    self.own.1.clone(),
                    &self.own.0,
                    72.0,
                    None,
                ))
                .child(avatar_badge)
                .e2e("div", "profile-preview profile-avatar");

            let remove_opt = self.own.1.is_some().then(|| {
                crate::motion::fade_in(
                div()
                    .id("remove-picture")
                    .cursor_pointer()
                    .text_size(px(0.75 * theme::REM))
                    .text_color(rgb(theme::text_muted()))
                    .hover(|s| s.text_color(rgb(theme::danger())).underline())
                    .child(t("Remove picture"))
                    .on_click(cx.listener(|this, _, _, cx| this.remove_picture(cx))),
                    "settings-remove-picture-in",
                )
                    .e2e("button", "remove-picture")
                    .text(t("Remove picture"))
            });

            let avatar_col = div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(6.0))
                .child(avatar_box)
                .children(remove_opt);

            let display_name_text = if self.own.0.trim().is_empty() {
                t("Display name")
            } else {
                self.own.0.clone().into()
            };

            let name_display = div()
                .id("profile-display-name")
                .flex()
                .items_center()
                .gap(px(8.0))
                .cursor_pointer()
                .on_click(cx.listener(|this, _, window, cx| {
                    this.editing_name = true;
                    let own_name = this.own.0.clone();
                    this.name_input.update(cx, |input, cx| {
                        input.set_value(&own_name, cx);
                        input.focus(window);
                    });
                    cx.notify();
                }))
                .child(
                    div()
                        .text_size(px(1.125 * theme::REM))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(theme::text()))
                        .child(display_name_text.clone())
                        .e2e("span", "settings-profile-name profile-name")
                        .text(display_name_text)
                        .attr("data-setting", "profile-name"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .p(px(4.0))
                        .rounded(px(theme::RADIUS_SM))
                        .text_color(rgb(theme::text_muted()))
                        .hover(|s| s.text_color(rgb(theme::text())))
                        .child(icon("pencil", 14.0))
                        .e2e("button", "edit-name-button"),
                );

            let save = button("save-name", "Save", Kind::Primary, "")
                .when(busy, |d| d.opacity(0.6))
                .child(icon("check", 14.0))
                .child(t("Save"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.save_name(cx);
                }))
                .e2e("button", "primary save-name")
                .text(t("Save"));

            let cancel = button("cancel-name", "Cancel", Kind::Secondary, "")
                .child(icon("x", 14.0).text_color(rgb(theme::text())))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.editing_name = false;
                    let own_name = this.own.0.clone();
                    this.name_input.update(cx, |input, cx| input.set_value(&own_name, cx));
                    cx.notify();
                }))
                .e2e("button", "secondary cancel-name")
                .text(t("Cancel"));

            let name_edit = div()
                .id("profile-name-edit")
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .w(px(220.0))
                        .child(self.name_input.clone()),
                )
                .child(save)
                .child(cancel);

            // The edit row and the name each fade in as they take the place of the other (#1029).
            let edit_in = crate::motion::arrives_late("settings-name-edit", self.editing_name);
            let display_in = crate::motion::arrives_late("settings-name-display", !self.editing_name);
            let name_node = if self.editing_name {
                div().opacity(edit_in).child(name_edit).into_any_element()
            } else {
                div().opacity(display_in).child(name_display).into_any_element()
            };

            let profile_row = div()
                .flex()
                .items_center()
                .gap(px(16.0))
                .child(avatar_col)
                .child(name_node)
                .into_any_element();

            profile_children.push(profile_row);
        }

        if let Some(note_el) = note {
            profile_children.push(note_el);
        }

        section_with_tip(
            "Profile",
            "profile-picture",
            Some("Your display name and avatar picture shown to other users."),
            profile_children,
            self.hl("profile-picture") || self.hl("profile-name"),
        )
        .into_any_element()
    }

    pub(super) fn edit_profile_page(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let profile_section = self.profile_section(cx);
        let activity = self.activity_sections(cx);
        vec![profile_section].into_iter().chain(activity).collect()
    }
}

/// One colour of the picker grid: hue across, lightness down (yellow column excluded). Two
/// rows rather than five, so the wheel's picker still fits below the theme tiles (#923).
fn colour_grid() -> Vec<Vec<u32>> {
    use crate::view_model::theme::from_hsl;
    [0.32, 0.68]
        .into_iter()
        .map(|l| {
            (0..12)
                .filter(|&i| i != 2)
                .map(|i| from_hsl(i as f32 * 30.0, 0.6, l))
                .collect()
        })
        .collect()
}

/// The picker's hue/saturation wheel (#923), drawn once as a PNG: hue around the rim (0 to
/// the right, clockwise, as [`crate::view_model::theme::wheel_pick`] reads it) and saturation
/// from the white middle out, the same wheel the phone draws. Decoded once and kept.
fn wheel_image() -> std::sync::Arc<gpui::Image> {
    use crate::view_model::theme::{from_hsv, mix, wheel_pick};
    static WHEEL: std::sync::OnceLock<std::sync::Arc<gpui::Image>> = std::sync::OnceLock::new();
    WHEEL
        .get_or_init(|| {
            // Twice the 180 px it is drawn at, so it stays sharp.
            const SIDE: u32 = 360;
            let middle = SIDE as f32 / 2.0;
            let mut pixels = Vec::with_capacity((SIDE * SIDE * 4) as usize);
            for y in 0..SIDE {
                for x in 0..SIDE {
                    let (dx, dy) = (x as f32 + 0.5 - middle, y as f32 + 0.5 - middle);
                    let distance = dx.hypot(dy);
                    let (hue, saturation) = wheel_pick(dx, dy, middle);
                    let base = from_hsv(hue, saturation, 1.0);
                    // White at the middle, fading out to the rim: the wheel's own light.
                    let light = 1.0 - (distance / middle).min(1.0);
                    let colour = mix(base, 0xffffff, light * 0.9);
                    let alpha = ((middle - distance + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
                    pixels.extend_from_slice(&[
                        (colour >> 16) as u8,
                        (colour >> 8) as u8,
                        colour as u8,
                        alpha,
                    ]);
                }
            }
            let mut bytes = Vec::new();
            {
                let mut encoder = png::Encoder::new(&mut bytes, SIDE, SIDE);
                encoder.set_color(png::ColorType::Rgba);
                encoder.set_depth(png::BitDepth::Eight);
                if let Ok(mut writer) = encoder.write_header() {
                    let _ = writer.write_image_data(&pixels);
                }
            }
            std::sync::Arc::new(gpui::Image::from_bytes(gpui::ImageFormat::Png, bytes))
        })
        .clone()
}

impl SettingsView {
    /// One of Appearance's colour sliders (`which` 0 hue, 1 saturation, 2 value): a
    /// gradient `track`, a handle at `fraction`, dragged to change the colour live
    /// (kept on release) and reset by a double click.
    fn hsv_slider(
        &self,
        which: usize,
        name: &'static str,
        label: &'static str,
        fraction: f32,
        shown: String,
        track: AnyElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        use std::rc::Rc;
        let bar: Rc<std::cell::Cell<gpui::Bounds<gpui::Pixels>>> = Rc::default();
        let at = {
            let bar = bar.clone();
            move |x: gpui::Pixels| -> Option<f32> {
                let bounds = bar.get();
                let width = f32::from(bounds.size.width);
                (width > 0.0).then(|| f32::from(x - bounds.origin.x) / width)
            }
        };
        let move_at = at.clone();
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .w_full()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .text_size(px(0.85 * theme::REM))
                    .text_color(rgb(theme::text_muted()))
                    .child(label)
                    .child(div().text_color(rgb(theme::text_faint())).child(shown)),
            )
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(20.0))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            if event.click_count >= 2 {
                                this.drag_hsv(which, None, true, cx);
                            } else if let Some(f) = at(event.position.x) {
                                this.drag_hsv(which, Some(f), false, cx);
                            }
                        }),
                    )
                    .on_mouse_move(
                        cx.listener(move |this, event: &gpui::MouseMoveEvent, _, cx| {
                            if event.pressed_button == Some(MouseButton::Left)
                                && let Some(f) = move_at(event.position.x)
                            {
                                this.drag_hsv(which, Some(f), false, cx);
                            }
                        }),
                    )
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(move |this, _: &gpui::MouseUpEvent, _, cx| {
                            this.keep_custom(cx)
                        }),
                    )
                    .on_mouse_up_out(
                        MouseButton::Left,
                        cx.listener(move |this, _: &gpui::MouseUpEvent, _, cx| {
                            this.keep_custom(cx)
                        }),
                    )
                    .child(
                        canvas(move |bounds, _, _| bar.set(bounds), |_, _, _, _| {})
                            .absolute()
                            .inset_0(),
                    )
                    .child(
                        crate::menu::slider_track(6.0, track)
                            .child(crate::menu::slider_handle(fraction, 3.0))
                            .e2e("div", "slider-track"),
                    )
                    .e2e("div", &format!("hsv-slider {name}"))
                    .attr("data-value", {
                        let scale = if which == 0 { 360.0 } else { 100.0 };
                        ((fraction * scale).round() as i32).to_string()
                    }),
            )
            .into_any_element()
    }

    /// The colour being made, as the phone's picker (#903, #923): the hue/saturation wheel,
    /// then the brightness slider.
    fn colour_controls(&self, cx: &mut Context<Self>) -> AnyElement {
        use crate::view_model::theme::from_hsv;
        let v = self.hsv.2;
        let track = div()
            .absolute()
            .inset_0()
            .flex()
            .child(div().h_full().flex_1().bg(gpui::linear_gradient(
                90.0,
                gpui::linear_color_stop(rgb(0x000000), 0.0),
                gpui::linear_color_stop(rgb(from_hsv(self.hsv.0, self.hsv.1, 1.0)), 1.0),
            )))
            .into_any_element();
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(self.colour_wheel(cx))
            .child(self.hsv_slider(
                2,
                "brightness",
                ts("Brightness"),
                v,
                format!("{}%", (v * 100.0).round() as i32),
                track,
                cx,
            ))
            .into_any_element()
    }

    /// The hue/saturation wheel (#923): hue around the rim (0 to the right, clockwise) and
    /// saturation from the white middle out, with the thumb where the colour sits. A click or
    /// drag anywhere on it picks that colour live (kept when the button lets go); the arrow
    /// keys turn the hue and the brightness.
    fn colour_wheel(&self, cx: &mut Context<Self>) -> AnyElement {
        use crate::view_model::theme::wheel_offset;
        const SIZE: f32 = 180.0;
        let (h, s) = (self.hsv.0, self.hsv.1);
        let bounds = self.wheel_bounds.clone();
        let pick_at = {
            let bounds = bounds.clone();
            move |pos: gpui::Point<gpui::Pixels>| -> Option<(f32, f32, f32)> {
                let b = bounds.get();
                let width = f32::from(b.size.width);
                let height = f32::from(b.size.height);
                let radius = width.min(height) / 2.0;
                (radius > 0.0).then(|| {
                    (
                        f32::from(pos.x) - (f32::from(b.origin.x) + width / 2.0),
                        f32::from(pos.y) - (f32::from(b.origin.y) + height / 2.0),
                        radius,
                    )
                })
            }
        };
        let moved = pick_at.clone();
        // The thumb sits where the colour is; on the first frame the bounds are not known yet,
        // so it waits at the middle (the next frame puts it right).
        let b = bounds.get();
        let width = f32::from(b.size.width);
        let radius = if width > 0.0 {
            width.min(f32::from(b.size.height)) / 2.0
        } else {
            SIZE / 2.0
        };
        let (dx, dy) = wheel_offset(h, s, radius);
        let thumb = crate::view_model::theme::from_hsv(h, s, self.hsv.2);
        div()
            .relative()
            .size(px(SIZE))
            .flex_none()
            .cursor_pointer()
            .child(
                gpui::img(crate::media::drawn(wheel_image()))
                    .size_full()
                    .object_fit(gpui::ObjectFit::Fill),
            )
            .child(
                canvas(move |b, _, _| bounds.set(b), |_, _, _, _| {})
                    .absolute()
                    .inset_0(),
            )
            .child(
                div()
                    .absolute()
                    .left(px(SIZE / 2.0 + dx - 8.0))
                    .top(px(SIZE / 2.0 + dy - 8.0))
                    .size(px(16.0))
                    .rounded_full()
                    .bg(rgb(thumb))
                    .border_2()
                    .border_color(rgb(0xffffff))
                    .e2e("div", "colour-wheel-thumb"),
            )
            .track_focus(&self.wheel_focus)
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
                let key = event.keystroke.key.as_str();
                if matches!(key, "left" | "right" | "up" | "down") {
                    cx.stop_propagation();
                    this.nudge_wheel(key, cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.wheel_focus.focus(window);
                    if let Some((dx, dy, radius)) = pick_at(event.position) {
                        this.drag_wheel(Some((dx, dy)), radius, false, cx);
                    }
                }),
            )
            .on_mouse_move(cx.listener(
                move |this, event: &gpui::MouseMoveEvent, _, cx| {
                    if event.pressed_button == Some(MouseButton::Left)
                        && let Some((dx, dy, radius)) = moved(event.position)
                    {
                        this.drag_wheel(Some((dx, dy)), radius, false, cx);
                    }
                },
            ))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &gpui::MouseUpEvent, _, cx| this.keep_custom(cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _: &gpui::MouseUpEvent, _, cx| this.keep_custom(cx)),
            )
            .e2e("div", "colour-wheel")
            .attr("data-hue", format!("{}", h.round() as i32))
            .attr("data-sat", format!("{}", (s * 100.0).round() as i32))
            .attr(
                "data-centre",
                format!(
                    "{:.0},{:.0}",
                    f32::from(b.origin.x) + f32::from(b.size.width) / 2.0,
                    f32::from(b.origin.y) + f32::from(b.size.height) / 2.0
                ),
            )
            .focusable(&self.wheel_focus)
            .into_any_element()
    }

    /// The theme the colour makes (#923): a small chat in it, with the generated scheme's
    /// primary, secondary, tertiary and surface swatches under it, as the phone shows it.
    fn colour_preview(&self) -> Option<AnyElement> {
        use crate::view_model::theme::derive;
        // With no custom colour yet the preview shows the app's own blue, so the picker is
        // never empty (as the phone's).
        let p = derive(self.custom.unwrap_or(0x2a4d8f));
        let m = p.material();
        let mut swatches = Vec::new();
        for (class, label, fill) in [
            ("scheme-primary", ts("Primary"), m.primary),
            ("scheme-secondary", ts("Secondary"), m.secondary),
            ("scheme-tertiary", ts("Tertiary"), m.tertiary),
            ("scheme-surface", ts("Surface"), m.surface),
        ] {
            swatches.push(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .h(px(20.0))
                            .rounded(px(theme::RADIUS_SM))
                            .bg(rgb(fill))
                            .e2e("div", class),
                    )
                    .child(
                        div()
                            .text_size(px(0.7 * theme::REM))
                            .text_color(rgb(theme::text_muted()))
                            .child(label),
                    ),
            );
        }
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .w_full()
                        .h(px(110.0))
                        .rounded(px(theme::RADIUS_LG))
                        .overflow_hidden()
                        .child(div().w(px(12.0)).h_full().bg(rgb(p.bg_rail)))
                        .child(
                            div()
                                .w(px(76.0))
                                .h_full()
                                .bg(rgb(p.bg_sidebar))
                                .flex()
                                .flex_col()
                                .gap(px(5.0))
                                .p(px(8.0))
                                .child(
                                    div()
                                        .text_size(px(0.75 * theme::REM))
                                        .text_color(rgb(p.text))
                                        .child("# general"),
                                )
                                .child(
                                    div()
                                        .text_size(px(0.75 * theme::REM))
                                        .text_color(rgb(p.text_muted))
                                        .child("# random"),
                                ),
                        )
                        .child(
                            div()
                                .flex_1()
                                .h_full()
                                .bg(rgb(p.bg_chat))
                                .flex()
                                .flex_col()
                                .gap(px(5.0))
                                .p(px(8.0))
                                .child(
                                    div().text_size(px(0.78 * theme::REM)).text_color(rgb(p.text)).child(ts("Hello there")),
                                )
                                .child(
                                    div().text_size(px(0.78 * theme::REM)).text_color(rgb(p.text_muted)).child(ts("A quieter line")),
                                )
                                .child(
                                    div()
                                        .ml_auto()
                                        .px(px(10.0))
                                        .py(px(3.0))
                                        .rounded(px(theme::RADIUS_SM))
                                        .bg(rgb(p.accent_solid))
                                        .text_size(px(0.75 * theme::REM))
                                        .text_color(rgb(crate::view_model::theme::on_colour(p.accent_solid)))
                                        .child(ts("Send")),
                                ),
                        ),
                )
                .child(div().flex().gap(px(8.0)).children(swatches))
                .e2e("div", "colour-preview")
                .attr("data-bg", format!("{:06x}", p.bg_chat))
                .attr("data-color", format!("{:06x}", p.text))
                .into_any_element(),
        )
    }

    /// A tile of the theme row: the swatch, the label under it, and a ring while selected.
    /// The label sits on the tile's own fill, so it takes the theme's text colour.
    fn tile_frame(
        id: String,
        selected: bool,
        swatch: gpui::Div,
        label: String,
    ) -> gpui::Stateful<gpui::Div> {
        div()
            .id(ElementId::from(SharedString::from(id)))
            // The row has no scroll: the tiles share its width, up to their usual size.
            .flex_1()
            .min_w_0()
            .max_w(px(140.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .p(px(8.0))
            .rounded(px(theme::RADIUS_LG))
            .border_2()
            .border_color(if selected {
                rgb(theme::accent())
            } else {
                theme::fill_elevated()
            })
            .bg(theme::fill_elevated())
            .cursor_pointer()
            .child(swatch.e2e("div", "theme-swatch").attr(
                "radius",
                theme::radius_attr(theme::inner_radius(theme::RADIUS_LG, 10.0)),
            ))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(label.clone())
                    .e2e("span", "theme-name")
                    .text(&label),
            )
    }

    fn two_halves(side: u32, chat: u32) -> gpui::Div {
        div()
            .flex()
            .w_full()
            .h(px(72.0))
            // Inside the tile (padding 8, ring 2): the tile's radius less that (#505).
            .rounded(px(theme::inner_radius(theme::RADIUS_LG, 10.0)))
            .overflow_hidden()
            .child(div().w(relative_36()).h_full().bg(rgb(side)))
            .child(div().flex_1().h_full().bg(rgb(chat)))
    }

    /// A built-in theme of the row.
    fn theme_tile(
        &self,
        theme_choice: Theme,
        selected: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (side, chat) = theme::swatch_of(theme_choice);
        Self::tile_frame(
            format!("theme-{}", theme_choice.key()),
            selected,
            Self::two_halves(side, chat),
            t(theme_choice.label()).to_string(),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.theme = theme_choice;
            this.set_custom_shown(None, cx);
            cx.emit(ThemeChosen(theme_choice));
            cx.notify();
        }))
        .e2e(
            "button",
            if selected {
                "theme-option selected"
            } else {
                "theme-option"
            },
        )
        .attr("data-theme", theme_choice.key())
        .attr("radius", theme::radius_attr(theme::RADIUS_LG))
        .into_any_element()
    }

    /// A recent custom colour of the row: clicking it applies it.
    fn recent_tile(
        &self,
        base: Theme,
        colour: u32,
        selected: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = crate::view_model::theme::derive(colour);
        let key = format!("{colour:06x}");
        let look = crate::view_model::theme_history::Look {
            theme: base,
            colour: Some(colour),
        };
        Self::tile_frame(
            format!("recent-{key}"),
            selected,
            Self::two_halves(p.bg_sidebar, p.bg_chat),
            format!("#{key}"),
        )
        .on_click(cx.listener(move |_, _, _, cx| cx.emit(super::HistoryRestore(look))))
        .e2e(
            "button",
            if selected {
                "theme-option recent selected"
            } else {
                "theme-option recent"
            },
        )
        .attr("data-colour", key)
        .attr("data-base", base.key())
        .into_any_element()
    }

    /// Appearance's language: the system's (the default) or one of ours, kept on this
    /// device and shown at once.
    fn language_section(&self, cx: &mut Context<Self>) -> impl IntoElement {
        use crate::view_model::i18n::{self, Choice};
        let system_now = i18n::from_system(&i18n::system_languages());
        let system_name = i18n::LANGUAGES
            .iter()
            .find(|l| l.code == system_now)
            .map(|l| l.name)
            .unwrap_or("English");
        let mut options: Vec<(Choice, String)> = vec![(
            Choice::System,
            format!("{} ({system_name})", t("System default")),
        )];
        options.extend(
            i18n::LANGUAGES
                .iter()
                .map(|l| (Choice::Fixed(l.code), l.name.to_owned())),
        );
        let choices: Vec<AnyElement> = options
            .into_iter()
            .map(|(option, label)| {
                // The language's own name is never translated: it is what its speakers look for.
                choice(
                    format!("language-{}", option.key()),
                    "language",
                    option.key(),
                    &label,
                    self.lang == option,
                    false,
                    false,
                    cx.listener(move |this, _, _, cx| {
                        this.lang = option;
                        if let Err(err) = i18n::save_choice(&this.data_dir, option) {
                            eprintln!("morpheus-desktop: saving the language: {err}");
                        }
                        i18n::set_language(option.resolve(&i18n::system_languages()));
                        cx.refresh_windows();
                        cx.notify();
                    }),
                )
            })
            .collect();
        section_with_tip(
            "Language",
            "language",
            Some("The language Morpheus is shown in. Text that is not translated yet stays in English."),
            vec![
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(16.0))
                    .children(choices)
                    .e2e("div", "language-options")
                    .into_any_element(),
            ],
            self.hl("language"),
        )
    }

    /// Appearance's 24-hour time: times read "3:07 PM" unless this is on ("15:07"); kept.
    fn clock_section(&self, cx: &mut Context<Self>) -> impl IntoElement {
        use crate::view_model::format;
        let on = format::use_24_hour();
        let toggle = toggle_row(self, cx,
            "clock-row",
            "clock-switch",
            ts("24-hour time"),
            "",
            on,
            cx.listener(move |this, _, window, cx| {
                let now = !format::use_24_hour();
                format::set_24_hour(now);
                if let Err(err) = format::save_24_hour(&this.data_dir, now) {
                    eprintln!("morpheus-desktop: saving the clock: {err}");
                }
                window.refresh();
                cx.notify();
            }),
        );
        section_with_tip(
            "Time format",
            "clock",
            Some("Times show as 3:07 PM. Turn this on for 24-hour (military) time, 15:07, everywhere a time is shown."),
            vec![toggle],
            self.hl("clock"),
        )
    }

    /// Appearance's Chat bubbles: messages in bubbles, yours on the right (off: today's layout).
    pub(super) fn bubbles_section(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let on = vm::chat_bubbles();
        let toggle = toggle_row_with_tip(self, cx,
            "chat-bubbles-row",
            "chat-bubbles-switch",
            ts("Chat bubbles"),
            "",
            Some("Draw the timeline as chat bubbles: your messages on the right, everyone else's on the left. Off keeps today's layout."),
            on,
            cx.listener(move |this, _, window, cx| {
                let now = !vm::chat_bubbles();
                vm::set_chat_bubbles(now);
                if let Err(err) = vm::save_chat_bubbles(&this.data_dir, now) {
                    eprintln!("morpheus-desktop: saving the chat bubbles: {err}");
                }
                window.refresh();
                cx.notify();
            }),
        );
        section_with_tip(
            "Chat bubbles",
            "bubbles",
            Some("Messages sit in bubbles, yours on the right and everyone else's on the left."),
            vec![toggle],
            self.hl("bubbles"),
        )
    }

    /// Appearance's Zoom: how big the whole window is drawn (also Ctrl+Plus, Ctrl+Minus, Ctrl+0).
    pub(super) fn zoom_section(&self, cx: &mut Context<Self>) -> impl IntoElement {
        use crate::view_model::ui_zoom as zoom;
        let now = crate::ui_zoom::percent();
        let step = |id: &'static str,
                    label: &'static str,
                    glyph: &'static str,
                    kind: Kind,
                    to: fn(u16) -> u16,
                    cx: &mut Context<Self>| {
            button(id, label, kind, id)
                .child(crate::icons::icon_inherit(glyph, 16.0))
                .child(t(label))
                .on_click(cx.listener(move |this, _, window, cx| {
                    crate::ui_zoom::set(to(crate::ui_zoom::percent()), &this.data_dir, window, cx);
                    cx.notify();
                }))
                .e2e("a", &format!("button zoom-button {id}"))
                .text(t(label))
        };
        let level = div()
            .child(zoom::label(now))
            .e2e("span", "zoom-level")
            .text(zoom::label(now))
            .attr("data-zoom", now.to_string());
        section_with_tip(
            "Zoom",
            "zoom",
            Some("How big everything is drawn: text, spacing, icons and pictures. Ctrl+Plus and Ctrl+Minus step it, Ctrl+0 puts it back to 100%."),
            vec![
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(step("zoom-out", ts("Zoom out"), "minus", Kind::Secondary, zoom::zoom_out, cx))
                    .child(level)
                    .child(step("zoom-in", ts("Zoom in"), "plus", Kind::Secondary, zoom::zoom_in, cx))
                    .child(step("zoom-reset", ts("Reset"), "refresh-cw", Kind::Secondary, |_| zoom::DEFAULT, cx))
                    .into_any_element(),
            ],
            self.hl("zoom"),
        )
    }

    /// Appearance's Transparent setting: a see-through window; only the window and panel
    /// backgrounds let the desktop show, by a slider whose lowest end is where the theme's
    /// text still reads over any backdrop.
    fn glass_section(&self, cx: &mut Context<Self>) -> impl IntoElement {
        use crate::view_model::glass::{self, Glass};
        use std::rc::Rc;
        let support = theme::support();
        let palette = self
            .custom
            .map(crate::view_model::theme::derive)
            .unwrap_or_else(|| crate::view_model::theme::Palette::of(self.theme));
        let current = self.glass;
        let supported = support != glass::Support::None;
        let on = toggle_row_ext(self, cx,
            "glass-toggle",
            "glass-switch",
            ts("Transparent"),
            "",
            None,
            current.on,
            !supported,
            cx.listener(move |this, _, _, cx| {
                // #296: flip local state and paint on this frame first…
                this.glass.on = !this.glass.on;
                cx.notify();
                // …then emit; slow work (window reconfigure, saving, contrast
                // floor) runs after or in the background, never blocking it.
                cx.emit(super::GlassChosen(this.glass));
            }),
        )
        .into_any_element();
        let floor = glass::floor(&palette);
        let drawn = current.opacity_for(&palette);
        let readable = glass::readable_floor(&palette);
        let enabled = current.on && supported;
        let bar: Rc<std::cell::Cell<gpui::Bounds<gpui::Pixels>>> = Rc::default();
        let at = {
            let bar = bar.clone();
            move |x: gpui::Pixels| -> Option<u8> {
                let bounds = bar.get();
                let width = f32::from(bounds.size.width);
                (width > 0.0)
                    .then(|| Glass::opacity_at(f32::from(x - bounds.origin.x) / width, floor))
            }
        };
        let move_at = at.clone();
        let slider = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .w_full()
            .when(!enabled, |d| d.opacity(0.5))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .text_size(px(0.85 * theme::REM))
                    .text_color(rgb(theme::text_muted()))
                    .child(crate::view_model::i18n::t("Opacity"))
                    .child(
                        div()
                            .text_color(rgb(theme::text_faint()))
                            .child(format!("{drawn}%")),
                    ),
            )
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(20.0))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            if this.glass.on
                                && let Some(percent) = at(event.position.x)
                            {
                                this.glass.opacity = percent;
                                cx.emit(super::GlassChosen(this.glass));
                                cx.notify();
                            }
                        }),
                    )
                    .on_mouse_move(
                        cx.listener(move |this, event: &gpui::MouseMoveEvent, _, cx| {
                            if event.pressed_button == Some(MouseButton::Left)
                                && this.glass.on
                                && let Some(percent) = move_at(event.position.x)
                                && percent != this.glass.opacity
                            {
                                this.glass.opacity = percent;
                                cx.emit(super::GlassChosen(this.glass));
                                cx.notify();
                            }
                        }),
                    )
                    .child(
                        canvas(move |bounds, _, _| bar.set(bounds), |_, _, _, _| {})
                            .absolute()
                            .inset_0(),
                    )
                    .child(
                        crate::menu::slider_track(
                            6.0,
                            div()
                                .bg(rgba(theme::bg_selected()))
                                .child(
                                    div()
                                        .h_full()
                                        .w(gpui::relative(Glass::fraction_of(drawn, floor)))
                                        .bg(rgb(theme::accent())),
                                ),
                        )
                        .child(crate::menu::slider_handle(
                            Glass::fraction_of(drawn, floor),
                            3.0,
                        ))
                        .e2e("div", "slider-track"),
                    )
                    .e2e("div", "glass-slider")
                    .attr("data-value", drawn.to_string())
                    .attr("data-min", floor.to_string()),
            );
        let mut body = vec![
            on,
            slider.into_any_element(),
            div().child(muted(support.note(), "muted")).e2e("div", "glass-support").attr(
                "data-support",
                match support {
                    glass::Support::Blur => "blur",
                    glass::Support::Translucent => "translucent",
                    glass::Support::None => "none",
                },
            )
            .into_any_element(),
        ];
        if current.on && supported && drawn < readable {
            body.push(
                muted(
                    "Text can be hard to read over a bright window behind this one at this opacity.",
                    "glass-readable",
                )
                .into_any_element(),
            );
        }
        body.shrink_to_fit();
        section_with_tip(
            ts("Transparent"),
            "glass",
            Some("Makes the window and its panels see-through. Text, icons, buttons, menus and pictures stay solid."),
            body,
            self.hl("glass"),
        )
    }

    /// The look as it is now, as a shareable code.
    fn shared_now(&self) -> crate::view_model::theme_share::SharedTheme {
        crate::view_model::theme_share::SharedTheme {
            theme: self.theme,
            colour: self.custom,
            glass: self.glass,
        }
    }

    /// What was typed or pasted into the import box, read: a preview or the reason not.
    pub(super) fn read_import(&mut self, cx: &mut Context<Self>) {
        let typed = self.import_input.read(cx).value().to_owned();
        self.import = (!typed.trim().is_empty())
            .then(|| crate::view_model::theme_share::SharedTheme::decode(&typed));
        self.share_note = None;
        cx.notify();
    }

    /// Shows `text` (a code from a message) in the import box with its preview.
    pub fn show_theme_code(&mut self, text: &str, cx: &mut Context<Self>) {
        let code = crate::view_model::theme_share::find_in_message(text)
            .map(|t| t.encode())
            .unwrap_or_else(|| text.to_owned());
        self.import_input
            .update(cx, |input, cx| input.set_value(&code, cx));
        self.read_import(cx);
        self.set_colour_open(true, cx);
        self.redraw_inputs(cx);
    }

    fn cancel_import(&mut self, cx: &mut Context<Self>) {
        self.import_input
            .update(cx, |input, cx| input.set_value("", cx));
        self.import = None;
        self.redraw_inputs(cx);
        cx.notify();
    }

    fn apply_import(&mut self, cx: &mut Context<Self>) {
        if let Some(Ok(shared)) = self.import.take() {
            self.import_input
                .update(cx, |input, cx| input.set_value("", cx));
            self.redraw_inputs(cx);
            cx.emit(super::ThemeImported(shared));
            cx.notify();
        }
    }

    fn open_theme_file(&mut self, cx: &mut Context<Self>) {
        // Tests cannot drive the system's file dialog: they name the file.
        #[cfg(feature = "e2e")]
        if let Ok(path) = std::env::var("MORPHEUS_E2E_PICK") {
            self.theme_file_picked(std::path::PathBuf::from(path), cx);
            return;
        }
        let picking = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(ts("Open a theme").into()),
            filters: crate::view_model::room_dialogs::theme_filters(),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picking.await else {
                return;
            };
            if let Some(path) = paths.into_iter().next() {
                this.update(cx, |this, cx| this.theme_file_picked(path, cx))
                    .ok();
            }
        })
        .detach();
    }

    fn theme_file_picked(&mut self, path: std::path::PathBuf, cx: &mut Context<Self>) {
        use crate::view_model::theme_share::{ThemeCodeError, from_file_text};
        // A theme file is a line of text: a huge file is not one.
        let read = match std::fs::metadata(&path) {
            Ok(meta) if meta.len() <= 4096 => std::fs::read_to_string(&path).ok(),
            _ => None,
        };
        let parsed = match read {
            Some(text) => from_file_text(&text),
            None => Err(ThemeCodeError::NotATheme),
        };
        let code = parsed.as_ref().map(|t| t.encode()).unwrap_or_default();
        self.import_input
            .update(cx, |input, cx| input.set_value(&code, cx));
        self.import = Some(parsed);
        // The preview is in the Custom pop-up: it stays open (or opens) to show it.
        self.set_colour_open(true, cx);
        self.share_note = None;
        self.redraw_inputs(cx);
        cx.notify();
    }

    fn save_theme_file(&mut self, cx: &mut Context<Self>) {
        let text = crate::view_model::theme_share::file_text(&self.shared_now());
        let name = format!(
            "my-theme.{}",
            crate::view_model::theme_share::FILE_EXTENSION
        );
        #[cfg(feature = "e2e")]
        if let Ok(path) = std::env::var("MORPHEUS_E2E_SAVE") {
            self.theme_file_saved(std::fs::write(path, text).map_err(|e| e.to_string()), cx);
            return;
        }
        let dir = dirs_home();
        let picking = cx.prompt_for_new_path(&dir, Some(&name));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = picking.await else {
                return;
            };
            let result = std::fs::write(path, text).map_err(|e| e.to_string());
            this.update(cx, |this, cx| this.theme_file_saved(result, cx))
                .ok();
        })
        .detach();
    }

    fn theme_file_saved(&mut self, result: Result<(), String>, cx: &mut Context<Self>) {
        self.share_note = Some(match result {
            Ok(()) => {
                crate::view_model::i18n::t("Saved. Anyone can open it from Settings > Appearance.")
            }
            Err(err) => crate::view_model::i18n::tf(
                "Could not save the file: %{err}",
                &[("err", &err.to_string())],
            ),
        });
        cx.notify();
    }

    /// Appearance's sharing (#490): a Share theme button that copies the theme code to the
    /// clipboard (the shell says so in a toast; the code itself is not shown) and one that
    /// saves it to a file. Pasting or opening a code is under Custom.
    fn share_section(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let buttons = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(10.0))
            .child(
                button("theme-copy", "Share theme", Kind::Secondary, "")
                    .child(icon("share-2", 16.0).text_color(rgb(theme::text())))
                    .child(t("Share theme"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        let code = this.shared_now().encode();
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(code));
                        cx.emit(super::ThemeCodeCopied);
                    }))
                    .e2e("button", "secondary theme-copy")
                    .text(t("Share theme")),
            )
            .child(
                button("theme-save", "Save to file", Kind::Secondary, "")
                    .child(icon("download", 16.0).text_color(rgb(theme::text())))
                    .child(t("Save to file"))
                    .on_click(cx.listener(|this, _, _, cx| this.save_theme_file(cx)))
                    .e2e("button", "secondary theme-save")
                    .text(t("Save to file")),
            );
        let mut children = vec![
            buttons.into_any_element(),
        ];
        if let Some(note) = &self.share_note {
            children.push(muted(note, "muted theme-note").into_any_element());
        }
        section_with_tip(
            "Share a theme",
            "theme-share",
            Some("Copies your theme as a code (the theme, custom colour and glass) to send to a friend in a message or a file; they can paste it under Custom, or choose Apply this theme on the message."),
            children,
            self.hl("theme-share"),
        )
    }

    /// Under Custom: a box to paste a theme code and a button to open a file.
    fn import_block(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let import_row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(10.0))
            .child(div().w(px(180.0)).child(self.import_input.clone()))
            .child(
                button("theme-open", "Open file", Kind::Secondary, "")
                    .child(icon("folder-open", 16.0).text_color(rgb(theme::text())))
                    .child(t("Open file"))
                    .on_click(cx.listener(|this, _, _, cx| this.open_theme_file(cx)))
                    .e2e("button", "secondary theme-open")
                    .text(t("Open file")),
            )
            .e2e("div", "theme-import");
        let mut children = vec![
            import_row.into_any_element(),
        ];
        if let Some(Err(err)) = &self.import {
            children.push(
                note(&err.message(), "theme-import-error", theme::danger()).into_any_element(),
            );
        }
        children
    }

    /// What a pasted code or opened file holds, below the Share buttons: a preview, applied
    /// only on request. (An unreadable one is told in the Custom menu, where it was entered.)
    fn import_preview(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Some(Ok(shared)) = &self.import else {
            return None;
        };
        let p = shared.palette();
        let summary = shared.summary();
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(muted(
                    &crate::view_model::i18n::tf(
                        "Preview: %{summary}. Nothing changes until you apply it.",
                        &[("summary", &summary.to_string())],
                    ),
                    "muted",
                ))
                .child(
                    div()
                        .child(
                            Self::two_halves(p.bg_sidebar, p.bg_chat)
                                .w(px(120.0))
                                .h(px(40.0))
                                .rounded(px(theme::RADIUS_SM))
                                .border_1()
                                .border_color(rgba(theme::edge())),
                        )
                        .e2e("div", "theme-import-preview")
                        .attr("data-bg", format!("{:06x}", p.bg_chat)),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(10.0))
                        .child(
                            button("theme-apply", "Apply", Kind::Primary, "")
                                .child(
                                    icon("check", 16.0).text_color(rgb(theme::on_accent_solid())),
                                )
                                .child(t("Apply"))
                                .on_click(cx.listener(|this, _, _, cx| this.apply_import(cx)))
                                .e2e("button", "primary theme-apply")
                                .text(t("Apply")),
                        )
                        .child(
                            button("theme-cancel", "Cancel", Kind::Secondary, "")
                                .child(t("Cancel"))
                                .on_click(cx.listener(|this, _, _, cx| this.cancel_import(cx)))
                                .e2e("button", "secondary theme-cancel")
                                .text(t("Cancel")),
                        ),
                )
                .into_any_element(),
        )
    }

    /// The Custom item of the theme row (#354, #490): same size as the theme tiles, with a
    /// large palette icon. A button that opens the colour menu; it is never the selected one
    /// (the custom colour in use is its own tile in the row).
    fn custom_tile(&self, cx: &mut Context<Self>) -> AnyElement {
        let swatch = div()
            .flex()
            .items_center()
            .justify_center()
            .w_full()
            .h(px(72.0))
            .rounded(px(theme::RADIUS))
            .bg(theme::fill_elevated())
            .border_1()
            .border_color(rgba(theme::edge()))
            .child(
                div()
                    .id("theme-custom-icon")
                    .child(icon("palette", 40.0).text_color(rgb(theme::text_muted())))
                    .tip(super::colour_field::tip())
                    .e2e("div", "custom-palette-icon")
                    .attr("data-tip", super::colour_field::tip()),
            );
        Self::tile_frame(
            "theme-custom".into(),
            self.colour_open,
            swatch,
            t("Custom").to_string(),
        )
        .on_click(cx.listener(|this, event: &gpui::ClickEvent, _, cx| {
            // The press that closed the menu (outside it, on this tile) is this click's
            // own and must not open it again. Any later click is a fresh one (#359: a
            // 250 ms window swallowed real clicks).
            let closed_by_this = this.colour_closed_at.take().is_some_and(
                |at| matches!(event, gpui::ClickEvent::Mouse(click) if click.up.position == at),
            );
            let open = !this.colour_open && !closed_by_this;
            this.set_colour_open(open, cx);
        }))
        .e2e("button", "theme-option custom colour-field-button")
        .attr("data-theme", "custom")
        .into_any_element()
    }

    /// The colour menu under the row while Custom is open: the hex box, the picker, and the
    /// theme-code entry.
    fn custom_popover(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.colour_open.then(|| {
            let grid = self.colour_grid_view(cx);
            // The picker on the left, the preview of the theme it makes beside it (so the
            // pop-up fits a window), the history under both. The hex box sits behind an
            // "Enter hex" row, then the wheel and its brightness, then the presets (#923).
            let hex_row = div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(
                    div()
                        .flex_none()
                        .text_size(px(0.85 * theme::REM))
                        .text_color(rgb(theme::text_muted()))
                        .child(ts("Enter hex")),
                )
                .child(div().w(px(180.0)).child(self.colour_input.clone()))
                .e2e("div", "colour-hex-row");
            let apply = button("colour-apply", "Apply", Kind::Primary, "")
                .child(icon("check", 16.0).text_color(rgb(theme::on_accent_solid())))
                .child(ts("Apply"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.keep_custom(cx);
                    this.set_colour_open(false, cx);
                }))
                .e2e("button", "colour-apply")
                .text(ts("Apply"));
            let picker = div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .w(px(304.0))
                .flex_none()
                .child(hex_row)
                .child(self.colour_controls(cx))
                .child(grid);
            let side = div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .w(px(280.0))
                .flex_none()
                .children(self.colour_preview())
                .child(muted(
                    ts("Pick a hue and a brightness; the theme follows."),
                    "muted colour-picker-note",
                ))
                .children(self.import_block(cx))
                .children(self.panel_preview(cx));
            // Apply sits with the colours used lately, under the picker: one row, so the
            // pop-up still fits below the theme tiles in a short window.
            let foot = div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .w(px(600.0))
                .child(div().flex_1().min_w_0().child(self.history_list(cx)))
                .child(apply);
            let content = div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .flex()
                        .items_start()
                        .gap(px(16.0))
                        .child(picker)
                        .child(side),
                )
                .child(foot)
                .into_any_element();
            let this = cx.entity().downgrade();
            let closer = this.clone();
            super::colour_field::popover(
                content,
                &self.colour_focus,
                self.colour_pressed_outside.clone(),
                move |_, cx| {
                    this.update(cx, |this, cx| this.set_colour_open(false, cx)).ok();
                },
                move |event, _, cx| {
                    closer
                        .update(cx, |this, cx| {
                            this.colour_closed_at = Some(event.position);
                            this.set_colour_open(false, cx);
                        })
                        .ok();
                },
            )
        })
    }

    /// The picker's grid of colours.
    fn colour_grid_view(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .children(colour_grid().into_iter().map(|row| {
                div()
                    .flex()
                    .gap(px(4.0))
                    .children(row.into_iter().map(|colour| {
                        div()
                            .id(ElementId::from(SharedString::from(format!(
                                "colour-{colour:06x}"
                            ))))
                            .size(px(24.0))
                            .rounded(px(theme::RADIUS_SM))
                            .bg(rgb(colour))
                            .cursor_pointer()
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.pick_colour(colour, cx)),
                            )
                            .e2e("button", "colour-swatch")
                            .attr("data-colour", format!("{colour:06x}"))
                    }))
            }))
            .into_any_element()
    }

    /// The preview inside the Custom panel: an opened or pasted theme code with Apply.
    fn panel_preview(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.import_preview(cx)
    }

    /// Under the colour picker: every recent custom theme, newest first, as a list of swatches.
    /// Picking one applies it.
    fn history_list(&self, cx: &mut Context<Self>) -> AnyElement {
        use crate::view_model::{theme_history::Look, theme_row::recent_customs};
        let items = recent_customs(
            Look {
                theme: self.theme,
                colour: self.custom,
            },
            &self.history,
            false,
        );
        if items.is_empty() {
            return div().into_any_element();
        }
        let swatches = div()
            .id("theme-history")
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(6.0))
            .w_full()
            .min_w_0()
            .max_h(px(104.0))
            .overflow_y_scroll()
            .children(items.into_iter().filter_map(|item| {
                let colour = item.colour?;
                let key = format!("{colour:06x}");
                let p = crate::view_model::theme::derive(colour);
                let look = Look {
                    theme: item.theme,
                    colour: Some(colour),
                };
                Some(
                    div()
                        .id(ElementId::from(SharedString::from(format!(
                            "history-{key}"
                        ))))
                        .flex()
                        .items_center()
                        .justify_center()
                        .p(px(2.0))
                        .rounded(px(theme::RADIUS_SM))
                        .cursor_pointer()
                        .when(item.selected, |d| {
                            d.bg(rgba(theme::bg_selected()))
                                .border_1()
                                .border_color(rgba(theme::edge()))
                        })
                        .hover(|s| s.bg(rgba(theme::bg_hover())))
                        .child(
                            div()
                                .flex()
                                .w(px(48.0))
                                .h(px(24.0))
                                .rounded(px(theme::RADIUS_SM))
                                .overflow_hidden()
                                .child(div().w(relative_36()).h_full().bg(rgb(p.bg_sidebar)))
                                .child(div().flex_1().h_full().bg(rgb(p.bg_chat))),
                        )
                        .on_click(
                            cx.listener(move |_, _, _, cx| cx.emit(super::HistoryRestore(look))),
                        )
                        .e2e(
                            "button",
                            if item.selected {
                                "history-option selected recent-colour"
                            } else {
                                "history-option recent-colour"
                            },
                        )
                        .attr("data-colour", key)
                        .attr("data-base", item.theme.key()),
                )
            }))
            .e2e("div", "theme-history");

        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .w_full()
            .min_w_0()
            .child(
                div()
                    .text_size(px(0.8 * theme::REM))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(theme::text_muted()))
                    .child(t("Recent colours"))
                    .e2e("div", "theme-history-label")
                    .text(t("Recent colours")),
            )
            .child(swatches)
            .into_any_element()
    }
}

/// Where a save dialog opens.
fn dirs_home() -> std::path::PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("."))
}

/// `el` in a box that fades in when it first appears under `key` (a row or block that shows up after the page was drawn, #1029).
fn fade_in_any(key: &'static str, el: AnyElement) -> AnyElement {
    crate::motion::fade_in(div().child(el), key).into_any_element()
}
