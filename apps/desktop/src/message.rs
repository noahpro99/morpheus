//! One timeline row drawn: a message (its header and avatar, reply quote,
//! body, reactions), a system line, a day divider, the NEW divider, the
//! start of the room and placeholders. Classes and attributes are the
//! Dioxus app's (`crates/ui/src/components/timeline.rs`) so tests find them.

use crate::view_model::i18n::t;
use crate::view_model::i18n::ts;
use std::{cell::Cell, ops::Range, rc::Rc, sync::Arc};

use gpui::{
    AnyElement, App, Bounds, DispatchPhase, Div, Element, ElementId, FontStyle, FontWeight,
    GlobalElementId, Hsla, Image, InspectorElementId, InteractiveText, LayoutId, MouseButton,
    MouseMoveEvent, ObjectFit, Pixels, Point, SharedString, Stateful, StrikethroughStyle,
    StyledImage as _, StyledText, TextRun, UnderlineStyle, Window, div, font, img, prelude::*, px,
    relative, rgb, rgba,
};
use morpheus_core::{
    GalleryItem, GalleryItemKind, Message, MessageKind, Reaction, Shield, StateKind, ThreadSummary,
};

use crate::hover_underline::underline_on_hover;
use crate::{
    e2e::{self, E2eExt as _},
    icons::icon,
    media::avatar,
    theme,
    view_model::format::{
        clock_time, day_label, full_time, human_duration, human_size, message_time, now_ms,
    },
    view_model::keys::{
        KeyAccess, LOCKED_HINT, LOCKED_TEXT, Undecryptable, WAITING_HINT, undecryptable,
    },
    view_model::rich::{self, Block, Para},
    view_model::rows::{MessageRow, Row},
};

/// What a click on a link does (the timeline hands it on).
pub type LinkHandler = Rc<dyn Fn(&str, &mut App)>;

/// The text colour and slant a block's runs start from.
#[derive(Clone, Copy)]
pub struct Base {
    pub color: u32,
    pub italic: bool,
}

/// Pictures the row needs, if fetched yet.
#[derive(Default)]
pub struct Pictures {
    pub avatar: Option<Arc<Image>>,
    /// A box in place of the message's text (it is being edited).
    pub editor: std::cell::RefCell<Option<AnyElement>>,
    /// The sender has a picture that is still on its way: a skeleton circle
    /// holds its place, not their letter on the accent colour.
    pub avatar_waiting: bool,
    /// An image message's picture, or a video's thumbnail.
    pub media: Option<Arc<Image>>,
    /// A gallery's pictures or video thumbnails, by item (missing until fetched).
    pub gallery: Vec<Option<Arc<Image>>>,
    /// Whether this device can read encrypted history: a message it cannot
    /// decrypt is a locked row or a loading shimmer by it.
    pub keys: KeyAccess,
    /// Your nickname for the sender, shown over their name.
    pub nickname: Option<String>,
    /// Jumped to from a search result: glowing for a moment.
    pub highlight: bool,
    /// Its right-click menu is open: stays highlighted (`data-menu-open`).
    pub menu_open: bool,
    /// Vim mode's selection is on it (`vim-selected`).
    pub selected: bool,
    /// Its sender's picture is held down: a pixel lower.
    pub avatar_pressed: bool,
    /// A date divider sits right above: it keeps the space, the header adds none.
    pub after_divider: bool,
    /// A video message's player (the timeline keeps one per message).
    pub video: Option<gpui::AnyView>,
    /// The link preview card under the message, when it has one.
    pub preview: Option<PreviewCard>,
    /// The account and room the row is in: where a spoiler stays uncovered.
    pub spoiler_scope: Option<SpoilerScope>,
}

/// A link's card and its picture, if fetched yet.
#[derive(Clone)]
pub struct PreviewCard {
    pub preview: morpheus_core::UrlPreview,
    pub image: Option<Arc<Image>>,
}

/// A file's download, as its card shows it.
#[derive(Clone, Debug, PartialEq)]
pub enum Download {
    Downloading,
    Saved(String),
    Failed(String),
}

fn rem(n: f32) -> gpui::Pixels {
    px(n * theme::REM)
}

fn hsla(color: u32) -> Hsla {
    rgb(color).into()
}

/// `0xRRGGBBAA` as a colour.
pub(crate) fn hsla_alpha(color: u32) -> Hsla {
    rgba(color).into()
}

/// The text runs of a paragraph: its spans over `base`.
pub fn runs(para: &Para, base: Base) -> Vec<TextRun> {
    runs_hovering(para, base, None)
}

/// `runs`, with the text in `hover` (a link under the pointer) underlined.
fn runs_hovering(para: &Para, base: Base, hover: Option<&Range<usize>>) -> Vec<TextRun> {
    let len = para.text.len();
    let mut edges = vec![0, len];
    for span in &para.spans {
        edges.push(span.range.start.min(len));
        edges.push(span.range.end.min(len));
    }
    edges.sort_unstable();
    edges.dedup();
    edges
        .windows(2)
        .map(|w| {
            let mut style = rich::Style::default();
            for span in para
                .spans
                .iter()
                .filter(|s| s.range.start <= w[0] && w[1] <= s.range.end)
            {
                let s = &span.style;
                style.bold |= s.bold;
                style.italic |= s.italic;
                style.underline |= s.underline;
                style.strike |= s.strike;
                style.code |= s.code;
                style.faint |= s.faint;
                style.mention |= s.mention;
                style.spoiler |= s.spoiler;
                if s.link.is_some() {
                    style.link = s.link.clone();
                }
            }
            let is_spoiler = style.spoiler;
            let is_hovered = hover.is_some_and(|h| h.start <= w[0] && w[1] <= h.end);
            let color = if is_spoiler && !is_hovered {
                theme::bg_elevated()
            } else if style.mention {
                theme::accent()
            } else if style.link.is_some() {
                theme::link()
            } else if style.faint {
                theme::text_faint()
            } else {
                base.color
            };
            let mut f = font(if style.code { theme::MONO } else { "Inter" });
            if style.bold {
                f.weight = FontWeight::BOLD;
            }
            if style.italic || base.italic {
                f.style = FontStyle::Italic;
            }
            TextRun {
                len: w[1] - w[0],
                font: f,
                color: hsla(color),
                background_color: if is_spoiler {
                    Some(hsla(if is_hovered {
                        theme::bg_hover()
                    } else {
                        theme::bg_elevated()
                    }))
                } else if style.code {
                    Some(hsla(theme::bg_input()))
                } else {
                    None
                },
                underline: (style.underline
                    || hover.is_some_and(|h| h.start <= w[0] && w[1] <= h.end))
                .then(|| UnderlineStyle {
                    thickness: px(1.0),
                    color: Some(hsla(color)),
                    wavy: false,
                }),
                strikethrough: style.strike.then(|| StrikethroughStyle {
                    thickness: px(1.0),
                    color: Some(hsla(color)),
                }),
            }
        })
        .collect()
}

/// One paragraph as text; with links, clickable ones, the one under the
/// pointer underlined (gpui shapes text before it knows where the pointer
/// is, so the hover is tracked here and the runs restyled).
fn para_el(
    para: &Para,
    key: &str,
    scope: Option<&str>,
    base: Base,
    links: &LinkHandler,
) -> AnyElement {
    if !para.emotes().is_empty() {
        return emote_para_el(para, key, base, links);
    }
    let has_edited = para
        .spans
        .last()
        .is_some_and(|s| s.style.faint && s.range.end == para.text.len())
        && (para.text.ends_with(" (edited)") || para.text.ends_with("(edited)"));

    if has_edited {
        let cut = if para.text.ends_with(" (edited)") {
            para.text.len() - " (edited)".len()
        } else {
            para.text.len() - "(edited)".len()
        };
        let trimmed_spans: Vec<rich::Span> = para
            .spans
            .iter()
            .filter(|s| s.range.start < cut)
            .map(|s| rich::Span {
                range: s.range.start..s.range.end.min(cut),
                style: s.style.clone(),
            })
            .collect();
        let trimmed_para = Para {
            text: para.text[..cut].to_owned(),
            spans: trimmed_spans,
        };
        let inline = !trimmed_para.text.is_empty();
        let label = SharedString::from("(edited)");
        let styled = StyledText::new(label.clone());
        let selected = scope.is_some_and(crate::selection::edited_selected);
        let edited_content = match scope {
            Some(scope) if inline => {
                crate::selection::SelectableText::inline(scope, &label, styled).into_any_element()
            }
            Some(scope) => {
                crate::selection::SelectableText::new(scope, &label, styled).into_any_element()
            }
            None => styled.into_any_element(),
        };
        let edited_tag = div()
            .flex_none()
            .relative()
            .top(px(-theme::baseline_lift(1.0, 0.75)))
            .text_size(rem(0.75))
            .text_color(rgb(theme::text_faint()))
            .child(edited_content)
            .e2e("span", "edited")
            .attr("data-selected", if selected { "true" } else { "false" })
            .attr(
                "data-bg",
                if selected {
                    format!("{:08x}", crate::selection::highlight_tint())
                } else {
                    String::new()
                },
            )
            .text("(edited)");

        if trimmed_para.text.is_empty() {
            return edited_tag.into_any_element();
        }
        let main_el = para_el(&trimmed_para, key, scope, base, links);
        return div()
            .flex()
            .flex_wrap()
            .items_baseline()
            .gap(px(4.0))
            .child(main_el)
            .child(edited_tag)
            .into_any_element();
    }
    let found = para.links();
    if found.is_empty() {
        let source = SharedString::from(para.text.clone());
        let text = StyledText::new(source.clone()).with_runs(runs(para, base));
        return match scope {
            Some(scope) => {
                crate::selection::SelectableText::new(scope, &source, text).into_any_element()
            }
            None => text.into_any_element(),
        };
    }
    let part = scope
        .map(|scope| crate::selection::Part::new(scope, &SharedString::from(para.text.clone())));
    let para = para.clone();
    let links = links.clone();
    let key = key.to_owned();
    LinkText {
        part,
        id: ElementId::NamedInteger(SharedString::from(key.clone()), 1),
        build: Box::new(move |hovered, cell| {
            let found = para.links();
            let pills: Vec<(Range<usize>, bool)> = found
                .iter()
                .enumerate()
                .filter(|(_, (_, url))| rich::is_pill(url))
                .map(|(n, (r, _))| (r.clone(), hovered == Some(n)))
                .collect();
            let styled =
                StyledText::new(SharedString::from(para.text.clone())).with_runs(runs_hovering(
                    &para,
                    base,
                    hovered.and_then(|n| found.get(n)).map(|(r, _)| r),
                ));
            let layout = styled.layout().clone();
            let ranges: Vec<Range<usize>> = found.iter().map(|(r, _)| r.clone()).collect();
            let urls: Vec<Arc<str>> = found.iter().map(|(_, u)| u.clone()).collect();
            let tags = found
                .iter()
                .map(|(r, u)| {
                    let pill = rich::is_pill(u).then(|| {
                        let on = hovered == found.iter().position(|(rr, _)| rr == r);
                        (pill_tint(on), theme::accent())
                    });
                    (r.clone(), u.to_string(), pill)
                })
                .collect();
            let on_link = links.clone();
            let under = ranges.clone();
            let interactive = InteractiveText::new(
                ElementId::NamedInteger(SharedString::from(key.clone()), 0),
                styled,
            )
            .on_click(ranges, move |ix, _, cx| on_link(&urls[ix], cx))
            .on_hover(move |at, _, _, _| {
                cell.set(at.and_then(|at| under.iter().position(|r| r.contains(&at))));
            });
            Built {
                el: e2e::text_links(interactive, &layout, tags, hovered).into_any_element(),
                layout,
                pills,
            }
        }),
    }
    .into_any_element()
}

/// How tall a custom emoji is drawn beside text, and when it is all there
/// is in a paragraph (a few of them alone): bigger.
const EMOTE_PX: f32 = 22.0;
const EMOTE_JUMBO_PX: f32 = 44.0;

/// A paragraph with custom emoji in it: gpui's text cannot hold a picture,
/// so it is laid out as a row that wraps, of words (each a piece of the
/// paragraph, links and all) and the pictures between them.
fn emote_para_el(para: &Para, key: &str, base: Base, links: &LinkHandler) -> AnyElement {
    let emotes = para.emotes();
    let alone = para
        .text
        .char_indices()
        .all(|(at, c)| c.is_whitespace() || emotes.iter().any(|(r, _)| r.contains(&at)))
        && emotes.len() <= 12;
    let size = if alone { EMOTE_JUMBO_PX } else { EMOTE_PX };
    let mut row = div().flex().flex_wrap().items_center().min_w_0();
    let mut part = 0usize;
    let mut cut = 0usize;
    let mut pieces: Vec<(Range<usize>, Option<Arc<str>>)> = Vec::new();
    for (range, url) in &emotes {
        if cut < range.start {
            pieces.push((cut..range.start, None));
        }
        pieces.push((range.clone(), Some(url.clone())));
        cut = range.end;
    }
    if cut < para.text.len() {
        pieces.push((cut..para.text.len(), None));
    }
    for (range, emote) in pieces {
        if let Some(url) = emote {
            let name = para.text[range.clone()].to_owned();
            let loaded = crate::custom_emoji::image(&url);
            let item = match loaded {
                Some(image) => div()
                    .flex_none()
                    .mx(px(1.0))
                    .child(img(crate::media::drawn(image)).size(px(size)).opacity(crate::motion::arrived(&format!("emote-pic-{url}"))))
                    .e2e("img", "emote")
                    .attr("alt", name.clone())
                    .attr("title", name)
                    .attr("data-loaded", "true"),
                None => div()
                    .flex_none()
                    .text_color(rgb(theme::text_faint()))
                    .child(name.clone())
                    .e2e("span", "emote placeholder")
                    .attr("alt", name.clone())
                    .attr("data-loaded", "false")
                    .text(name),
            };
            row = row.child(item);
            continue;
        }
        // Words, each with the space after it; a line break is a full-width
        // nothing that ends the line.
        let text = &para.text[range.clone()];
        let mut start = 0usize;
        let bytes = text.as_bytes();
        while start < text.len() {
            let mut end = start;
            while end < text.len() && !bytes[end].is_ascii_whitespace() {
                end += 1;
            }
            while end < text.len() && bytes[end] == b' ' {
                end += 1;
            }
            if end == start {
                // A line break (or other white space) on its own.
                end = start + 1;
                if bytes[start] == b'\n' {
                    row = row.child(div().w_full().h(px(0.0)));
                    start = end;
                    continue;
                }
            }
            let (from, to) = (range.start + start, range.start + end);
            let word = Para {
                text: para.text[from..to].trim_end_matches('\n').to_owned(),
                spans: para
                    .spans
                    .iter()
                    .filter(|s| s.style.emote.is_none() && s.range.start < to && from < s.range.end)
                    .map(|s| rich::Span {
                        range: s.range.start.max(from) - from..s.range.end.min(to) - from,
                        style: s.style.clone(),
                    })
                    .collect(),
            };
            let trailing_break = para.text[from..to].ends_with('\n');
            if !word.text.is_empty() {
                part += 1;
                row = row.child(div().flex_none().child(para_el(
                    &word,
                    &format!("{key}~{part}"),
                    None,
                    base,
                    links,
                )));
            }
            if trailing_break {
                row = row.child(div().w_full().h(px(0.0)));
            }
            start = end;
        }
    }
    row.into_any_element()
}

/// The paragraph's text and links, rebuilt every frame from the link under
/// the pointer (kept here, in the element's state).
struct LinkText {
    part: Option<crate::selection::Part>,
    id: ElementId,
    build: Box<dyn Fn(Option<usize>, Rc<Cell<Option<usize>>>) -> Built>,
}

/// A paragraph built for a frame: the element, and where its pills go.
struct Built {
    el: AnyElement,
    layout: gpui::TextLayout,
    /// Each pill's byte range, and whether the pointer is on it.
    pills: Vec<(Range<usize>, bool)>,
}

/// A pill's background: the accent at about 30%, stronger under the pointer.
fn pill_tint(hovered: bool) -> u32 {
    theme::alpha(theme::accent(), if hovered { 0x73 } else { 0x4d })
}

impl IntoElement for LinkText {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

type Hovered = Rc<Cell<Option<usize>>>;

fn hovered_state(id: Option<&GlobalElementId>, window: &mut Window) -> Hovered {
    window.with_optional_element_state::<Hovered, _>(id, |state, _| {
        let cell = state.flatten().unwrap_or_default();
        (cell.clone(), Some(cell))
    })
}

impl Element for LinkText {
    type RequestLayoutState = Built;
    type PrepaintState = Hovered;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Built) {
        let cell = hovered_state(id, window);
        let mut built = (self.build)(cell.get(), cell);
        let layout = built.el.request_layout(window, cx);
        (layout, built)
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        inner: &mut Built,
        window: &mut Window,
        cx: &mut App,
    ) -> Hovered {
        inner.el.prepaint(window, cx);
        if let Some(part) = &mut self.part {
            part.prepaint(bounds, window);
        }
        hovered_state(id, window)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        inner: &mut Built,
        cell: &mut Hovered,
        window: &mut Window,
        cx: &mut App,
    ) {
        // The pills' rounded tints go under the text.
        let line = inner.layout.line_height();
        for (range, hovered) in &inner.pills {
            let (Some(start), Some(end)) = (
                inner.layout.position_for_index(range.start),
                inner.layout.position_for_index(range.end),
            ) else {
                continue;
            };
            let pad = px(2.0);
            let mut quad = |left: Pixels, right: Pixels, top: Pixels| {
                window.paint_quad(
                    gpui::fill(
                        Bounds::new(
                            gpui::point(left - pad, top),
                            gpui::size(right - left + pad * 2.0, line),
                        ),
                        hsla_alpha(pill_tint(*hovered)),
                    )
                    .corner_radii(px(4.0)),
                );
            };
            if (end.y - start.y).abs() < px(1.0) {
                quad(start.x, end.x, start.y);
            } else {
                quad(start.x, bounds.right(), start.y);
                quad(bounds.left(), end.x, end.y);
            }
        }
        if let Some(part) = &mut self.part {
            part.paint(&inner.layout, window);
        }
        inner.el.paint(window, cx);
        // The inner text sees only moves over itself: leaving it clears the link.
        let cell = cell.clone();
        let view = window.current_view();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
            if phase == DispatchPhase::Bubble
                && cell.get().is_some()
                && !bounds.contains(&event.position)
            {
                cell.set(None);
                cx.notify(view);
            }
        });
    }
}

/// Blocks of formatted text: paragraphs, code blocks, quotes, lists, rules.
pub fn blocks_el(blocks: &[Block], key: &str, base: Base, links: &LinkHandler) -> Div {
    blocks_in(blocks, key, key, base, links)
}

/// [`blocks_el`] inside the selection scope `scope` (the whole message, nested blocks and all).
fn blocks_in(blocks: &[Block], key: &str, scope: &str, base: Base, links: &LinkHandler) -> Div {
    let mut column = div().flex().flex_col().gap(px(4.0)).min_w_0();
    for (i, block) in blocks.iter().enumerate() {
        let key = format!("{key}.{i}");
        column = column.child(match block {
            Block::Para(para) => para_el(para, &key, Some(scope), base, links),
            Block::Pre(code) => div()
                .px(px(12.0))
                .py(px(8.0))
                .my(px(4.0))
                .rounded(px(theme::RADIUS_SM))
                .bg(theme::fill_input())
                .font_family(theme::MONO)
                .text_size(rem(0.85))
                .text_color(rgb(base.color))
                .child(crate::selection::SelectableText::new(
                    scope,
                    &SharedString::from(code.clone()),
                    StyledText::new(SharedString::from(code.clone())),
                ))
                .into_any_element(),
            Block::Quote(inner) => div()
                .my(px(4.0))
                .pl(px(12.0))
                .border_l(px(3.0))
                .border_color(theme::fill_elevated())
                .child(blocks_in(
                    inner,
                    &key,
                    scope,
                    Base {
                        color: theme::text_muted(),
                        ..base
                    },
                    links,
                ))
                .into_any_element(),
            Block::List {
                ordered,
                start,
                items,
            } => div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .my(px(4.0))
                .pl(px(8.0))
                .children(items.iter().enumerate().map(|(n, item)| {
                    let marker = if *ordered {
                        format!("{}.", *start as usize + n)
                    } else {
                        "•".to_owned()
                    };
                    div()
                        .flex()
                        .gap(px(6.0))
                        .child(div().flex_none().min_w(px(16.0)).child(marker))
                        .child(div().flex_1().min_w_0().child(blocks_in(
                            item,
                            &format!("{key}.{n}"),
                            scope,
                            base,
                            links,
                        )))
                }))
                .into_any_element(),
            Block::Rule => div()
                .h(px(1.0))
                .my(px(6.0))
                .bg(theme::fill_elevated())
                .into_any_element(),
        });
    }
    column
}

/// The size an image of `width` x `height` is drawn at: its own, fitted
/// into 420 x 360 (`.image`), else a default box.
pub fn image_size(width: Option<u32>, height: Option<u32>) -> (f32, f32) {
    crate::view_model::no_jump::image_size(width, height)
}

fn shimmer_bar(width: f32, key: &str) -> impl IntoElement {
    div()
        .h(px(14.0))
        .my(px(5.0))
        .w(relative(width / 100.0))
        .rounded(px(7.0))
        .bg(theme::fill_elevated())
        .id(ElementId::from(SharedString::from(key.to_owned())))
        .e2e("div", "skeleton-bar")
}

/// Placeholder rows: message-shaped, grey, for a room still loading and for
/// the history above the oldest message.
fn skeleton(older: bool) -> AnyElement {
    const LINES: [(f32, f32); 6] = [
        (45.0, 70.0),
        (30.0, 0.0),
        (60.0, 40.0),
        (25.0, 55.0),
        (50.0, 0.0),
        (35.0, 65.0),
    ];
    let rows = LINES.iter().enumerate().map(|(index, (first, second))| {
        let mut lines = div()
            .flex_1()
            .min_w_0()
            .child(shimmer_bar(*first, &format!("sk{older}{index}a")));
        if *second > 0.0 {
            lines = lines.child(shimmer_bar(*second, &format!("sk{older}{index}b")));
        }
        div()
            .pt(px(12.0))
            .child(
                div()
                    .flex()
                    .gap(px(12.0))
                    .px(px(16.0))
                    .py(px(2.0))
                    .child(
                        div()
                            .size(px(40.0))
                            .mt(px(2.0))
                            .flex_none()
                            .rounded_full()
                            .bg(theme::fill_elevated())
                            .e2e("div", "avatar skeleton"),
                    )
                    .child(lines.e2e("div", "message-main"))
                    .e2e("div", "message with-header skeleton-row"),
            )
            .into_any_element()
    });
    // As wide as the list: a list item is laid out at its content's width,
    // which for these (lines of a share of the width) is none at all.
    let column = div().w_full().flex().flex_col().children(rows);
    if older {
        column.e2e("div", "older-skeleton").into_any_element()
    } else {
        column.into_any_element()
    }
}

fn reactions_el(
    reactions: &[Reaction],
    unique_id: &str,
    actions: Option<&ActionHandler>,
) -> impl IntoElement {
    // A first reaction under a row that was drawn without any fades in (#1029); the row itself only gets taller.
    let fade = crate::motion::arrives_late(&format!("reactions-{unique_id}"), true);
    let unique_id = unique_id.to_owned();
    let actions = actions.cloned();
    div()
        .flex()
        .flex_wrap()
        .gap(px(4.0))
        .mt(px(4.0))
        .children(reactions.iter().map(|reaction| {
            let key = reaction.key.clone();
            let (actions, unique_id) = (actions.clone(), unique_id.clone());
            let mut chip = div()
                .id(ElementId::from(SharedString::from(format!(
                    "reaction-{unique_id}-{key}"
                ))))
                .flex()
                .items_center()
                .gap(px(4.0))
                .px(px(8.0))
                .py(px(2.0))
                .rounded(px(10.0))
                .border_1()
                .text_size(rem(0.85))
                .cursor_pointer()
                .when_some(actions, |chip, actions| {
                    chip.on_click(move |_, window, cx| {
                        actions(RowAction::Toggle(key.clone()), &unique_id, window, cx)
                    })
                });
            chip = if reaction.mine {
                chip.border_color(rgb(theme::accent()))
                    .bg(rgba(theme::accent_tint()))
                    .text_color(rgb(theme::text()))
            } else {
                chip.border_color(gpui::transparent_black())
                    .bg(theme::fill_elevated())
                    .text_color(rgb(theme::text_muted()))
            };
            let count = reaction.count.to_string();
            // A custom emoji (keyed by its picture's URI): the picture.
            let key_el = if reaction.key.starts_with("mxc://") {
                match crate::custom_emoji::image(&reaction.key) {
                    Some(image) => div()
                        .child(img(crate::media::drawn(image)).size(rem(1.3)).opacity(crate::motion::arrived(&format!("reaction-pic-{}", reaction.key))))
                        .e2e("span", "reaction-key emote")
                        .attr("data-loaded", "true")
                        .into_any_element(),
                    None => div()
                        .size(rem(1.3))
                        .rounded(px(4.0))
                        .bg(theme::fill_input())
                        .e2e("span", "reaction-key emote")
                        .attr("data-loaded", "false")
                        .into_any_element(),
                }
            } else {
                div()
                    .child(reaction.key.clone())
                    .e2e("span", "reaction-key")
                    .text(reaction.key.clone())
                    .into_any_element()
            };
            chip.child(key_el)
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(count.clone())
                        .e2e("span", "reaction-count")
                        .text(count),
                )
                .e2e(
                    "button",
                    if reaction.mine {
                        "reaction mine"
                    } else {
                        "reaction"
                    },
                )
        }))
        .opacity(fade)
        .e2e("div", "reactions")
}

fn thread_chip(
    thread: &ThreadSummary,
    unique_id: &str,
    actions: Option<&ActionHandler>,
) -> impl IntoElement {
    let count = crate::view_model::threads::chip_count(thread);
    let mut named = thread.clone();
    named.latest_sender_name = named
        .latest_sender_name
        .map(|name| crate::streamer::name(&name));
    /// The thread icon is inset evenly from the chip's left end (#505).
    const THREAD_CHIP_H: f32 = 26.0;
    let mut chip = div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .mt(px(6.0))
        .h(px(THREAD_CHIP_H))
        .pl(px(theme::inset_in(THREAD_CHIP_H, 14.0)))
        .pr(px(10.0))
        .rounded(px(theme::RADIUS_SM))
        .bg(theme::fill_elevated())
        .text_color(rgb(theme::text_muted()))
        .text_size(rem(0.82))
        .cursor_pointer()
        .child(
            div()
                .text_color(rgb(theme::text_muted()))
                .child(icon("messages-square", 14.0))
                .e2e("span", "thread-chip-icon"),
        )
        .child(
            div()
                .text_color(rgb(theme::accent()))
                .font_weight(FontWeight::SEMIBOLD)
                .child(count.clone())
                .e2e("span", "thread-chip-count")
                .text(count),
        );
    if let Some(text) = crate::view_model::threads::chip_latest(&named) {
        chip = chip.child(
            div()
                .max_w(px(160.0))
                .truncate()
                .child(text.clone())
                .e2e("span", "thread-chip-latest")
                .text(text),
        );
    }
    let mut chip = chip
        .id(ElementId::from(SharedString::from(format!(
            "thread-chip-{unique_id}"
        ))))
        .hover(|s| s.bg(rgba(theme::bg_hover())).text_color(rgb(theme::text())));
    if let Some(actions) = actions {
        let (actions, unique_id) = (actions.clone(), unique_id.to_owned());
        chip =
            chip.on_click(move |_, window, cx| actions(RowAction::Thread, &unique_id, window, cx));
    }
    chip.w_auto()
        .e2e("button", "thread-chip")
        .attr("radius", theme::radius_attr(theme::RADIUS_SM))
}

fn reply_quote(reply: &morpheus_core::ReplyPreview, unique_id: &str) -> impl IntoElement {
    // A quote that comes after its message (the echo has none, the server's event does) fades in.
    let alpha = crate::motion::arrives_late(&format!("reply-quote-{unique_id}"), true);
    let name = reply
        .sender_name
        .clone()
        .map(|n| crate::streamer::name(&n))
        .unwrap_or_else(|| "…".into());
    let mut quote = div()
        .flex()
        .min_w_0()
        .gap(px(6.0))
        .mb(px(2.0))
        .pl(px(8.0))
        .border_l(px(2.0))
        .border_color(rgb(theme::text_faint()))
        .text_size(rem(0.8))
        .text_color(rgb(theme::text_muted()))
        .overflow_hidden()
        .child(div().flex_none().child("↩").e2e("span", "").text("↩"))
        .child(
            div()
                .flex_none()
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(theme::text()))
                .child(name.clone())
                .e2e("b", "")
                .text(name),
        );
    quote = match &reply.summary {
        Some(summary) => {
            let styled = StyledText::new(summary.clone());
            let layout = styled.layout().clone();
            quote.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .line_clamp(2)
                    .text_ellipsis()
                    .child(e2e::rendered_text(styled, &layout))
                    .e2e("span", "")
                    .text(summary.clone()),
            )
        }
        None => quote.child(
            div()
                .w(px(120.0))
                .h(px(10.0))
                .mt(px(3.0))
                .rounded(px(5.0))
                .bg(theme::fill_elevated())
                .e2e("span", "skeleton skeleton-inline"),
        ),
    };
    quote
        .cursor_pointer()
        .opacity(alpha)
        .e2e("div", "reply-quote")
        .attr("title", reply.event_id.to_string())
}

/// What a card's Download button does: ask the timeline for this message's file.
fn start_download(actions: Option<&ActionHandler>, key: &str) -> Option<(ActionHandler, String)> {
    actions.cloned().map(|actions| (actions, key.to_owned()))
}

/// A file or audio card: icon, name, size, and its Download button.
fn attachment_card(
    glyph: &str,
    audio: bool,
    name: &str,
    meta: &str,
    download: Option<&Download>,
    start: Option<(ActionHandler, String)>,
) -> impl IntoElement {
    let mut info = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(
            div()
                .truncate()
                .child(name.to_owned())
                .e2e("span", "attachment-name")
                .attr("title", name)
                .text(name),
        );
    if !meta.is_empty() {
        info = info.child(
            div()
                .text_size(rem(0.8))
                .text_color(rgb(theme::text_muted()))
                .child(meta.to_owned())
                .e2e("span", "attachment-size muted")
                .text(meta),
        );
    }
    let status = |text: String, error: bool, title: Option<String>| {
        // The status takes the Download button's place with a fade; an error's red eases in (#1029).
        let mut tagged = crate::motion::fade_in(
            div()
                .flex_none()
                .max_w(px(160.0))
                .truncate()
                .text_size(rem(0.8))
                .text_color(crate::motion::eased_colour(
                    &format!("download-status-{name}"),
                    error,
                    rgb(theme::text_muted()),
                    rgb(theme::danger()),
                ))
                .child(text.clone()),
            SharedString::from(format!("download-status-in-{name}")),
        )
            .e2e(
                "span",
                if error {
                    "attachment-status error"
                } else {
                    "attachment-status muted"
                },
            )
            .text(text);
        if let Some(title) = title {
            tagged = tagged.attr("title", title);
        }
        tagged.into_any_element()
    };
    let action = match download {
        None => div()
            .id(SharedString::from(format!("download-{name}")))
            .flex_none()
            .px(px(12.0))
            .py(px(6.0))
            .rounded(px(theme::RADIUS_SM))
            .bg(theme::fill_input())
            .text_size(rem(0.85))
            .text_color(rgb(theme::text_muted()))
            .cursor_pointer()
            .child(t("Download"))
            .when_some(start, |d, (actions, key)| {
                d.on_click(move |_, window, cx| actions(RowAction::Download, &key, window, cx))
            })
            .e2e("button", "ghost attachment-download")
            .text(t("Download"))
            .into_any_element(),
        Some(Download::Downloading) => status("Downloading…".into(), false, None),
        Some(Download::Saved(path)) => status(
            crate::view_model::i18n::tf("Saved to %{path}", &[("path", &path.to_string())]),
            false,
            Some(path.clone()),
        ),
        Some(Download::Failed(message)) => status(message.clone(), true, None),
    };
    div()
        .flex()
        .items_center()
        .gap(px(10.0))
        .mt(px(4.0))
        .px(px(12.0))
        .py(px(10.0))
        .max_w(px(360.0))
        .rounded(px(theme::RADIUS))
        .bg(theme::fill_elevated())
        .child(
            div()
                .flex_none()
                .text_size(rem(1.4))
                .child(glyph.to_owned())
                .e2e("span", "attachment-icon")
                .text(glyph),
        )
        .child(info.e2e("div", "attachment-info"))
        .child(action)
        .e2e(
            "div",
            if audio {
                "attachment-card audio"
            } else {
                "attachment-card"
            },
        )
}

static BLURS: std::sync::Mutex<Option<std::collections::HashMap<String, Option<Arc<Image>>>>> =
    std::sync::Mutex::new(None);

/// Drops the blurred stand-ins (a room's pictures were locked away; they are
/// made again from the hash when wanted).
/// How many blurred stand-ins are held (for the memory report).
pub fn blur_count() -> usize {
    BLURS.lock().map_or(0, |blurs| {
        blurs.as_ref().map_or(0, std::collections::HashMap::len)
    })
}

pub fn forget_blurs() {
    if let Ok(mut blurs) = BLURS.lock() {
        *blurs = None;
    }
}

/// A blurred stand-in for a picture, drawn from its BlurHash (decoded once
/// per hash): shown behind the picture, and alone until it has loaded.
fn blur_image(hash: &str) -> Option<Arc<Image>> {
    use std::collections::HashMap;
    let mut cache = BLURS.lock().ok()?;
    cache
        .get_or_insert_with(HashMap::new)
        .entry(hash.to_owned())
        .or_insert_with(|| {
            use base64::Engine as _;
            let url = morpheus_core::blur_placeholder(hash)?;
            let data = url.strip_prefix("data:image/png;base64,")?;
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(data)
                .ok()?;
            Some(Arc::new(Image::from_bytes(gpui::ImageFormat::Png, bytes)))
        })
        .clone()
}

/// An empty box `w` x `h` wide and tall when there is room, and that shape,
/// scaled down, when there is less: a picture's box, whose height follows its
/// width. (Percentage widths with an aspect ratio are measured differently
/// for a row's height than for drawing it, which left a gap under a shrunk
/// picture; a measured box answers both the same.)
pub(crate) struct Shape {
    pub w: f32,
    pub h: f32,
}

impl IntoElement for Shape {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl gpui::Element for Shape {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&gpui::GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        _cx: &mut App,
    ) -> (gpui::LayoutId, ()) {
        let (w, h) = (self.w, self.h);
        let id = window.request_measured_layout(
            gpui::Style::default(),
            move |known, available, _, _| {
                let width = match (known.width, available.width) {
                    (Some(width), _) => width,
                    (None, gpui::AvailableSpace::Definite(room)) => px(w).min(room),
                    (None, gpui::AvailableSpace::MaxContent) => px(w),
                    (None, gpui::AvailableSpace::MinContent) => px(0.0),
                };
                let height = known.height.unwrap_or(width * (h / w));
                gpui::size(width, height)
            },
        );
        (id, ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&gpui::GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        _bounds: gpui::Bounds<Pixels>,
        _state: &mut (),
        _window: &mut Window,
        _cx: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        _id: Option<&gpui::GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        _bounds: gpui::Bounds<Pixels>,
        _state: &mut (),
        _prepaint: &mut (),
        _window: &mut Window,
        _cx: &mut App,
    ) {
    }
}

/// Spoiler pictures uncovered this session (the shared state, per account and room).
static REVEALS: std::sync::Mutex<crate::view_model::spoilers::SpoilerReveals> =
    std::sync::Mutex::new(crate::view_model::spoilers::SpoilerReveals::new());

/// Whose room a row is in: the account and the room, for the reveal state.
pub type SpoilerScope = (String, String);

fn spoiler_revealed(scope: &SpoilerScope, key: &str) -> bool {
    REVEALS
        .lock()
        .is_ok_and(|reveals| reveals.is_revealed(&scope.0, &scope.1, key))
}

fn reveal_spoiler(scope: &SpoilerScope, key: &str) {
    if let Ok(mut reveals) = REVEALS.lock() {
        reveals.reveal(&scope.0, &scope.1, key);
    }
}

fn image_el(
    body: &str,
    width: Option<u32>,
    height: Option<u32>,
    blurhash: Option<&str>,
    picture: Option<Arc<Image>>,
    open: Option<(ActionHandler, String)>,
    scope: SpoilerScope,
) -> AnyElement {
    let (w, h) = image_size(width, height);
    let blur = blurhash.and_then(blur_image);
    let noted = blur.is_some();
    let base = div()
        .id(SharedString::from(format!("image-{body}")))
        .relative()
        .mt(px(4.0))
        .min_w_0()
        .rounded(px(theme::RADIUS))
        .overflow_hidden()
        .bg(theme::fill_input())
        .child(Shape { w, h })
        .children(blur.map(|blur| {
            img(crate::media::drawn(blur))
                .absolute()
                .size_full()
                .rounded(px(theme::RADIUS))
                .object_fit(ObjectFit::Fill)
        }));
    let is_spoiler = crate::view_model::spoilers::is_spoiler_name(body);
    // A spoiler picture is covered until clicked: that click uncovers it (#670), the next opens it.
    let spoiler_key = open
        .as_ref()
        .map_or_else(|| body.to_owned(), |(_, key)| key.clone());
    let covered = is_spoiler && !spoiler_revealed(&scope, &spoiler_key);
    let mut element = match picture {
        Some(image) => {
            let fade = crate::motion::arrived(&format!("pic-{spoiler_key}"));
            let mut el = base
                .cursor_pointer()
                .when_some(open, |el, (actions, key)| {
                    el.on_click(move |_, window, cx| {
                        if is_spoiler && !spoiler_revealed(&scope, &key) {
                            reveal_spoiler(&scope, &key);
                            window.refresh();
                            return;
                        }
                        actions(RowAction::OpenImage, &key, window, cx)
                    })
                })
                .child(
                    img(crate::media::drawn(image))
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .rounded(px(theme::RADIUS))
                        .object_fit(ObjectFit::Contain)
                        .opacity(fade),
                );
            if covered {
                el = el.child(
                    div()
                        .id(SharedString::from(format!("spoiler-overlay-{body}")))
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(rgba(theme::alpha(theme::OVER_VIDEO, 0xa6)))
                        .rounded(px(theme::RADIUS))
                        .child(
                            div()
                                .px(px(14.0))
                                .py(px(6.0))
                                .rounded(px(theme::RADIUS_LG))
                                .bg(rgba(theme::alpha(theme::OVER_VIDEO, 0xdd)))
                                .border_1()
                                .border_color(rgba(theme::alpha(theme::on(theme::OVER_VIDEO), 0x33)))
                                .text_color(rgb(theme::on(theme::OVER_VIDEO)))
                                .font_weight(FontWeight::BOLD)
                                .text_size(rem(0.85))
                                .child(t("SPOILER"))
                                .e2e("span", "spoiler-badge"),
                        ),
                );
            }
            el.e2e("img", if is_spoiler { "image spoiler" } else { "image" })
                .attr("data-fit", "contain")
                .attr("alt", body)
                .attr("title", body)
        }
        None => base
            .text_color(rgb(theme::text_faint()))
            .text_size(rem(0.85))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(body.to_owned()),
            )
            .e2e(
                "div",
                if is_spoiler {
                    "image placeholder spoiler"
                } else {
                    "image placeholder"
                },
            )
            .attr("alt", body)
            .text(body),
    };
    if noted {
        element = element.attr("data-blur", "1");
    }
    div().flex().child(element).into_any_element()
}

/// An MSC4274 gallery (#905): one message of many pictures/clips, in the
/// grid `view_model::gallery` decides. Every tile is drawn at its grid size
/// from the first frame (a picture arriving fills it, nothing moves), and a
/// click opens the viewer on its item.
fn gallery_el(
    items: &[GalleryItem],
    pictures: &[Option<Arc<Image>>],
    key: &str,
    body_width: f32,
    bubble: Option<(u32, u32)>,
    actions: Option<&ActionHandler>,
    scope: &SpoilerScope,
) -> AnyElement {
    // A bubble is 75% of the body at most, with its padding.
    let available = if bubble.is_some() {
        (body_width * 0.75 - 24.0).clamp(80.0, crate::view_model::gallery::MAX_WIDTH)
    } else {
        body_width.clamp(80.0, crate::view_model::gallery::MAX_WIDTH)
    };
    let sizes: Vec<(Option<u32>, Option<u32>)> =
        items.iter().map(|item| (item.width, item.height)).collect();
    let grid = crate::view_model::gallery::grid(available, &sizes);
    let mut tiles = Vec::with_capacity(grid.tiles.len());
    for tile in &grid.tiles {
        let Some(item) = items.get(tile.index) else {
            continue;
        };
        let picture = pictures.get(tile.index).cloned().flatten();
        let is_spoiler = crate::view_model::spoilers::is_spoiler_name(&item.body);
        let spoiler_key = format!("{key}#{}", tile.index);
        let covered = is_spoiler && !spoiler_revealed(scope, &spoiler_key);
        let more = tile.more;
        let mut el = div()
            .id(SharedString::from(format!("gallery-{key}-{}", tile.index)))
            .absolute()
            .left(px(tile.x))
            .top(px(tile.y))
            .w(px(tile.w))
            .h(px(tile.h))
            .min_w_0()
            .rounded(px(theme::RADIUS))
            .overflow_hidden()
            .bg(theme::fill_input())
            .child(Shape {
                w: tile.w,
                h: tile.h,
            });
        if let Some(picture) = picture {
            el = el.child(
                img(crate::media::drawn(picture))
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .object_fit(ObjectFit::Cover)
                    .opacity(crate::motion::arrived(&format!("gallery-{key}-{}", tile.index)))
                    .e2e("img", "gallery-image")
                    .attr("alt", item.body.clone())
                    .attr("title", item.body.clone()),
            );
        } else if let Some(blur) = item.blurhash.as_deref().and_then(blur_image) {
            el = el.child(
                img(crate::media::drawn(blur))
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .object_fit(ObjectFit::Fill),
            );
        }
        match item.kind {
            GalleryItemKind::Video => {
                el = el.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            div()
                                .size(px(34.0))
                                .rounded_full()
                                .bg(rgba(0x000000a6))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_color(rgb(theme::OVERLAY_TEXT))
                                .child("▶")
                                .e2e("span", "gallery-play"),
                        ),
                );
            }
            GalleryItemKind::Audio | GalleryItemKind::File => {
                let glyph = if item.kind == GalleryItemKind::Audio {
                    "🎵"
                } else {
                    "📎"
                };
                el = el.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(px(4.0))
                        .p(px(6.0))
                        .text_size(rem(0.75))
                        .text_color(rgb(theme::text_muted()))
                        .child(div().text_size(rem(1.2)).child(glyph))
                        .child(
                            div()
                                .max_w_full()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(item.body.clone())
                                .e2e("span", "gallery-name")
                                .text(item.body.clone()),
                        ),
                );
            }
            GalleryItemKind::Image if more.is_none() => {
                el = el.cursor_pointer();
            }
            GalleryItemKind::Image => {}
        }
        if let Some(more) = more {
            el = el.child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(rgba(0x000000a6))
                    .text_size(rem(1.2))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(theme::OVERLAY_TEXT))
                    .child(format!("+{more}"))
                    .e2e("span", "gallery-more")
                    .text(format!("+{more}")),
            );
        }
        if covered {
            el = el.child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(rgba(theme::alpha(theme::OVER_VIDEO, 0xa6)))
                    .rounded(px(theme::RADIUS))
                    .child(
                        div()
                            .px(px(10.0))
                            .py(px(4.0))
                            .rounded(px(theme::RADIUS_LG))
                            .bg(rgba(theme::alpha(theme::OVER_VIDEO, 0xdd)))
                            .text_color(rgb(theme::on(theme::OVER_VIDEO)))
                            .font_weight(FontWeight::BOLD)
                            .text_size(rem(0.75))
                            .child(t("SPOILER"))
                            .e2e("span", "spoiler-badge"),
                    ),
            );
        }
        if let (Some(actions), false) = (actions, covered) {
            let actions = actions.clone();
            let key = key.to_owned();
            let scope = scope.clone();
            let spoiler_key = spoiler_key.clone();
            let index = tile.index;
            let kind = item.kind;
            el = el.cursor_pointer().on_click(move |_, window, cx| {
                if is_spoiler && !spoiler_revealed(&scope, &spoiler_key) {
                    reveal_spoiler(&scope, &spoiler_key);
                    window.refresh();
                    return;
                }
                match kind {
                    GalleryItemKind::Video => {
                        actions(RowAction::PlayGalleryVideo(index), &key, window, cx)
                    }
                    GalleryItemKind::Image => {
                        actions(RowAction::OpenGalleryItem(index), &key, window, cx)
                    }
                    GalleryItemKind::Audio | GalleryItemKind::File => {
                        actions(RowAction::Download, &key, window, cx)
                    }
                }
            });
        }
        tiles.push(
            el.e2e("div", "gallery-tile")
                .attr("data-index", format!("{}", tile.index))
                .attr("data-w", format!("{:.0}", tile.w))
                .attr("data-h", format!("{:.0}", tile.h))
                .attr("data-item-w", item.width.map_or_else(String::new, |w| w.to_string()))
                .attr("data-item-h", item.height.map_or_else(String::new, |h| h.to_string())),
        );
    }
    let mut gallery = div()
        .id(SharedString::from(format!("gallery-{key}")))
        .relative()
        .w(px(grid.w))
        .h(px(grid.h))
        .flex_none()
        .mt(px(4.0))
        .children(tiles)
        .e2e("div", "gallery");
    if !items.is_empty() {
        gallery = gallery.attr("data-count", format!("{}", items.len()));
    }
    gallery.into_any_element()
}

fn video_el(
    body: &str,
    width: Option<u32>,
    height: Option<u32>,
    duration: Option<std::time::Duration>,
    thumbnail: Option<Arc<Image>>,
) -> AnyElement {
    let (w, h) = image_size(width, height);
    let mut card = div()
        .relative()
        .mt(px(4.0))
        .min_w_0()
        .rounded(px(theme::RADIUS))
        .overflow_hidden()
        .bg(theme::fill_input())
        .child(Shape { w, h });
    card = match thumbnail {
        Some(image) => card.child(
            img(crate::media::covering(&image, w, h))
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .rounded(px(theme::RADIUS))
                .object_fit(ObjectFit::Fill)
                .opacity(crate::motion::arrived(&format!("video-thumb-{body}")))
                .e2e("img", "video-thumb")
                .attr("alt", body)
                .attr("title", body),
        ),
        None => card.child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .text_color(rgb(theme::text_faint()))
                .text_size(rem(0.85))
                .child(body.to_owned())
                .e2e("div", "image placeholder")
                .text(body),
        ),
    };
    let mut overlay = div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgba(0x00000040))
        .child(
            div()
                .size(px(48.0))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba(theme::alpha(theme::bg_sidebar(), 0xbf)))
                .text_size(rem(1.2))
                .cursor_pointer()
                .child("▶")
                .e2e("button", "play-button")
                .attr("title", "Play")
                .text("▶"),
        );
    if let Some(duration) = duration {
        let label = human_duration(duration);
        overlay = overlay.child(
            div()
                .absolute()
                .bottom(px(8.0))
                .right(px(10.0))
                .px(px(6.0))
                .py(px(2.0))
                .rounded(px(4.0))
                .bg(rgba(0x00000099))
                .text_size(rem(0.75))
                .child(label.clone())
                .e2e("span", "video-duration")
                .text(label),
        );
    }
    div()
        .flex()
        .child(
            card.child(overlay.e2e("div", "video-overlay"))
                .e2e("div", "video-card"),
        )
        .into_any_element()
}

/// The body of a message, by what it is.
fn msg_shield(shield: &Shield) -> impl IntoElement {
    // It fades in when it shows up and its colour eases from grey to red (#1029).
    crate::motion::fade_in(
        div()
            .flex_none()
            .text_color(crate::motion::eased_colour(
                &format!("shield-{}", shield.reason),
                shield.red,
                rgb(theme::text_faint()),
                rgb(theme::danger()),
            ))
            .child(icon("shield", theme::SHIELD_SIZE)),
        gpui::SharedString::from(format!("shield-in-{}", shield.reason)),
    )
        .e2e(
            "span",
            if shield.red {
                "msg-shield red"
            } else {
                "msg-shield grey"
            },
        )
        .attr("title", shield.reason.clone())
        .attr("aria-label", shield.reason.clone())
}

/// The x (from the message's left edge) of the centre of its shield, when the row draws one: in the header after the
/// sender's name and the time, or at the left of a grouped row's gutter (#869).
pub fn shield_centre_x(
    row: &MessageRow,
    show_header: bool,
    nickname: Option<&str>,
    window: &Window,
) -> Option<f32> {
    row.message.shield.as_ref()?;
    if !show_header {
        return Some(theme::MESSAGE_PAD_X + theme::SHIELD_SIZE / 2.0);
    }
    let name = crate::streamer::name(nickname.unwrap_or(&row.message.sender_name));
    Some(
        theme::MESSAGE_PAD_X
            + theme::AVATAR_SIZE
            + theme::AVATAR_GAP
            + text_width(window, &name, theme::REM, FontWeight::SEMIBOLD)
            + 8.0
            + text_width(window, &when(row), theme::REM * 0.75, FontWeight::NORMAL)
            + theme::INLINE_GAP
            + theme::SHIELD_SIZE / 2.0,
    )
}

/// The width of one line of the app's text, shaped the way the header draws its sender name and time. A text element's
/// width is its shaped line rounded up to the pixel (gpui `elements/text.rs`), so one measured here is rounded up too.
fn text_width(window: &Window, text: &str, size: f32, weight: FontWeight) -> f32 {
    let mut f = font("Inter");
    f.weight = weight;
    let run = TextRun {
        len: text.len(),
        font: f,
        color: hsla(theme::text()),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    f32::from(
        window
            .text_system()
            .shape_line(SharedString::from(text.to_owned()), px(size), &[run], None)
            .width,
    )
    .ceil()
}

fn body_el(
    row: &MessageRow,
    key: &str,
    pics: &Pictures,
    download: Option<&Download>,
    links: &LinkHandler,
    actions: Option<&ActionHandler>,
    bubble: Option<(u32, u32)>,
    body_width: f32,
) -> AnyElement {
    // In a bubble the text takes the bubble's on-colour (the M3 container's
    // foreground), never the chat surface's.
    let on = bubble.map_or_else(theme::text, |(_, on)| on);
    let muted = bubble.map_or_else(theme::text_muted, |(fill, _)| {
        crate::view_model::theme::readable_on(theme::text_muted(), fill)
    });
    let (class, base, rich_html) = match &row.message.kind {
        MessageKind::Text { html, .. } => (
            "body",
            Base {
                color: on,
                italic: false,
            },
            html.is_some(),
        ),
        MessageKind::Notice { html, .. } => (
            "body notice",
            Base {
                color: muted,
                italic: false,
            },
            html.is_some(),
        ),
        MessageKind::Emote { html, .. } => (
            "body emote",
            Base {
                color: on,
                italic: true,
            },
            html.is_some(),
        ),
        MessageKind::Image {
            body,
            width,
            height,
            blurhash,
            ..
        } => {
            let open = actions.cloned().map(|actions| (actions, key.to_owned()));
            return image_el(
                body,
                *width,
                *height,
                blurhash.as_deref(),
                pics.media.clone(),
                open,
                pics.spoiler_scope.clone().unwrap_or_default(),
            );
        }
        MessageKind::Gallery {
            caption, items, ..
        } => {
            let gallery = gallery_el(
                items,
                &pics.gallery,
                key,
                body_width,
                bubble,
                actions,
                &pics.spoiler_scope.clone().unwrap_or_default(),
            );
            return div()
                .flex()
                .flex_col()
                .items_start()
                .min_w_0()
                .child(gallery)
                .when(!caption.is_empty(), |d| {
                    d.child(
                        div()
                            .mt(px(4.0))
                            .max_w(px(body_width.clamp(80.0, 420.0)))
                            .text_size(rem(1.0))
                            .text_color(rgb(on))
                            .child(caption.clone())
                            .e2e("div", "gallery-caption")
                            .text(caption.clone()),
                    )
                })
                .into_any_element();
        }
        MessageKind::File { body, size, .. } => {
            let meta = size.map(human_size).unwrap_or_default();
            return attachment_card(
                "📎",
                false,
                body,
                &meta,
                download,
                start_download(actions, key),
            )
            .into_any_element();
        }
        MessageKind::Audio {
            body,
            size,
            duration,
            ..
        } => {
            let meta = [duration.map(human_duration), size.map(human_size)]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · ");
            return attachment_card(
                "🎵",
                true,
                body,
                &meta,
                download,
                start_download(actions, key),
            )
            .into_any_element();
        }
        MessageKind::Video {
            body,
            width,
            height,
            duration,
            ..
        } => {
            if let Some(player) = &pics.video {
                return div().flex().child(player.clone()).into_any_element();
            }
            return video_el(body, *width, *height, *duration, pics.media.clone());
        }
        MessageKind::Redacted => {
            return muted_body(ts("Message deleted"), muted);
        }
        // On a device that can read encrypted history, keys usually arrive
        // shortly: a loading shimmer. On one that cannot, they never will
        // until the user acts, so say so instead of looking like loading.
        MessageKind::UnableToDecrypt => match undecryptable(pics.keys) {
            Undecryptable::Locked => {
                return div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .italic()
                    .text_color(rgb(muted))
                    .child(icon("lock", 14.0).text_color(rgb(muted)))
                    .child(LOCKED_TEXT)
                    .e2e("p", "body muted undecrypted locked")
                    .attr("title", LOCKED_HINT)
                    .text(LOCKED_TEXT)
                    .into_any_element();
            }
            Undecryptable::Waiting => {
                return div()
                    .w(relative(0.55))
                    .max_w(px(420.0))
                    .min_w(px(120.0))
                    .h(px(14.0))
                    .my(px(5.0))
                    .rounded(px(7.0))
                    .bg(if bubble.is_some() {
                        rgba(theme::alpha(muted, 0x33))
                    } else {
                        theme::fill_elevated()
                    })
                    .e2e("div", "body skeleton skeleton-line undecrypted")
                    .attr("title", WAITING_HINT)
                    .attr("aria-label", "Encrypted message, waiting for keys")
                    .into_any_element();
            }
        },
        MessageKind::State(text) => {
            return muted_body(
                &crate::streamer::state_line(text, row.message.state_who.as_deref()),
                muted,
            );
        }
        MessageKind::Unsupported(what) => {
            return muted_body(
                &crate::view_model::i18n::tf(
                    "Unsupported: %{what}",
                    &[("what", &what.to_string())],
                ),
                muted,
            );
        }
        MessageKind::ProfileChange | MessageKind::CallPlumbing => return div().into_any_element(),
    };
    let blocks = crate::streamer::pills(&row.blocks);
    let text = rich::text_of(&blocks);
    let body = blocks_el(&blocks, key, base, links).e2e(
        if rich_html { "div" } else { "p" },
        &format!("{class}{}", if rich_html { " rich" } else { "" }),
    );
    // A very long message is drawn collapsed, with a bar that opens it full
    // screen (#104); where nothing can be opened (the thread panel) it is whole.
    match (actions, crate::view_model::long_message::collapse(&blocks)) {
        (Some(actions), Some(collapse)) => {
            collapsed_el(body.text(text), collapse.shown, key, actions)
        }
        _ => body.text(text).into_any_element(),
    }
}

/// Whether `trailing` px of receipt faces fit after the last line of this message's text at `width` px, without
/// covering it. `None` when the message has no text body (its faces stay in the corner over no text).
/// The last line is shaped at `width - indent`, exactly as the body lays it out, so a line that fills the width
/// cannot share it with the faces.
pub fn faces_fit_after_text(row: &MessageRow, width: f32, trailing: f32, window: &Window) -> Option<bool> {
    last_line_end(row, width, window).map(|end| end + trailing <= width)
}

/// Where the last line of this message's text ends, in px from the body's left edge, shaped at `width` px exactly as
/// the body lays it out. `None` when the message draws no text (there is nothing a face could cover).
pub fn last_line_end(row: &MessageRow, width: f32, window: &Window) -> Option<f32> {
    let base = match &row.message.kind {
        MessageKind::Text { .. } => Base {
            color: theme::text(),
            italic: false,
        },
        MessageKind::Notice { .. } => Base {
            color: theme::text_muted(),
            italic: false,
        },
        MessageKind::Emote { .. } => Base {
            color: theme::text(),
            italic: true,
        },
        _ => return None,
    };
    let (para, indent) = last_text_block(&row.blocks, 0.0)?;
    if para.text.trim().is_empty() {
        return Some(0.0);
    }
    // A custom emoji is a picture in a wrapping row, not shaped text: treat it as filling the width.
    if !para.emotes().is_empty() {
        return Some(width);
    }
    let style = window.text_style();
    let font_size = style.font_size.to_pixels(window.rem_size());
    let runs = runs(&para, base);
    let wrap = (width - indent).max(1.0);
    let lines = window
        .text_system()
        .shape_text(SharedString::from(para.text), font_size, &runs, Some(px(wrap)), None)
        .ok()?;
    let last = lines.last()?;
    // `shape_text` gives one wrapped line per paragraph, whose `width()` is the wrap width once it wraps: the last
    // *visual* line starts at the last wrap boundary (its glyph's x), not at the paragraph's first line.
    let start = last
        .wrap_boundaries
        .last()
        .map(|b| last.unwrapped_layout.runs[b.run_ix].glyphs[b.glyph_ix].position.x)
        .unwrap_or(px(0.0));
    let line_width = last.unwrapped_layout.width - start;
    Some(f32::from(line_width) + indent)
}

/// The last piece of text the body draws, and the left indent it starts at.
fn last_text_block(blocks: &[Block], indent: f32) -> Option<(Para, f32)> {
    for block in blocks.iter().rev() {
        match block {
            Block::Para(para) => return Some((para.clone(), indent)),
            Block::Pre(code) => {
                return Some((
                    Para {
                        text: code.clone(),
                        spans: Vec::new(),
                    },
                    indent + 12.0,
                ));
            }
            Block::Quote(inner) => return last_text_block(inner, indent + 15.0),
            Block::List { items, .. } => {
                if let Some(item) = items.last() {
                    return last_text_block(item, indent + 20.0);
                }
            }
            Block::Rule => {}
        }
    }
    None
}

/// The first lines of a long message, a fade, and the "Show more" bar.
fn collapsed_el(
    body: impl IntoElement,
    shown: usize,
    key: &str,
    actions: &ActionHandler,
) -> AnyElement {
    let (open, bar_key) = (actions.clone(), key.to_owned());
    div()
        .flex()
        .flex_col()
        .child(
            div()
                .relative()
                .max_h(rem(shown as f32 * theme::LINE_HEIGHT))
                .overflow_hidden()
                .child(body)
                .child(
                    div()
                        .absolute()
                        .bottom_0()
                        .left_0()
                        .right_0()
                        .h(rem(3.0))
                        .bg(gpui::linear_gradient(
                            180.0,
                            gpui::linear_color_stop(
                                rgba(theme::alpha(theme::bg_chat(), 0x00)),
                                0.0,
                            ),
                            gpui::linear_color_stop(theme::fill_chat(), 1.0),
                        )),
                ),
        )
        .child(
            div()
                .id(SharedString::from(format!("show-more-{key}")))
                .mt(px(4.0))
                .px(px(10.0))
                .py(px(4.0))
                .flex()
                .items_center()
                .gap(px(6.0))
                .rounded(px(theme::RADIUS_SM))
                .bg(theme::fill_input())
                .text_size(rem(0.85))
                .text_color(rgb(theme::text_muted()))
                .cursor_pointer()
                .hover(|s| s.text_color(rgb(theme::text())))
                .child(icon("maximize-2", 14.0))
                .child(t("Show more"))
                .on_click(move |_, window, cx| open(RowAction::Expand, &bar_key, window, cx))
                .e2e("button", "show-more")
                .attr("title", "Show the whole message")
                .text(t("Show more")),
        )
        .e2e("div", "collapsed-message")
        .into_any_element()
}

fn muted_body(text: &str, colour: u32) -> AnyElement {
    div()
        .text_color(rgb(colour))
        .child(text.to_owned())
        .e2e("p", "body muted")
        .text(text)
        .into_any_element()
}

/// What a message's hover bar does.
#[derive(Clone, Debug, PartialEq)]
pub enum RowAction {
    Reply,
    /// "Reply in thread", or a thread chip: open the thread panel.
    Thread,
    Edit,
    React(&'static str),
    /// The "more reactions" button, where it is (the picker opens there).
    MoreReactions(Point<Pixels>),
    /// The bin; true when Shift was held: no question asked.
    Delete(bool),
    /// A right click on the message, where.
    Context(Point<Pixels>),
    /// Their picture or name clicked, where: their profile.
    Sender(Point<Pixels>),
    /// Their picture or name right-clicked, where: their member menu.
    SenderMenu(Point<Pixels>),
    /// Their picture held down (true) or let go (false).
    AvatarPress(bool),
    /// A picture clicked: opens it full size.
    OpenImage,
    /// A tile of a gallery clicked: its item, in the viewer on the gallery.
    OpenGalleryItem(usize),
    /// A clip of a gallery clicked: its full-screen player.
    PlayGalleryVideo(usize),
    /// A long message's "Show more": the whole text full screen.
    Expand,
    /// A reaction chip clicked: adds our reaction, or takes it back.
    Toggle(String),
    /// A file card's Download button.
    Download,
    /// The link preview's close button.
    DismissPreview,
}

/// What a click on a hover action does: the action, the message's unique ID.
pub type ActionHandler = Rc<dyn Fn(RowAction, &str, &mut Window, &mut App)>;

use crate::view_model::menu::QUICK_REACTIONS;

/// One button of the hover bar.
fn action_button(
    id: SharedString,
    classes: &str,
    title: &str,
    glyph: AnyElement,
    action: RowAction,
    unique_id: &str,
    actions: &ActionHandler,
) -> AnyElement {
    let (actions, unique_id) = (actions.clone(), unique_id.to_owned());
    div()
        .id(ElementId::from(id))
        .flex()
        .items_center()
        .justify_center()
        .p(px(6.0))
        .rounded(px(4.0))
        .text_size(rem(0.95))
        .text_color(rgb(theme::text_muted()))
        .cursor_pointer()
        .hover(|s| s.bg(rgba(theme::bg_hover())).text_color(rgb(theme::text())))
        .child(glyph)
        .on_click(move |event, window, cx| {
            // Where it was clicked (the picker opens there) and whether
            // Shift was held (delete without asking).
            let action = match &action {
                RowAction::MoreReactions(_) => RowAction::MoreReactions(event.position()),
                RowAction::Delete(_) => RowAction::Delete(event.modifiers().shift),
                other => other.clone(),
            };
            actions(action, &unique_id, window, cx)
        })
        .e2e("button", classes)
        .attr("title", title)
        .into_any_element()
}

/// The bar that shows on hover, top right of a message: quick reactions,
/// reply, and edit on your own text.
fn actions_bar(m: &Message, group: SharedString, actions: &ActionHandler) -> AnyElement {
    let mut bar = div()
        .absolute()
        .top(px(-14.0))
        .right(px(16.0))
        .flex()
        .gap(px(2.0))
        .p(px(2.0))
        .rounded(px(theme::RADIUS_SM))
        .bg(theme::fill_elevated())
        .shadow_md()
        .opacity(0.0)
        .group_hover(group, |s| s.opacity(1.0));
    let uid = m.unique_id.as_str();
    // Reactions the channel does not allow this person are not offered.
    let reactions: &[&str] = if crate::composer::may_react() {
        &QUICK_REACTIONS
    } else {
        &[]
    };
    for key in reactions.iter().copied() {
        bar = bar.child(action_button(
            format!("react-{uid}-{key}").into(),
            "action quick-reaction",
            &crate::view_model::i18n::tf("React with %{key}", &[("key", &key.to_string())]),
            div().child(key).into_any_element(),
            RowAction::React(key),
            uid,
            actions,
        ));
    }
    // Every other emoji: the full picker, beside this button.
    if crate::composer::may_react() {
        bar = bar.child(action_button(
            format!("more-{uid}").into(),
            "action more-reactions",
            ts("Add reaction"),
            icon("smile-plus", 15.0).into_any_element(),
            RowAction::MoreReactions(Point::default()),
            uid,
            actions,
        ));
    }
    let can_reply = matches!(m.id, morpheus_core::MessageId::Event(_));
    if can_reply {
        bar = bar.child(action_button(
            format!("reply-{uid}").into(),
            "action reply",
            ts("Reply"),
            icon("reply", 15.0).into_any_element(),
            RowAction::Reply,
            uid,
            actions,
        ));
        bar = bar.child(action_button(
            format!("thread-{uid}").into(),
            "action thread",
            ts("Reply in thread"),
            icon("messages-square", 15.0).into_any_element(),
            RowAction::Thread,
            uid,
            actions,
        ));
    }
    if m.can_edit {
        bar = bar.child(action_button(
            format!("edit-{uid}").into(),
            "action edit",
            ts("Edit"),
            icon("pencil", 15.0).into_any_element(),
            RowAction::Edit,
            uid,
            actions,
        ));
    }
    bar.e2e("div", "actions").into_any_element()
}

/// Who sent a message (their picture or name): a click opens their
/// profile, a right click their member menu (not the message's).
fn sender_target(
    el: Div,
    id: String,
    unique_id: &str,
    actions: Option<&ActionHandler>,
) -> Stateful<Div> {
    let mut el = el
        .id(ElementId::from(SharedString::from(id)))
        .cursor_pointer();
    if let Some(actions) = actions {
        let (open, uid) = (actions.clone(), unique_id.to_owned());
        el = el.on_click(move |event, window, cx| {
            open(RowAction::Sender(event.position()), &uid, window, cx)
        });
        let (menu, uid) = (actions.clone(), unique_id.to_owned());
        // The profile menu opens beside the picture or name, not under the pointer (#1032).
        let slot = crate::menu::AnchorSlot::new(crate::view_model::menu::Side::Auto);
        el = el.child(slot.probe());
        el = el.on_mouse_down(MouseButton::Right, move |event, window, cx| {
            cx.stop_propagation();
            slot.note();
            menu(RowAction::SenderMenu(event.position), &uid, window, cx)
        });
    }
    el
}

/// The soft shadow under a hovered avatar: down, blur, opacity.
const HOVER_Y: f32 = 2.5;
const HOVER_BLUR: f32 = 6.0;
const HOVER_ALPHA: f32 = 0.25;

/// A sender's picture as a button (as tall as the picture, not the row): no
/// shadow at rest, a soft one falling below it under the pointer, and a pixel
/// lower while held down (the timeline keeps the held state, `pressed`, as
/// layout is not restyled by the pointer in gpui).
fn avatar_button(
    el: Stateful<Div>,
    pressed: bool,
    unique_id: &str,
    actions: Option<&ActionHandler>,
) -> Stateful<Div> {
    let shadow = |alpha: f32, y: f32, blur: f32| {
        vec![gpui::BoxShadow {
            color: gpui::hsla(0.0, 0.0, 0.0, alpha),
            offset: gpui::point(px(0.0), px(y)),
            blur_radius: px(blur),
            spread_radius: px(0.0),
        }]
    };
    let mut el = el
        .relative()
        .top(if pressed { px(1.0) } else { px(0.0) })
        .rounded_full()
        .flex_none()
        .cursor_pointer()
        .hover(move |s| s.shadow(shadow(HOVER_ALPHA, HOVER_Y, HOVER_BLUR)));
    if let Some(actions) = actions {
        for press in [true, false] {
            let (handler, uid) = (actions.clone(), unique_id.to_owned());
            el = if press {
                el.on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    handler(RowAction::AvatarPress(true), &uid, window, cx)
                })
            } else {
                el.on_mouse_up(MouseButton::Left, move |_, window, cx| {
                    handler(RowAction::AvatarPress(false), &uid, window, cx)
                })
            };
        }
        let (handler, uid) = (actions.clone(), unique_id.to_owned());
        el = el.on_mouse_up_out(MouseButton::Left, move |_, window, cx| {
            handler(RowAction::AvatarPress(false), &uid, window, cx)
        });
    }
    el
}

/// A message's row. `show_header`: its sender's avatar, name and time lead it.
pub fn message_el(
    row: &MessageRow,
    show_header: bool,
    pics: &Pictures,
    download: Option<&Download>,
    links: &LinkHandler,
    actions: Option<&ActionHandler>,
    receipts_below: Option<AnyElement>,
    body_width: f32,
) -> AnyElement {
    let m = &row.message;
    let event_id = match &m.id {
        morpheus_core::MessageId::Event(id) => id.to_string(),
        morpheus_core::MessageId::Transaction(_) => String::new(),
    };
    let key = SharedString::from(format!("msg-{}", m.unique_id));

    // A membership or state change: a quiet line, or a card for calls (#665).
    if let MessageKind::State(text) = &m.kind {
        let is_call = m.call.is_some()
            || matches!(
                m.state_kind,
                Some(StateKind::CallStarted | StateKind::CallEnded)
            );
        let text = &crate::streamer::state_line(text, m.state_who.as_deref());
        use crate::view_model::state_lines::{self, Tone};
        let look = state_lines::icon(m.state_kind);
        let tone = match look.tone {
            Tone::Good => theme::ok(),
            Tone::Bad => theme::danger(),
            Tone::Quiet => theme::text_faint(),
        };
        let class = state_lines::StateIcon::class(m.state_kind);

        if is_call {
            let is_ended = m
                .call
                .as_ref()
                .map(|c| c.ended)
                .unwrap_or(m.state_kind == Some(StateKind::CallEnded));
            let sender_name = crate::streamer::name(
                &pics
                    .nickname
                    .clone()
                    .unwrap_or_else(|| m.sender_name.clone()),
            );
            let time_str = when(&row);
            // The icon sits on a wash of its own colour (a tint of ok), or on the hover wash:
            // pick the tone that reads on what is under it, in every theme (#757).
            let icon_fill = crate::view_model::theme::over(
                if is_ended { theme::bg_hover() } else { theme::alpha(theme::ok(), 0x26) },
                theme::bg_chat(),
            );
            let icon_tone = crate::view_model::theme::readable_on(
                if is_ended { theme::text_muted() } else { theme::ok() },
                icon_fill,
            );
            // The sender and time under the text sit on the card, not the chat: faint text can fall short there.
            let meta_tone = crate::view_model::theme::readable_on(theme::text_faint(), theme::bg_elevated());
            let display_text = if let Some(call) = &m.call {
                if call.ended {
                    if let Some(dur) = &call.duration {
                        crate::view_model::i18n::tf(
                            "Call ended · lasted %{duration}",
                            &[("duration", dur)],
                        )
                    } else {
                        crate::view_model::i18n::t("Call ended")
                    }
                } else {
                    crate::view_model::i18n::t("Started a call")
                }
            } else {
                text.clone()
            };
            return div()
                .id(ElementId::from(key.clone()))
                .w_full()
                .py(px(4.0))
                .px(px(16.0))
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .bg(theme::fill_card())
                        .border_1()
                        .border_color(rgba(theme::edge()))
                        .rounded(px(theme::RADIUS))
                        .p(px(12.0))
                        .hover(|s| s.bg(rgba(theme::alpha(theme::bg_elevated(), 0xcc))))
                        .child(
                            div()
                                .w(px(36.0))
                                .h(px(36.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .bg(crate::motion::eased_colour(
                                    &format!("call-icon-{key}"),
                                    is_ended,
                                    rgba(theme::alpha(theme::ok(), 0x26)),
                                    rgba(theme::bg_hover()),
                                ))
                                .child(icon(look.glyph, 18.0).text_color(rgb(icon_tone)))
                                .e2e("span", &format!("state-icon {class}"))
                                .attr("data-key", format!("state-icon-{}", m.unique_id))
                                .attr("data-color", format!("{icon_tone:06x}"))
                                .attr("data-bg", format!("{icon_fill:06x}"))
                                .attr("data-icon", look.glyph)
                                .attr(
                                    "data-tone",
                                    match look.tone {
                                        Tone::Good => "good",
                                        Tone::Bad => "bad",
                                        Tone::Quiet => "quiet",
                                    },
                                ),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .text_size(rem(0.875))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(theme::text()))
                                        .child(display_text.clone())
                                        .e2e("span", "system-text")
                            .attr("data-key", format!("system-text-{}", m.unique_id))
                                        .text(display_text),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_baseline()
                                        .gap(px(8.0))
                                        .text_size(rem(0.75))
                                        .text_color(rgb(meta_tone))
                                        .child(div().child(sender_name).e2e("span", "sender")
                            .attr("data-key", format!("sender-{}", m.unique_id)))
                                        .child(
                                            div()
                                                .child(time_str.clone())
                                                .e2e("span", "time")
                                .attr("data-key", format!("time-{}", m.unique_id))
                                                .attr("title", full_time(row.message.timestamp_ms))
                                                .text(time_str),
                                        ),
                                ),
                        ),
                )
                .e2e("div", "message system call-card")
                .attr("data-event-id", event_id)
                .attr("data-call", if is_ended { "ended" } else { "active" })
                .attr("data-fill", format!("{:06x}", theme::bg_elevated()))
                .attr("data-text", format!("{:06x}", theme::text()))
                .attr("data-meta", format!("{:06x}", meta_tone))
                .into_any_element();
        }
        // As a message: the icon in the avatar's column, the text where a
        // message's text starts, the time after it.
        return div()
            .id(ElementId::from(key))
            .w_full()
            .flex()
            .items_center()
            .gap(px(12.0))
            .hover(|s| s.bg(rgba(theme::bg_hover())))
            .py(px(2.0))
            .px(px(16.0))
            .text_size(rem(0.85))
            .text_color(rgb(theme::text_muted()))
            .child(
                div()
                    .w(px(40.0))
                    .flex_none()
                    .flex()
                    .justify_center()
                    .child(icon(look.glyph, 18.0).text_color(rgb(tone)))
                    .e2e("span", &format!("state-icon {class}"))
                                .attr("data-key", format!("state-icon-{}", m.unique_id))
                    .attr("data-icon", look.glyph)
                    .attr(
                        "data-tone",
                        match look.tone {
                            Tone::Good => "good",
                            Tone::Bad => "bad",
                            Tone::Quiet => "quiet",
                        },
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(px(8.0))
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .min_w_0()
                            .child(text.clone())
                            .e2e("span", "system-text")
                            .attr("data-key", format!("system-text-{}", m.unique_id))
                            .text(text.clone()),
                    )
                    .child(
                        div()
                            .flex_none()
                            .relative()
                            .top(px(-theme::baseline_lift(0.85, 0.75)))
                            .text_size(rem(0.75))
                            .text_color(rgb(theme::text_faint()))
                            .child(when(&row))
                            .e2e("span", "time")
                                .attr("data-key", format!("time-{}", m.unique_id))
                            .attr("title", full_time(row.message.timestamp_ms))
                            .text(when(&row)),
                    ),
            )
            .e2e("div", "message system")
            .attr("data-event-id", event_id)
            .into_any_element();
    }

    // Chat bubbles (#894): your messages on the right, everyone else's on the
    // left, each in its Material 3 container colour. Off keeps today's layout.
    if crate::view_model::settings::chat_bubbles() {
        return bubble_el(
            row,
            show_header,
            pics,
            download,
            links,
            actions,
            receipts_below,
            event_id,
            body_width,
        );
    }

    let mut main = div().flex_1().min_w_0().flex().flex_col();
    if show_header {
        let name = crate::streamer::name(
            &pics
                .nickname
                .clone()
                .unwrap_or_else(|| m.sender_name.clone()),
        );
        main = main.child(
            div()
                .flex()
                .items_baseline()
                .gap(px(8.0))
                .child(
                    sender_target(
                        // gpui shapes text before the pointer is known, so a
                        // hover underline is a 1 px line drawn under the name
                        // (Dioxus: `button.sender:hover { underline }`).
                        underline_on_hover(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(if m.is_own {
                                    theme::own()
                                } else {
                                    theme::text()
                                }))
                                .child(name.clone()),
                            SharedString::from(format!("sender-{}", m.unique_id)),
                            if m.is_own {
                                theme::own()
                            } else {
                                theme::text()
                            },
                            3.0,
                        ),
                        format!("sender-{}", m.unique_id),
                        &m.unique_id,
                        actions,
                    )
                    .e2e("button", "sender")
                    .attr("data-key", format!("sender-button-{}", m.unique_id))
                    .attr("title", crate::streamer::id(m.sender.as_str()))
                    .text(name),
                )
                // The timestamp and the shield share one line box, the shield centred on the
                // timestamp, an inline gap after it (#774).
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(theme::INLINE_GAP))
                        .relative()
                        .top(px(-theme::baseline_lift(1.0, 0.75)))
                        .child(
                            div()
                                .text_size(rem(0.75))
                                .text_color(rgb(theme::text_faint()))
                                .child(when(&row))
                                .e2e("span", "time")
                                .attr("data-key", format!("time-{}", m.unique_id))
                                .attr("title", full_time(row.message.timestamp_ms))
                                .text(when(&row)),
                        )
                        .children(m.shield.as_ref().map(msg_shield)),
                )
                .e2e("div", "message-meta"),
        );
    }
    if let Some(reply) = &m.in_reply_to {
        main = main.child(reply_quote(reply, &m.unique_id));
    } else {
        crate::motion::arrives_late(&format!("reply-quote-{}", m.unique_id), false);
    }
    main = match pics.editor.borrow_mut().take() {
        Some(editor) => main.child(editor),
        None => main.child(body_el(
            row,
            &m.unique_id,
            pics,
            download,
            links,
            actions,
            None,
            body_width,
        )),
    };
    if let Some(receipts) = receipts_below {
        main = main.child(receipts);
    }
    if let Some(card) = invite_embed(row, links) {
        main = main.child(card);
    }
    if let Some(card) = &pics.preview {
        main = main.child(preview_el(card, &m.unique_id, links, actions));
    } else {
        crate::motion::arrives_late(&format!("preview-{}", m.unique_id), false);
    }
    if m.reactions.is_empty() {
        crate::motion::arrives_late(&format!("reactions-{}", m.unique_id), false);
    }
    if !m.reactions.is_empty() {
        main = main.child(reactions_el(&m.reactions, &m.unique_id, actions));
    }
    let thread_fade = crate::motion::arrives_late(&format!("thread-{}", m.unique_id), m.thread.is_some());
    if let Some(thread) = &m.thread {
        main = main.child(
            div()
                .opacity(thread_fade)
                .child(thread_chip(thread, &m.unique_id, actions)),
        );
    }

    let group = SharedString::from("message");
    let mut line = div()
        .id(ElementId::from(key))
        .group(group.clone())
        .relative()
        .w_full()
        .flex()
        .items_start()
        .gap(px(12.0))
        .px(px(16.0))
        .py(px(2.0));
    // A message that mentions you: a warm tint and a gold bar at the left
    // edge (Discord's), the tint stronger under the pointer.
    let lit = m.mentions_me && !m.is_own;
    line = if lit {
        line.bg(rgba(theme::alpha(theme::MENTION_GOLD, 0x1a)))
            .hover(|s| s.bg(rgba(theme::alpha(theme::MENTION_GOLD, 0x26))))
    } else {
        line.hover(|s| s.bg(rgba(theme::bg_hover())))
    };
    let echo = crate::motion::echo_opacity(&m.unique_id, m.is_sending());
    let entering = crate::motion::entering(&format!("msg-{}", m.unique_id));
    if echo < 1.0 || entering.is_some() {
        line = line.opacity(echo * entering.unwrap_or(1.0));
    }
    if let Some(t) = entering {
        line = line.relative().top(px(crate::motion::RISE * (1.0 - t)));
    }
    line = if show_header {
        line.child(
            avatar_button(
                sender_target(
                    div()
                        // A one-line message is 42 px of text (name line and text line): the
                        // picture is 40, so 1 px above it makes the gaps equal.
                        .mt(px(1.0))
                        .child({
                            // The picture fades in over the skeleton when it arrives (#1029).
                            let loaded = !(pics.avatar_waiting && pics.avatar.is_none());
                            let late = crate::motion::arrives_late(&format!("avatar-pic-{}", m.unique_id), loaded);
                            if !loaded {
                                crate::media::avatar_waiting(40.0, None).into_any_element()
                            } else {
                                div().opacity(late).child(avatar(pics.avatar.clone(), &m.sender_name, 40.0, None)).into_any_element()
                            }
                        }),
                    format!("avatar-{}", m.unique_id),
                    &m.unique_id,
                    actions,
                ),
                pics.avatar_pressed,
                &m.unique_id,
                actions,
            )
            .e2e("button", "avatar-button")
            .attr("data-key", format!("avatar-button-{}", m.unique_id))
            .attr("data-shadow", "none")
            .attr(
                "data-hover-shadow",
                format!("{HOVER_Y} {HOVER_BLUR} {HOVER_ALPHA}"),
            )
            .attr("title", crate::streamer::id(m.sender.as_str())),
        )
    } else {
        line.child(
            // The shield takes the gutter (its left edge at the content inset, its centre on the first
            // line); the hover time would not fit beside it, so a shielded row shows no time there.
            div()
                .relative()
                .w(px(theme::AVATAR_SIZE))
                .flex_none()
                .flex()
                .items_center()
                .justify_end()
                .children(m.shield.as_ref().map(|shield| {
                    div()
                        .absolute()
                        .left_0()
                        .top(px((theme::REM * theme::LINE_HEIGHT - theme::SHIELD_SIZE) / 2.0))
                        .child(msg_shield(shield))
                }))
                .when(m.shield.is_none(), |gutter| gutter.child(
                    div()
                        .text_size(rem(0.75))
                        .text_color(rgb(theme::text_faint()))
                        .opacity(0.0)
                        .group_hover(group.clone(), |s| s.opacity(1.0))
                        .child(clock_time(row.message.timestamp_ms))
                        .e2e("span", "time gutter")
                            .attr("data-key", format!("time-gutter-{}", m.unique_id))
                        .attr("title", full_time(row.message.timestamp_ms))
                        .text(clock_time(row.message.timestamp_ms)),
                )),
        )
    };
    let mut classes = String::from("message");
    if show_header {
        classes.push_str(" with-header");
    }
    if m.is_sending() {
        classes.push_str(" pending");
    }
    if m.is_own {
        classes.push_str(" own");
    }
    if pics.highlight {
        classes.push_str(" jump-target");
        line = line.bg(rgba(theme::alpha(theme::accent(), 0x2e)));
    }
    if lit {
        classes.push_str(" mentioned");
        line = line.child(
            div()
                .absolute()
                .left_0()
                .top_0()
                .bottom_0()
                .w(px(2.0))
                .bg(rgb(theme::MENTION_GOLD))
                .e2e("div", "mention-bar"),
        );
    }
    let mut line = line.child(main.e2e("div", "message-main"));
    if let Some(actions) = actions {
        // Right click: the message menu.
        let (menu, unique_id) = (actions.clone(), m.unique_id.clone());
        line = line.on_mouse_down(MouseButton::Right, move |event, window, cx| {
            menu(RowAction::Context(event.position), &unique_id, window, cx)
        });
        if !m.is_sending() {
            line = line.child(actions_bar(m, group, actions));
        }
    }
    let mut line = line;
    if pics.menu_open {
        line = line.bg(rgba(theme::bg_hover()));
    }
    let vim_bar = crate::motion::arrives_late(&format!("vim-bar-{}", m.unique_id), pics.selected);
    if pics.selected {
        classes.push_str(" vim-selected");
        line = line.bg(rgba(theme::bg_hover())).child(
            div()
                .opacity(vim_bar)
                .absolute()
                .left_0()
                .top_0()
                .bottom_0()
                .w(px(2.0))
                .bg(rgb(theme::accent())),
        );
    }
    let mut line = line.e2e("div", &classes).attr("data-event-id", event_id);
    if pics.menu_open {
        line = line.attr("data-menu-open", "");
    }
    if pics.selected {
        line = line.attr("data-vim-selected", "");
    }
    if lit {
        line = line.attr("data-mentioned", "true").attr(
            "data-bg",
            format!("{:08x}", theme::alpha(theme::MENTION_GOLD, 0x1a)),
        );
    }
    if show_header {
        div()
            .w_full()
            .pt(px(if pics.after_divider { 0.0 } else { 12.0 }))
            .child(line)
            .into_any_element()
    } else {
        line.into_any_element()
    }
}

/// A message as a chat bubble (#894): yours on the right with no avatar or name,
/// everyone else's on the left with their avatar on the first of a group.
/// `show_header` is today's grouping: the first message of a sender's run.
#[allow(clippy::too_many_arguments)]
fn bubble_el(
    row: &MessageRow,
    show_header: bool,
    pics: &Pictures,
    download: Option<&Download>,
    links: &LinkHandler,
    actions: Option<&ActionHandler>,
    receipts_below: Option<AnyElement>,
    event_id: String,
    body_width: f32,
) -> AnyElement {
    let m = &row.message;
    let own = m.is_own;
    let key = SharedString::from(format!("msg-{}", m.unique_id));
    // The Material 3 container colours: yours the core's own bubble fill (the
    // primary container, pushed clear of theirs), everyone else's surfaceContainerHigh.
    let scheme = theme::palette().material();
    let (fill, on) = if own {
        scheme.own_bubble()
    } else {
        (scheme.surface_container_high, scheme.on_surface)
    };
    // The timestamp sits on the bubble too, so it takes a colour that reads there.
    let time_colour = crate::view_model::theme::readable_on(theme::text_faint(), fill);

    let mut content = div().flex().flex_col().min_w_0();
    if show_header {
        if own {
            // Yours show no avatar or name: just when it was sent, at the bubble's top right.
            content = content.child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(px(theme::INLINE_GAP))
                    .child(
                        div()
                            .text_size(rem(0.75))
                            .text_color(rgb(time_colour))
                            .child(when(&row))
                            .e2e("span", "time")
                                .attr("data-key", format!("time-{}", m.unique_id))
                            .attr("title", full_time(m.timestamp_ms))
                            .text(when(&row)),
                    )
                    .children(m.shield.as_ref().map(msg_shield)),
            );
        } else {
            let name = crate::streamer::name(
                &pics
                    .nickname
                    .clone()
                    .unwrap_or_else(|| m.sender_name.clone()),
            );
            content = content.child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(px(8.0))
                    .child(
                        sender_target(
                            underline_on_hover(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(on))
                                    .child(name.clone()),
                                SharedString::from(format!("sender-{}", m.unique_id)),
                                on,
                                3.0,
                            ),
                            format!("sender-{}", m.unique_id),
                            &m.unique_id,
                            actions,
                        )
                        .e2e("button", "sender")
                    .attr("data-key", format!("sender-button-{}", m.unique_id))
                        .attr("title", crate::streamer::id(m.sender.as_str()))
                        .text(name),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(theme::INLINE_GAP))
                            .relative()
                            .top(px(-theme::baseline_lift(1.0, 0.75)))
                            .child(
                                div()
                                    .text_size(rem(0.75))
                                    .text_color(rgb(time_colour))
                                    .child(when(&row))
                                    .e2e("span", "time")
                                .attr("data-key", format!("time-{}", m.unique_id))
                                    .attr("title", full_time(m.timestamp_ms))
                                    .text(when(&row)),
                            )
                            .children(m.shield.as_ref().map(msg_shield)),
                    )
                    .e2e("div", "message-meta"),
            );
        }
    }
    if let Some(reply) = &m.in_reply_to {
        content = content.child(reply_quote(reply, &m.unique_id));
    } else {
        crate::motion::arrives_late(&format!("reply-quote-{}", m.unique_id), false);
    }
    content = match pics.editor.borrow_mut().take() {
        Some(editor) => content.child(editor),
        None => content.child(body_el(
            row,
            &m.unique_id,
            pics,
            download,
            links,
            actions,
            Some((fill, on)),
            body_width,
        )),
    };
    if let Some(receipts) = receipts_below {
        content = content.child(receipts);
    }
    if let Some(card) = invite_embed(row, links) {
        content = content.child(card);
    }
    if let Some(card) = &pics.preview {
        content = content.child(preview_el(card, &m.unique_id, links, actions));
    } else {
        crate::motion::arrives_late(&format!("preview-{}", m.unique_id), false);
    }

    // Rounded like a bubble, with the corner where it meets the sender's next
    // message squarer on the messages that continue a group.
    let radius = theme::RADIUS_XL;
    let tail = if show_header { radius } else { theme::RADIUS_SM };
    let mut bubble = div()
        .id(ElementId::from(SharedString::from(format!(
            "bubble-{}",
            m.unique_id
        ))))
        .flex()
        .flex_col()
        .min_w_0()
        .px(px(12.0))
        .py(px(7.0))
        .bg(rgba(theme::alpha(fill, 0xff)));
    bubble = if own {
        bubble.rounded(px(radius)).rounded_tr(px(tail))
    } else {
        bubble.rounded(px(radius)).rounded_tl(px(tail))
    };
    let bubble = bubble
        .child(content.e2e("div", "bubble-content"))
        .e2e("div", "bubble")
        .attr("data-bg", format!("{fill:06x}"))
        .attr(
            "data-role",
            if own {
                "bubble-own"
            } else {
                "surface-container-high"
            },
        );

    // Reactions and the thread chip sit under the bubble, on its side.
    let mut main = div()
        .flex()
        .flex_col()
        .min_w_0()
        .max_w(relative(0.75))
        .child(bubble);
    if m.reactions.is_empty() {
        crate::motion::arrives_late(&format!("reactions-{}", m.unique_id), false);
    }
    if !m.reactions.is_empty() {
        let row = if own {
            div().flex().justify_end()
        } else {
            div().flex().justify_start()
        };
        main = main.child(
            row.w_full()
                .child(reactions_el(&m.reactions, &m.unique_id, actions)),
        );
    }
    let thread_fade = crate::motion::arrives_late(&format!("thread-{}", m.unique_id), m.thread.is_some());
    if let Some(thread) = &m.thread {
        let row = if own {
            div().flex().justify_end()
        } else {
            div().flex().justify_start()
        };
        main = main.child(
            row.w_full()
                .opacity(thread_fade)
                .child(thread_chip(thread, &m.unique_id, actions)),
        );

    }
    let main = main;

    let group = SharedString::from("message");
    let mut line = div()
        .id(ElementId::from(key))
        .group(group.clone())
        .relative()
        .w_full()
        .flex()
        .items_start()
        .gap(px(12.0))
        .px(px(16.0))
        .py(px(2.0));
    if own {
        // Yours sit at the timeline's right padding.
        line = line.justify_end();
    }
    let lit = m.mentions_me && !own;
    line = if lit {
        line.bg(rgba(theme::alpha(theme::MENTION_GOLD, 0x1a)))
            .hover(|s| s.bg(rgba(theme::alpha(theme::MENTION_GOLD, 0x26))))
    } else {
        line.hover(|s| s.bg(rgba(theme::bg_hover())))
    };
    let echo = crate::motion::echo_opacity(&m.unique_id, m.is_sending());
    let entering = crate::motion::entering(&format!("msg-{}", m.unique_id));
    if echo < 1.0 || entering.is_some() {
        line = line.opacity(echo * entering.unwrap_or(1.0));
    }
    if let Some(t) = entering {
        line = line.relative().top(px(crate::motion::RISE * (1.0 - t)));
    }
    if show_header && !own {
        line = line.child(
            avatar_button(
                sender_target(
                    div()
                        .mt(px(1.0))
                        .child({
                            // The picture fades in over the skeleton when it arrives (#1029).
                            let loaded = !(pics.avatar_waiting && pics.avatar.is_none());
                            let late = crate::motion::arrives_late(&format!("avatar-pic-{}", m.unique_id), loaded);
                            if !loaded {
                                crate::media::avatar_waiting(40.0, None).into_any_element()
                            } else {
                                div().opacity(late).child(avatar(pics.avatar.clone(), &m.sender_name, 40.0, None)).into_any_element()
                            }
                        }),
                    format!("avatar-{}", m.unique_id),
                    &m.unique_id,
                    actions,
                ),
                pics.avatar_pressed,
                &m.unique_id,
                actions,
            )
            .e2e("button", "avatar-button")
            .attr("data-key", format!("avatar-button-{}", m.unique_id))
            .attr("data-shadow", "none")
            .attr(
                "data-hover-shadow",
                format!("{HOVER_Y} {HOVER_BLUR} {HOVER_ALPHA}"),
            )
            .attr("title", crate::streamer::id(m.sender.as_str())),
        );
    } else if !own {
        // Keep the bubbles of a run aligned in the avatar's column; the time
        // shows there under the pointer, as today.
        line = line.child(
            div()
                .relative()
                .w(px(theme::AVATAR_SIZE))
                .flex_none()
                .flex()
                .items_center()
                .justify_end()
                .children(m.shield.as_ref().map(|shield| {
                    div()
                        .absolute()
                        .left_0()
                        .top(px((theme::REM * theme::LINE_HEIGHT - theme::SHIELD_SIZE) / 2.0))
                        .child(msg_shield(shield))
                }))
                .when(m.shield.is_none(), |gutter| {
                    gutter.child(
                        div()
                            .text_size(rem(0.75))
                            .text_color(rgb(theme::text_faint()))
                            .opacity(0.0)
                            .group_hover(group.clone(), |s| s.opacity(1.0))
                            .child(clock_time(m.timestamp_ms))
                            .e2e("span", "time gutter")
                            .attr("data-key", format!("time-gutter-{}", m.unique_id))
                            .attr("title", full_time(m.timestamp_ms))
                            .text(clock_time(m.timestamp_ms)),
                    )
                }),
        );
    }

    let mut classes = String::from("message bubble-row");
    if show_header {
        classes.push_str(" with-header");
    }
    if m.is_sending() {
        classes.push_str(" pending");
    }
    if own {
        classes.push_str(" own");
    }
    if pics.highlight {
        classes.push_str(" jump-target");
        line = line.bg(rgba(theme::alpha(theme::accent(), 0x2e)));
    }
    if lit {
        classes.push_str(" mentioned");
        line = line.child(
            div()
                .absolute()
                .left_0()
                .top_0()
                .bottom_0()
                .w(px(2.0))
                .bg(rgb(theme::MENTION_GOLD))
                .e2e("div", "mention-bar"),
        );
    }
    let mut line = line.child(main.e2e("div", "message-main"));
    if let Some(actions) = actions {
        let (menu, unique_id) = (actions.clone(), m.unique_id.clone());
        line = line.on_mouse_down(MouseButton::Right, move |event, window, cx| {
            menu(RowAction::Context(event.position), &unique_id, window, cx)
        });
        if !m.is_sending() {
            line = line.child(actions_bar(m, group, actions));
        }
    }
    if pics.menu_open {
        line = line.bg(rgba(theme::bg_hover()));
    }
    let vim_bar = crate::motion::arrives_late(&format!("vim-bar-{}", m.unique_id), pics.selected);
    if pics.selected {
        classes.push_str(" vim-selected");
        line = line.bg(rgba(theme::bg_hover())).child(
            div()
                .opacity(vim_bar)
                .absolute()
                .left_0()
                .top_0()
                .bottom_0()
                .w(px(2.0))
                .bg(rgb(theme::accent())),
        );
    }
    let mut line = line.e2e("div", &classes).attr("data-event-id", event_id);
    if pics.menu_open {
        line = line.attr("data-menu-open", "");
    }
    if pics.selected {
        line = line.attr("data-vim-selected", "");
    }
    if lit {
        line = line.attr("data-mentioned", "true").attr(
            "data-bg",
            format!("{:08x}", theme::alpha(theme::MENTION_GOLD, 0x1a)),
        );
    }
    if show_header {
        div()
            .w_full()
            .pt(px(if pics.after_divider { 0.0 } else { 12.0 }))
            .child(line)
            .into_any_element()
    } else {
        line.into_any_element()
    }
}

/// The start of an empty direct message: the line, and a button that greets them.
pub fn say_hi_row(on_click: impl Fn(&mut gpui::App) + 'static) -> AnyElement {
    div()
        .py(px(16.0))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(12.0))
        .child(other_row(&Row::Start))
        .child(
            div()
                .id("say-hi")
                .px(px(16.0))
                .py(px(8.0))
                .rounded(px(theme::RADIUS_SM))
                .bg(theme::fill_input())
                .text_color(rgb(theme::text()))
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .child(t("Say hi! 👋"))
                .on_click(move |_, _, cx| on_click(cx))
                .e2e("button", "say-hi")
                .text(t("Say hi! 👋")),
        )
        .into_any_element()
}

/// When the message was sent, in words (read at draw time, so it keeps up).
fn when(row: &MessageRow) -> String {
    message_time(row.message.timestamp_ms, now_ms())
}

/// A row that is not a message.
pub fn other_row(row: &Row) -> AnyElement {
    match row {
        // The same space above and below (to the rows' highlights): padding of
        // a wrapper, as a list item's own margins are not part of its row.
        Row::Date(_, at) => div()
            .w_full()
            .py(px(16.0))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .px(px(16.0))
                    .text_color(rgb(theme::text_faint()))
                    .text_size(rem(0.75))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(div().flex_1().h(px(1.0)).bg(theme::fill_elevated()))
                    .child(
                        div()
                            .child(day_label(*at, now_ms()))
                            .e2e("span", "")
                            .text(day_label(*at, now_ms())),
                    )
                    .child(div().flex_1().h(px(1.0)).bg(theme::fill_elevated()))
                    .e2e("div", "date-divider"),
            )
            .into_any_element(),
        Row::Start => div()
            .p(px(16.0))
            .flex()
            .justify_center()
            .text_color(rgb(theme::text_faint()))
            .text_size(rem(0.85))
            .child(t("This is the beginning of the room."))
            .e2e("div", "timeline-start")
            .text(t("This is the beginning of the room."))
            .into_any_element(),
        // Discord's: a red line from edge to edge, the NEW pill at its right
        // end, centred on it (one flex row, items centred).
        Row::New => div()
            .w_full()
            .flex()
            .items_center()
            .py(px(8.0))
            .pr(px(8.0))
            .child(
                div()
                    .flex_1()
                    .h(px(1.0))
                    .bg(rgb(theme::danger()))
                    .e2e("div", "new-line")
                    .attr("data-bg", format!("#{:06x}", theme::danger())),
            )
            .child(
                div()
                    .px(px(6.0))
                    .py(px(1.0))
                    .rounded(px(4.0))
                    .bg(rgb(theme::danger()))
                    .text_color(rgb(theme::on_danger()))
                    .text_size(rem(0.7))
                    .font_weight(FontWeight::BOLD)
                    .child(t("NEW"))
                    .e2e("span", "new-pill")
                    .text(t("NEW")),
            )
            .e2e("div", "new-divider")
            .into_any_element(),
        Row::Skeleton { older } => skeleton(*older),
        Row::Message { .. } => div().into_any_element(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_model::rich::{Span, Style};

    fn base() -> Base {
        Base {
            color: theme::text(),
            italic: false,
        }
    }

    #[test]
    fn runs_cover_the_text_exactly_and_style_the_spans() {
        let mut para = Para::default();
        para.push("a ", Style::default());
        para.push(
            "bold",
            Style {
                bold: true,
                ..Style::default()
            },
        );
        para.push(" link", Style::default());
        para.spans.push(Span {
            range: 7..11,
            style: Style {
                link: Some("https://x.y".into()),
                ..Style::default()
            },
        });
        let runs = runs(&para, base());
        assert_eq!(runs.iter().map(|r| r.len).sum::<usize>(), para.text.len());
        assert_eq!(runs.iter().map(|r| r.len).collect::<Vec<_>>(), [2, 4, 1, 4]);
        assert_eq!(runs[0].font.weight, FontWeight::NORMAL);
        assert_eq!(runs[1].font.weight, FontWeight::BOLD);
        assert_eq!(runs[3].color, hsla(theme::link()));
        assert_eq!(runs[0].color, hsla(theme::text()));
    }

    #[test]
    fn code_changes_the_font_and_strike_draws_a_line() {
        let mut para = Para::default();
        para.push(
            "let",
            Style {
                code: true,
                strike: true,
                ..Style::default()
            },
        );
        let runs = runs(&para, base());
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].font.family.as_ref(), theme::MONO);
        assert!(runs[0].strikethrough.is_some());
        assert!(runs[0].background_color.is_some());
    }

    #[test]
    fn an_empty_paragraph_has_no_runs_to_trip_on() {
        assert!(runs(&Para::default(), base()).is_empty());
    }

    #[test]
    fn pictures_fit_in_420_by_360() {
        assert_eq!(image_size(Some(64), Some(48)), (64.0, 48.0));
        assert_eq!(image_size(Some(1680), Some(720)), (420.0, 180.0));
        assert_eq!(image_size(Some(400), Some(1000)), (144.0, 360.0));
        assert_eq!(image_size(None, Some(10)), (320.0, 240.0));
    }
}

/// A message that links to a room or a server (matrix.to) shows it as an
/// invite card under its text, like Discord's: the link's name and Join.
fn invite_embed(row: &MessageRow, links: &LinkHandler) -> Option<AnyElement> {
    if !matches!(row.message.kind, MessageKind::Text { .. }) {
        return None;
    }
    let (name, url) =
        row.blocks.iter().find_map(|block| match block {
            Block::Para(para) => para.links().into_iter().find_map(|(range, url)| {
                match morpheus_core::parse_matrix_link(&url) {
                    Some(morpheus_core::MatrixLink::Room { event: None, .. }) => {
                        Some((para.text[range].to_owned(), url))
                    }
                    _ => None,
                }
            }),
            _ => None,
        })?;
    let open = links.clone();
    let target = url.to_string();
    Some(
        div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .mt(px(6.0))
            .px(px(12.0))
            .py(px(10.0))
            .max_w(px(420.0))
            .rounded(px(theme::RADIUS))
            .bg(theme::fill_elevated())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(theme::text()))
                    .child(name.clone())
                    .e2e("span", "invite-embed-name")
                    .text(name),
            )
            .child(
                div()
                    .id("invite-embed-join")
                    .flex_none()
                    .px(px(14.0))
                    .py(px(6.0))
                    .rounded(px(theme::RADIUS_SM))
                    .bg(rgb(theme::accent()))
                    .text_color(rgb(theme::on_accent()))
                    .cursor_pointer()
                    .on_click(move |_, _, cx| open(&target, cx))
                    .child(t("Join"))
                    .e2e("button", "invite-embed-join")
                    .text(t("Join")),
            )
            .e2e("div", "invite-embed")
            .into_any_element(),
    )
}

/// A link's preview card under a message: the site, the title (a link), the
/// description, the picture, and a close button.
fn preview_el(
    card: &PreviewCard,
    unique_id: &str,
    links: &LinkHandler,
    actions: Option<&ActionHandler>,
) -> AnyElement {
    let preview = &card.preview;
    let url = preview.url.clone();
    let mut text = div().flex().flex_col().gap(px(2.0)).min_w_0();
    if let Some(site) = &preview.site {
        text = text.child(
            div()
                .text_size(rem(0.75))
                .text_color(rgb(theme::text_faint()))
                .truncate()
                .child(site.clone())
                .e2e("div", "preview-site")
                .text(site.clone()),
        );
    }
    if let Some(title) = &preview.title {
        text = text.child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(theme::link()))
                .child(title.clone())
                .e2e("div", "preview-title")
                .text(title.clone()),
        );
    }
    if let Some(description) = &preview.description {
        let shown: String = if description.chars().count() > 300 {
            description.chars().take(300).chain(['…']).collect()
        } else {
            description.clone()
        };
        text = text.child(
            div()
                .text_size(rem(0.9))
                .text_color(rgb(theme::text_muted()))
                .child(shown.clone())
                .e2e("div", "preview-description")
                .text(shown),
        );
    }
    let mut body = div().flex().flex_col().gap(px(8.0)).min_w_0().child(text);
    if preview.image.is_some() {
        let (w, h) = match (preview.image_width, preview.image_height) {
            (Some(w), Some(h)) if w > 0 && h > 0 => {
                let scale = (360.0 / w as f32).min(200.0 / h as f32).min(1.0);
                (w as f32 * scale, h as f32 * scale)
            }
            _ => (360.0, 200.0),
        };
        body = body.child(match &card.image {
            Some(image) => div()
                .w(px(w))
                .h(px(h))
                .rounded(px(theme::RADIUS))
                .overflow_hidden()
                .child(
                    img(crate::media::drawn(image.clone()))
                        .size_full()
                        .object_fit(ObjectFit::Cover)
                        .opacity(crate::motion::arrived(&format!("preview-img-{unique_id}"))),
                )
                .e2e("div", "preview-image")
                .attr("data-loaded", "true")
                .into_any_element(),
            None => div()
                .w(px(w))
                .h(px(h))
                .rounded(px(theme::RADIUS))
                .bg(theme::fill_input())
                .e2e("div", "preview-image")
                .attr("data-loaded", "false")
                .into_any_element(),
        });
    }
    let dismiss = {
        let (actions, unique_id) = (actions.cloned(), unique_id.to_owned());
        div()
            .id(SharedString::from(format!("preview-dismiss-{unique_id}")))
            .absolute()
            .top(px(6.0))
            .right(px(6.0))
            .size(px(20.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(theme::RADIUS_SM))
            .cursor_pointer()
            .hover(|s| s.bg(rgba(theme::bg_hover())))
            .child(crate::icons::icon("x", 14.0).text_color(rgb(theme::text_muted())))
            // The card opens the link; the close button must not.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(move |_, window, cx| {
                if let Some(actions) = &actions {
                    actions(RowAction::DismissPreview, &unique_id, window, cx);
                }
            })
            .e2e("button", "preview-dismiss")
            .attr("title", "Remove preview")
    };
    let (open, target) = (links.clone(), url.clone());
    div()
        .id(SharedString::from(format!("preview-card-{unique_id}")))
        .opacity(crate::motion::arrives_late(&format!("preview-{unique_id}"), true))
        .relative()
        .cursor_pointer()
        .on_click(move |_, _, cx| open(&target, cx))
        .mt(px(4.0))
        .max_w(px(420.0))
        .pl(px(12.0))
        .pr(px(32.0))
        .py(px(8.0))
        .rounded(px(theme::RADIUS))
        .border_l(px(4.0))
        .border_color(rgb(theme::accent()))
        .bg(theme::fill_elevated())
        .child(body)
        .child(dismiss)
        .e2e("div", "link-preview")
        .attr("data-url", url)
        .into_any_element()
}
