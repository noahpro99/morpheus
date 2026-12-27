//! The full emoji picker (`crates/ui/src/components/emoji_picker.rs`),
//! opened by the hover bar's "more" button: a search and a skin tone on top,
//! a tab per category down the left, every emoji in a grid by category,
//! the recently used first. What it lists is `view_model::emoji_picker`.

use crate::view_model::i18n::t;
use crate::view_model::i18n::ts;
use gpui::{
    AnyElement, Context, ElementId, EventEmitter, FocusHandle, FontWeight, IntoElement,
    MouseButton, Pixels, Point, Render, ScrollHandle, SharedString, StyledImage as _, Subscription,
    Window, anchored, deferred, div, img, point, prelude::*, px, relative, rgb, rgba,
};

use morpheus_core::{EmotePack, Session};

use crate::{
    e2e::{E2eExt as _, HandleProbe},
    icons::icon,
    input::{Submit, TextInput},
    theme,
    view_model::emoji_picker::{
        GROUPS, Remembered, TONES, custom_sections, hand, sections, tone_of,
    },
};

/// What the picker tells whoever opened it.
pub enum PickerEvent {
    /// This emoji was chosen.
    Picked(String),
    /// A custom emoji was chosen: its picture's `mxc://` URI (the reaction's key).
    PickedCustom(String),
    Closed,
}

impl EventEmitter<PickerEvent> for EmojiPicker {}

const WIDTH: f32 = 360.0;
const HEIGHT: f32 = 440.0;

pub struct EmojiPicker {
    /// Custom emoji packs in reach, a section each.
    packs: Vec<EmotePack>,
    session: Option<Session>,
    /// Where it was opened (the button's click).
    at: Point<Pixels>,
    search: gpui::Entity<TextInput>,
    remembered: Remembered,
    tones_open: bool,
    scroll: ScrollHandle,
    focus: FocusHandle,
    take_focus: bool,
    _subscription: Subscription,
}

impl EmojiPicker {
    pub fn new(
        at: Point<Pixels>,
        packs: Vec<EmotePack>,
        session: Option<Session>,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| {
            TextInput::new("emoji-search", "Find the perfect emoji", false, "", cx)
                .bare("input", "emoji-search")
        });
        let subscription = cx.subscribe(&search, |this, _, _: &Submit, cx| {
            // Enter picks the first match.
            let query = this.search.read(cx).value().to_owned();
            let tone = tone_of(this.remembered.tone);
            if let Some(first) = sections(&query, tone, &[])
                .into_iter()
                .next()
                .filter(|_| !query.trim().is_empty())
                .and_then(|s| s.cells.into_iter().next())
            {
                this.pick(first, cx);
            }
        });
        // Typing changes what is listed.
        cx.observe(&search, |_, _, cx| cx.notify()).detach();
        Self {
            packs,
            session,
            at,
            search,
            remembered: Remembered::load(&crate::data_dir()),
            tones_open: false,
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
            take_focus: true,
            _subscription: subscription,
        }
    }

    fn pick(&mut self, emoji: String, cx: &mut Context<Self>) {
        self.remembered.note_used(&emoji);
        if let Err(err) = self.remembered.save(&crate::data_dir()) {
            eprintln!("morpheus-desktop: could not save the recent emoji: {err}");
        }
        cx.emit(PickerEvent::Picked(emoji));
    }
}

impl Render for EmojiPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.take_focus) {
            self.search.read(cx).focus(window);
        }
        let query = self.search.read(cx).value().to_owned();
        let searching = !query.trim().is_empty();
        let tone = tone_of(self.remembered.tone);
        let listed = sections(&query, tone, &self.remembered.recent);
        let custom = custom_sections(&self.packs, &query);
        if let Some(session) = self.session.clone() {
            for section in &custom {
                for emote in &section.emotes {
                    crate::custom_emoji::want(&session, &emote.url, cx);
                }
            }
        }

        // The search box and the skin tone.
        let tones = div().relative().child(
            div()
                .id("skin-tone-button")
                .size(px(34.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(theme::RADIUS_SM))
                .text_size(px(1.3 * theme::REM))
                .cursor_pointer()
                .hover(|s| s.bg(rgba(theme::bg_hover())))
                .child(hand(tone))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.tones_open = !this.tones_open;
                    cx.notify();
                }))
                .e2e("button", "skin-tone-button")
                .attr("title", "Skin tone")
                .text(hand(tone)),
        );
        let tone_in = crate::motion::arrives_late("tone-menu", self.tones_open);
        let mut tone_menu = None;
        if self.tones_open {
            tone_menu = Some(
                div()
                    .absolute()
                    .opacity(tone_in)
                    .top(px(48.0))
                    .right(px(10.0))
                    .flex()
                    .flex_col()
                    .p(px(4.0))
                    .rounded(px(theme::RADIUS_SM))
                    .bg(theme::solid_rail())
                    .shadow_lg()
                    .occlude()
                    .children(TONES.into_iter().map(|(stored, name, option)| {
                        let active = option == tone;
                        div()
                            .id(ElementId::from(SharedString::from(format!("tone-{name}"))))
                            .size(px(34.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(theme::RADIUS_SM))
                            .text_size(px(1.3 * theme::REM))
                            .cursor_pointer()
                            .when(active, |d| d.bg(rgba(theme::bg_hover())))
                            .hover(|s| s.bg(rgba(theme::bg_hover())))
                            .child(hand(option))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.remembered.set_tone(stored);
                                this.tones_open = false;
                                if let Err(err) = this.remembered.save(&crate::data_dir()) {
                                    eprintln!(
                                        "morpheus-desktop: could not save the skin tone: {err}"
                                    );
                                }
                                cx.notify();
                            }))
                            .e2e(
                                "button",
                                if active {
                                    "skin-tone-option active"
                                } else {
                                    "skin-tone-option"
                                },
                            )
                            .attr("data-tone", name)
                            .attr("title", name)
                            .text(hand(option))
                    }))
                    .e2e("div", "skin-tone-menu"),
            );
        }
        // Its search glyph is inset evenly (#505).
        const SEARCH_H: f32 = 32.0;
        let top = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .p(px(10.0))
            .border_b_1()
            .border_color(rgba(theme::bg_selected()))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .h(px(SEARCH_H))
                    .px(px(theme::inset_in(SEARCH_H, 16.0)))
                    .rounded(px(theme::RADIUS_SM))
                    .bg(theme::solid_rail())
                    .text_color(rgb(theme::text()))
                    .child(div().flex_1().min_w_0().child(self.search.clone()))
                    .child(
                        div()
                            .size(px(16.0))
                            .flex_none()
                            .child(icon("search", 16.0).text_color(rgb(theme::text_muted())))
                            .e2e("span", "search-glyph"),
                    )
                    .e2e("label", "emoji-search-box")
                    .attr("radius", theme::radius_attr(theme::RADIUS_SM)),
            )
            .child(tones.e2e("div", "skin-tone"));

        // The category tabs (not while searching).
        let mut body = div().flex().flex_1().min_h_0();
        if !searching {
            let mut tabs = div()
                .flex()
                .flex_col()
                .flex_none()
                .items_center()
                .gap(px(2.0))
                .w(px(44.0))
                .py(px(6.0))
                .bg(theme::solid_rail());
            // (title, glyph, the first emoji's picture for a pack's tab)
            let mut entries: Vec<(String, String, Option<String>)> = Vec::new();
            for section in &custom {
                let glyph: String = section.name.chars().take(1).collect();
                entries.push((
                    section.name.clone(),
                    glyph,
                    section.emotes.first().map(|e| e.url.clone()),
                ));
            }
            if !self.remembered.recent.is_empty() {
                entries.push((ts("Recent").into(), "🕘".into(), None));
            }
            entries.extend(
                GROUPS
                    .iter()
                    .map(|(_, name, glyph)| ((*name).into(), (*glyph).into(), None)),
            );
            for (index, (name, glyph, picture)) in entries.into_iter().enumerate() {
                tabs = tabs.child(
                    div()
                        .id(ElementId::from(SharedString::from(format!("tab-{name}"))))
                        .size(px(34.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(theme::RADIUS_SM))
                        .text_size(px(1.15 * theme::REM))
                        .cursor_pointer()
                        .hover(|s| s.bg(rgba(theme::bg_hover())))
                        .map(
                            |tab| match picture.as_deref().and_then(crate::custom_emoji::image) {
                                Some(image) => {
                                    tab.child(img(crate::media::drawn(image)).size(px(24.0)))
                                }
                                None => tab.child(glyph.clone()),
                            },
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.scroll.scroll_to_top_of_item(index);
                            cx.notify();
                        }))
                        .e2e("button", "emoji-tab")
                        .attr("title", name)
                        .text(glyph),
                );
            }
            body = body.child(tabs.e2e("nav", "emoji-tabs"));
        }

        // The grid: each section is one child of the scrolling column.
        let mut grid = div()
            .id("emoji-grid")
            .flex_1()
            .min_w_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .flex()
            .flex_col()
            .px(px(8.0))
            .pb(px(8.0));
        let none_in = crate::motion::arrives_late("emoji-none", listed.is_empty() && custom.is_empty());
        if listed.is_empty() && custom.is_empty() {
            grid = grid.child(
                div()
                    .opacity(none_in)
                    .px(px(8.0))
                    .py(px(24.0))
                    .flex()
                    .justify_center()
                    .text_color(rgb(theme::text_muted()))
                    .child(t("No emoji found"))
                    .e2e("p", "emoji-none muted")
                    .text(t("No emoji found")),
            );
        }
        for section in custom {
            let mut cells = div().flex().flex_wrap();
            for emote in &section.emotes {
                let url = emote.url.clone();
                let name = format!(":{}:", emote.shortcode);
                let picture = crate::custom_emoji::image(&emote.url);
                let loaded = picture.is_some();
                cells = cells.child(
                    div()
                        .id(ElementId::from(SharedString::from(format!(
                            "custom-{}-{}",
                            section.name, emote.shortcode
                        ))))
                        .w(px(37.0))
                        .h(px(37.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(theme::RADIUS_SM))
                        .cursor_pointer()
                        .hover(|s| s.bg(rgba(theme::bg_hover())))
                        .child(match picture {
                            Some(image) => div()
                                .child(img(crate::media::drawn(image)).size(px(28.0)).opacity(crate::motion::arrived(&format!("emote-pic-{url}"))))
                                .e2e("img", "emote")
                                .attr("alt", name.clone())
                                .attr("data-loaded", "true")
                                .into_any_element(),
                            None => div()
                                .size(px(28.0))
                                .rounded(px(4.0))
                                .bg(theme::fill_input())
                                .e2e("span", "emote")
                                .attr("alt", name.clone())
                                .attr("data-loaded", "false")
                                .into_any_element(),
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.emit(PickerEvent::PickedCustom(url.clone()));
                            let _ = this;
                        }))
                        .e2e("button", "emoji-cell custom")
                        .attr("title", name)
                        .attr("data-loaded", loaded.to_string()),
                );
            }
            grid = grid.child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .pt(px(8.0))
                            .pb(px(4.0))
                            .px(px(2.0))
                            .text_size(px(0.72 * theme::REM))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(theme::text_muted()))
                            .child(section.name.to_uppercase())
                            .e2e("h3", "")
                            .text(section.name.clone()),
                    )
                    .child(cells.e2e("div", "emoji-cells"))
                    .e2e("section", "emoji-section")
                    .attr("data-group", section.name),
            );
        }
        for section in listed {
            let mut cells = div().flex().flex_wrap();
            for cell in &section.cells {
                let emoji = cell.clone();
                cells = cells.child(
                    div()
                        .id(ElementId::from(SharedString::from(format!(
                            "{}-{cell}",
                            section.group
                        ))))
                        .w(px(37.0))
                        .h(px(37.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(theme::RADIUS_SM))
                        .text_size(px(1.45 * theme::REM))
                        .cursor_pointer()
                        .hover(|s| s.bg(rgba(theme::bg_hover())))
                        .child(cell.clone())
                        .on_click(cx.listener(move |this, _, _, cx| this.pick(emoji.clone(), cx)))
                        .e2e("button", "emoji-cell")
                        .text(cell.clone()),
                );
            }
            let mut block = div().flex().flex_col();
            if !section.heading.is_empty() {
                block = block.child(
                    div()
                        .pt(px(8.0))
                        .pb(px(4.0))
                        .px(px(2.0))
                        .text_size(px(0.72 * theme::REM))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(theme::text_muted()))
                        .child(section.heading.to_uppercase())
                        .e2e("h3", "")
                        .text(section.heading),
                );
            }
            grid = grid.child(
                block
                    .child(cells.e2e("div", "emoji-cells"))
                    .e2e("section", "emoji-section")
                    .attr("data-group", section.group),
            );
        }
        body = body.child(
            grid.e2e("div", "emoji-grid-scroll")
                .scrollable(std::rc::Rc::new(HandleProbe(self.scroll.clone()))),
        );

        let size = window.viewport_size();
        // Beside the button, to its left, kept inside the window.
        let x = (f32::from(self.at.x) - WIDTH - 8.0)
            .max(8.0)
            .min(f32::from(size.width) - WIDTH - 8.0);
        let y = f32::from(self.at.y)
            .max(8.0)
            .min(f32::from(size.height) - HEIGHT - 8.0);
        let panel = div()
            .id("emoji-picker")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|_, event: &gpui::KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    cx.emit(PickerEvent::Closed);
                }
            }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .occlude()
            .relative()
            .w(px(WIDTH))
            .h(px(HEIGHT))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(theme::RADIUS_LG))
            .bg(theme::solid_sidebar())
            .border_1()
            .border_color(rgba(theme::edge()))
            .shadow_lg()
            .text_color(rgb(theme::text()))
            .line_height(relative(theme::LINE_HEIGHT))
            .child(top)
            .child(body)
            .children(tone_menu);
        let panel = crate::motion::rise_in(panel, "emoji-picker-in")
            .e2e("div", "emoji-picker")
            .attr("role", "dialog")
            .focusable(&self.focus);
        let layer = div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, _, cx| cx.emit(PickerEvent::Closed)),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|_, _, _, cx| cx.emit(PickerEvent::Closed)),
            )
            .child(
                anchored()
                    .position(point(px(x), px(y)))
                    .snap_to_window_with_margin(px(8.0))
                    .child(panel),
            )
            .e2e("div", "emoji-picker-backdrop");
        let element: AnyElement = deferred(layer).with_priority(35).into_any_element();
        element
    }
}
