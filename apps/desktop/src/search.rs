//! The room search's results panel (`crates/ui/src/components/search.rs`), in
//! the side column over the member list, opened by Enter in the header's
//! search box (`Shell::search_input`) and closed when the box is cleared.
//! Finds messages this device has loaded; picking one jumps to it in the
//! chat. What it shows for each outcome is in `view_model::search`. Typing
//! `from:` suggests the room's people, and a picked one becomes a `from:`
//! chip.

use gpui::{
    Context, EventEmitter, FontWeight, IntoElement, Render, ScrollHandle, Window, div, prelude::*,
    px, rgb,
};
use morpheus_core::{Member, OwnedRoomId, SearchHit, Session};

use crate::{
    e2e::E2eExt as _,
    media,
    theme,
    view_model::search::{self, Results},
};

/// What the panel asks of the shell.
pub enum SearchEvent {
    /// A result was picked: show this event in the chat.
    Jump(String),
    /// A person was picked after `from:`: put them in the search box.
    PickSender(String),
}

impl EventEmitter<SearchEvent> for SearchPanel {}

pub struct SearchPanel {
    session: Option<Session>,
    room_id: OwnedRoomId,
    /// The query last searched, and what came back (`None` while waiting).
    settled: String,
    outcome: Option<Result<Vec<SearchHit>, String>>,
    /// What the search box holds now, for `from:` chips and suggestions.
    draft: String,
    /// The room's people, fetched when a `from:` is first typed.
    members: Option<Vec<Member>>,
    fetching: bool,
    /// The people suggested after the `from:` being typed.
    suggestions: Vec<Member>,
    scroll: ScrollHandle,
}

impl SearchPanel {
    pub fn new(session: Option<Session>, room_id: OwnedRoomId) -> Self {
        Self {
            session,
            room_id,
            settled: String::new(),
            outcome: None,
            draft: String::new(),
            members: None,
            fetching: false,
            suggestions: Vec::new(),
            scroll: ScrollHandle::new(),
        }
    }

    /// The search box changed: suggest people after a `from:` being typed.
    pub fn draft_changed(&mut self, text: String, cx: &mut Context<Self>) {
        self.draft = text;
        self.refresh_suggestions(cx);
    }

    /// Works out the suggestions for what is typed after `from:`, fetching
    /// the room's people the first time.
    fn refresh_suggestions(&mut self, cx: &mut Context<Self>) {
        if search::from_prefix(&self.draft).is_none() {
            self.suggestions.clear();
            cx.notify();
            return;
        }
        if self.members.is_none()
            && !self.fetching
            && let Some(session) = self.session.clone()
        {
            self.fetching = true;
            let listing = session.members(self.room_id.clone());
            cx.spawn(async move |this, cx| {
                let list = listing.await;
                this.update(cx, |this, cx| {
                    this.fetching = false;
                    match list {
                        Ok(list) => {
                            this.members = Some(list);
                            this.refresh_suggestions(cx);
                        }
                        Err(err) => eprintln!("morpheus-desktop: members for from: search: {err}"),
                    }
                })
                .ok();
            })
            .detach();
        }
        let typed = self.draft.clone();
        let Some(prefix) = search::from_prefix(&typed) else {
            self.suggestions.clear();
            cx.notify();
            return;
        };
        self.suggestions = self
            .members
            .as_deref()
            .map(|members| search::from_suggestions(members, prefix))
            .unwrap_or_default();
        cx.notify();
    }

    /// Searches the room for `text` (the box's, after Enter).
    pub fn run(&mut self, text: String, cx: &mut Context<Self>) {
        self.settled = text.clone();
        self.draft = text.clone();
        self.outcome = None;
        self.refresh_suggestions(cx);
        if !search::is_query(&text) {
            self.outcome = Some(Ok(Vec::new()));
            cx.notify();
            return;
        }
        let Some(session) = self.session.clone() else {
            return;
        };
        let parsed = search::parse(&text);
        let searching = session.search_room(
            self.room_id.clone(),
            parsed.text,
            parsed.senders,
            search::LIMIT,
        );
        cx.spawn(async move |this, cx| {
            let found = searching.await.map_err(|err| err.to_string());
            this.update(cx, |this, cx| {
                // An answer to an older question is dropped.
                if this.settled == text {
                    this.outcome = Some(found);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// The member a `from:` value names, when the room's people are known.
    fn member_for(&self, filter: &str) -> Option<&Member> {
        self.members.as_deref()?.iter().find(|member| {
            morpheus_core::sender_matches(member.user_id.as_str(), &member.name, filter)
        })
    }

    fn avatar(&self, member: Option<&Member>, fallback: &str, size: f32) -> gpui::AnyElement {
        let picture = member
            .and_then(|member| member.avatar.as_ref())
            .and_then(media::shared);
        let name = member.map_or(fallback, |member| member.name.as_str());
        media::avatar(picture, name, size, None).into_any_element()
    }
}

impl Render for SearchPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut panel = div()
            .id("search-panel")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(px(8.0))
            .p(px(12.0))
            .overflow_hidden()
            .line_height(gpui::relative(theme::LINE_HEIGHT))
            .child(
                div()
                    .text_size(px(0.8 * theme::REM))
                    .text_color(rgb(theme::text_muted()))
                    .child(search::NOTE)
                    .e2e("p", "muted search-note")
                    .text(search::NOTE),
            );

        // The `from:` people as chips, with their pictures.
        let parsed = search::parse(&self.draft);
        if !parsed.senders.is_empty() {
            let mut chips = div().flex().flex_wrap().gap(px(6.0));
            for (ix, filter) in parsed.senders.iter().enumerate() {
                let member = self.member_for(filter);
                let name = member.map_or(filter.as_str(), |member| member.name.as_str());
                chips = chips.child(
                    div()
                        .id(("search-from-chip", ix))
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .pl(px(3.0))
                        .pr(px(8.0))
                        .py(px(3.0))
                        .rounded_full()
                        .bg(gpui::rgba(theme::bg_selected()))
                        .text_size(px(0.85 * theme::REM))
                        .child(self.avatar(member, name, 18.0))
                        .child(
                            div()
                                .child(search::from_chip_label(name))
                                .e2e("span", "search-from-chip-name")
                                .text(search::from_chip_label(name)),
                        )
                        .e2e("div", "search-from-chip"),
                );
            }
            panel = panel.child(crate::motion::fade_in(chips, "search-chips-in").e2e("div", "search-from-chips"));
        }

        // People to suggest after `from:`, as they are typed.
        if search::from_prefix(&self.draft).is_some()
            && self.settled != self.draft
            && !self.suggestions.is_empty()
        {
            let mut list = div()
                .id("search-suggestions")
                .flex()
                .flex_col()
                .gap(px(2.0))
                .flex_none()
                .overflow_hidden();
            for (ix, member) in self.suggestions.iter().enumerate() {
                let name = member.name.clone();
                let localpart = member.user_id.localpart().to_owned();
                list = list.child(
                    div()
                        .id(("search-suggestion", ix))
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .px(px(6.0))
                        .py(px(5.0))
                        .rounded(px(theme::RADIUS))
                        .cursor_pointer()
                        .hover(|s| s.bg(gpui::rgba(theme::bg_hover())))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.emit(SearchEvent::PickSender(name.clone()))
                        }))
                        .child(self.avatar(Some(member), &member.name, 22.0))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_size(px(0.9 * theme::REM))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(member.name.clone())
                                        .e2e("span", "search-suggestion-name")
                                        .text(member.name.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(0.75 * theme::REM))
                                        .text_color(rgb(theme::text_muted()))
                                        .child(format!("@{localpart}"))
                                        .e2e("span", "search-suggestion-id")
                                        .text(format!("@{localpart}")),
                                ),
                        )
                        .e2e("div", "search-suggestion"),
                );
            }
            panel = panel.child(crate::motion::fade_in(list, "search-suggestions-in").e2e("div", "search-suggestions"));
        }

        match search::results(&self.settled, self.outcome.as_ref()) {
            Results::Idle => {}
            Results::Error(err) => {
                panel = panel.child(
                    crate::motion::fade_in(
                    div()
                        .text_color(rgb(theme::danger()))
                        .child(err.clone()),
                    "search-error-in",
                    )
                        .e2e("p", "error")
                        .text(err),
                );
            }
            Results::Empty => {
                panel = panel.child(
                    crate::motion::fade_in(
                    div()
                        .text_color(rgb(theme::text_muted()))
                        .child(search::NONE_FOUND),
                    "search-none-in",
                    )
                        .e2e("p", "muted")
                        .text(search::NONE_FOUND),
                );
            }
            Results::Hits(rows) => {
                let mut list = div()
                    .id("search-results")
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll);
                for (ix, row) in rows.into_iter().enumerate() {
                    let id = row.event_id.clone();
                    list = list.child(
                        div()
                            .id(("search-hit", ix))
                            .flex_none()
                            .px(px(10.0))
                            .py(px(8.0))
                            .rounded(px(theme::RADIUS))
                            .bg(theme::solid_chat())
                            .cursor_pointer()
                            .hover(|s| s.bg(gpui::rgba(theme::bg_hover())))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.emit(SearchEvent::Jump(id.clone()))
                            }))
                            .child(
                                div()
                                    .flex()
                                    .items_baseline()
                                    .gap(px(8.0))
                                    .text_size(px(0.8 * theme::REM))
                                    .child(
                                        div()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(crate::streamer::name(&row.sender))
                                            .e2e("span", "search-sender")
                                            .text(crate::streamer::name(&row.sender)),
                                    )
                                    .child(
                                        div()
                                            .text_color(rgb(theme::text_faint()))
                                            .child(row.when.clone())
                                            .e2e("span", "search-time")
                                            .text(row.when.clone()),
                                    )
                                    .e2e("div", "search-meta"),
                            )
                            .child(
                                div()
                                    .mt(px(4.0))
                                    .text_size(px(0.9 * theme::REM))
                                    .text_color(rgb(theme::text_muted()))
                                    .child(row.body.clone())
                                    .e2e("p", "search-body")
                                    .text(row.body.clone()),
                            )
                            .e2e("li", "search-hit"),
                    );
                }
                panel = panel.child(crate::motion::fade_in(list, "search-results-in").e2e("ul", "search-results"));
            }
        }
        panel.e2e("div", "search-panel")
    }
}
