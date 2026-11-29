//! The offline bar: a slim bar under the title bar while the sync cannot reach the server, saying what happens to what is sent. The state
//! is polled (`Session::sync_state`); the wording and the rule (the sync has to keep failing for a few seconds, #605) are
//! `view_model::offline`, shared with the phone's bar.

use std::time::Duration;

use gpui::{Context, IntoElement, div, prelude::*, px, rgb};
use morpheus_core::Session;

use crate::{
    e2e::E2eExt as _,
    shell::Shell,
    theme,
    view_model::{i18n::t, offline},
};

/// How often the sync state is looked at.
const LOOK: Duration = Duration::from_secs(1);

impl Shell {
    /// Look at the sync state now and then; the bar follows it through the shared rule.
    pub fn start_offline_watch(&mut self, session: &Session, cx: &mut Context<Self>) {
        let session = session.clone();
        cx.spawn(async move |this, cx| {
            let started = std::time::Instant::now();
            let mut watch = offline::Watch::new();
            loop {
                cx.background_executor().timer(LOOK).await;
                let off = watch.sample(&session.sync_state(), started.elapsed().as_millis() as u64);
                let alive = this
                    .update(cx, |this, cx| {
                        if this.offline != off {
                            this.offline = off;
                            cx.notify();
                        }
                    })
                    .is_ok();
                if !alive {
                    break;
                }
            }
        })
        .detach();
    }
}

/// The bar itself.
pub fn bar() -> impl IntoElement {
    let words = t(offline::BAR);
    div()
        .w_full()
        .flex()
        .flex_none()
        .justify_center()
        .py(px(4.0))
        .bg(rgb(theme::bg_elevated()))
        .text_size(px(0.8 * theme::REM))
        .text_color(rgb(theme::text_muted()))
        .child(words.clone())
        .e2e("div", "offline-bar")
        .text(words)
}
