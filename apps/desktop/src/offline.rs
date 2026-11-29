//! The offline bar: a slim bar under the title bar while the sync cannot reach the server, saying what happens to what is sent. The state
//! is polled (`Session::sync_state`); the wording and the rule are `view_model::offline`, shared with the phone's bar.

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
const LOOK: Duration = Duration::from_secs(2);

impl Shell {
    /// Look at the sync state now and then; the bar follows it.
    pub fn start_offline_watch(&mut self, session: &Session, cx: &mut Context<Self>) {
        let session = session.clone();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(LOOK).await;
                let off = offline::is_offline(&session.sync_state());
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
