//! Patch notes (#172): the running version's GitHub release notes, fetched
//! once in the background, shown in Settings > Help & Feedback, and on the
//! first launch after an update in a "What's new" popup (once).

use crate::view_model::i18n::t;
use crate::view_model::i18n::ts;
use std::{rc::Rc, sync::Mutex};

use gpui::{
    AnyElement, Context, IntoElement, MouseButton, Window, deferred, div, prelude::*, px, relative,
    rgb, rgba,
};
use morpheus_core::Session;

use crate::{
    dialogs::dialog_button,
    e2e::E2eExt as _,
    message::{Base, LinkHandler, blocks_el},
    shell::{Shell, open_external},
    theme,
    view_model::{
        about::VERSION,
        release_notes as vm,
        rich::{self, Block},
    },
};

enum State {
    Loading,
    Ready {
        blocks: Vec<Block>,
        url: Option<String>,
    },
    Failed,
}

static NOTES: Mutex<State> = Mutex::new(State::Loading);

/// The person asked for What's new (Help button, palette): show it even while the notes load or when they failed.
static ASKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn ask() {
    ASKED.store(true, std::sync::atomic::Ordering::Relaxed);
}

fn page() -> String {
    let url = match NOTES.lock().as_deref() {
        Ok(State::Ready { url: Some(url), .. }) => Some(url.clone()),
        _ => None,
    };
    url.unwrap_or_else(|| vm::release_page(VERSION))
}

fn links() -> LinkHandler {
    Rc::new(|url: &str, cx: &mut gpui::App| open_external(url, cx))
}

/// The notes (or what stands in for them) as an element.
fn notes_element(key: &str) -> AnyElement {
    let base = Base {
        color: theme::text(),
        italic: false,
    };
    let muted = |text: &str| {
        let text = t(text);
        div()
            .text_color(rgb(theme::text_muted()))
            .child(text.clone())
            .e2e("p", "muted")
            .text(text)
            .into_any_element()
    };
    match NOTES.lock().as_deref() {
        Ok(State::Ready { blocks, .. }) => blocks_el(blocks, key, base, &links())
            .e2e("div", "rich")
            .text(rich::text_of(blocks))
            .into_any_element(),
        Ok(State::Failed) => muted(vm::UNAVAILABLE),
        _ => muted("Loading the patch notes…"),
    }
}

pub fn release_page() -> String {
    page()
}

impl Shell {
    /// Fetch this version's notes in the background; after an update, show
    /// them once. A first install only records the version.
    pub fn start_patch_notes(&mut self, session: &Session, cx: &mut Context<Self>) {
        let dir = crate::data_dir();
        let seen = vm::seen(&dir);
        if seen.is_none() {
            let _ = vm::mark_seen(&dir, VERSION);
        }
        let due = vm::popup_due(seen.as_deref(), VERSION);
        let fetching = session.release_notes(VERSION);
        cx.spawn(async move |this, cx| {
            let found = fetching.await;
            let ready = match found {
                Ok(notes) => {
                    let blocks = vm::blocks(&notes.body);
                    if let Ok(mut state) = NOTES.lock() {
                        *state = State::Ready {
                            blocks,
                            url: notes.url,
                        };
                    }
                    true
                }
                Err(err) => {
                    eprintln!("morpheus-desktop: patch notes: {err}");
                    if let Ok(mut state) = NOTES.lock() {
                        *state = State::Failed;
                    }
                    false
                }
            };
            this.update(cx, |this, cx| {
                if ready && due {
                    this.whats_new = true;
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn dismiss_whats_new(&mut self, cx: &mut Context<Self>) {
        if !self.whats_new {
            return;
        }
        self.whats_new = false;
        ASKED.store(false, std::sync::atomic::Ordering::Relaxed);
        if let Err(err) = vm::mark_seen(&crate::data_dir(), VERSION) {
            eprintln!("morpheus-desktop: saving the shown version: {err}");
        }
        cx.notify();
    }

    /// The "What's new in X" popup, while it is due.
    pub fn whats_new_popup(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.whats_new {
            return None;
        }
        let asked = ASKED.load(std::sync::atomic::Ordering::Relaxed);
        let text = match NOTES.lock().as_deref() {
            Ok(State::Ready { blocks, .. }) => rich::text_of(blocks),
            Ok(State::Failed) if asked => t(vm::UNAVAILABLE),
            _ if asked => t("Loading the patch notes…"),
            _ => return None,
        };
        let title = vm::popup_title(VERSION);
        let more = dialog_button("whats-new-more", ts("View release on GitHub"), false)
            .text_color(rgb(theme::text()))
            .on_click(cx.listener(|_, _, _, cx| open_external(&page(), cx)))
            .e2e("button", "secondary whats-new-more")
            .text(t("View release on GitHub"))
            .into_any_element();
        let close_btn = dialog_button("whats-new-close", ts("Close"), true)
            .on_click(cx.listener(|this, _, _, cx| this.dismiss_whats_new(cx)))
            .e2e("button", "primary whats-new-close")
            .text(t("Close"))
            .into_any_element();
        let header = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(20.0))
            .py(px(16.0))
            .border_b_1()
            .border_color(theme::fill_elevated())
            .child(
                div()
                    .flex_1()
                    .text_size(px(1.1 * theme::REM))
                    .font_weight(gpui::FontWeight::BOLD)
                    .child(title.clone())
                    .e2e("h2", "")
                    .text(title),
            )
            .e2e("header", "whats-new-header");
        let body = div()
            .id("whats-new-scroll")
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .p(px(20.0))
            .child(notes_element("whats-new"))
            .e2e("div", "whats-new-body")
            .text(text)
            .into_any_element();
        let actions_row = div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .px(px(20.0))
            .py(px(16.0))
            .border_t_1()
            .border_color(theme::fill_elevated())
            .child(more)
            .child(div().flex_1())
            .child(close_btn)
            .e2e("div", "whats-new-actions");
        let panel = div()
            .id("whats-new-panel")
            .flex()
            .flex_col()
            .w(relative(0.7))
            .max_w(px(800.0))
            .h(relative(0.8))
            .max_h(px(760.0))
            .overflow_hidden()
            .rounded(px(theme::RADIUS_XL))
            .bg(theme::solid_chat())
            .relative()
            .shadow_lg()
            .text_color(rgb(theme::text()))
            .line_height(relative(theme::LINE_HEIGHT))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(header)
            .child(body)
            .child(actions_row)
            .child(crate::dialogs::modal_close(
                cx.listener(|this, _, _, cx| this.dismiss_whats_new(cx)),
            ))
            .e2e("div", "whats-new-modal")
            .attr("radius", theme::radius_attr(theme::RADIUS_XL));
        let overlay_el = div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x0000008c))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.dismiss_whats_new(cx)),
            )
            .child(panel)
            .e2e("div", "overlay whats-new-overlay")
            .into_any_element();
        Some(deferred(overlay_el).with_priority(20).into_any_element())
    }
}
