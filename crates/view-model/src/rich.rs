//! Message text as styled paragraphs, with no GPUI in it: the sanitised HTML
//! the core hands over (`MessageKind::Text { html }`, already stripped to the
//! Matrix subset) or a plain body with its bare URLs found, as blocks of text
//! plus style spans. `message.rs` turns a paragraph into GPUI text runs.
//!
//! The subset, as `crates/ui/assets/theme.css` (`.rich`) styles it: bold,
//! italic, underline, strike-through, inline code, links (mentions are links
//! to matrix.to), paragraphs, line breaks, headings, block quotes, lists,
//! code blocks and rules; tables read as lines of cells.

use std::{ops::Range, sync::Arc};

use ruma_html::{Html, NodeData, NodeRef};

/// Whether a link is a pill: a matrix.to link to a person or a room (not to
/// one message of it).
pub fn is_pill(href: &str) -> bool {
    let Some(rest) = href.strip_prefix("https://matrix.to/#/") else {
        return false;
    };
    let person_or_room = ["@", "%40", "#", "%23", "!", "%21"].iter().any(|p| rest.starts_with(p));
    person_or_room && !rest.contains("/$") && !rest.contains("/%24")
}

/// What a run of text looks like.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub code: bool,
    /// Quiet text (the "(edited)" tag).
    pub faint: bool,
    /// A link to a person or a room (matrix.to): a mention, drawn as a pill.
    pub mention: bool,
    /// Where a click goes.
    pub link: Option<Arc<str>>,
    /// A custom emoji: the text (`:name:`) stands for the picture at this
    /// `mxc://` URI.
    pub emote: Option<Arc<str>>,
    /// Spoiler text, masked until revealed.
    pub spoiler: bool,
}

/// A byte range of a paragraph's text and its style.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub range: Range<usize>,
    pub style: Style,
}

/// One paragraph: its text (line breaks inside are `\n`) and the styled ranges.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Para {
    pub text: String,
    pub spans: Vec<Span>,
}

impl Para {
    /// The links in it: byte range and target.
    pub fn links(&self) -> Vec<(Range<usize>, Arc<str>)> {
        self.spans
            .iter()
            .filter_map(|s| s.style.link.clone().map(|l| (s.range.clone(), l)))
            .collect()
    }

    /// The custom emoji in it: byte range of the `:name:` text and the
    /// picture's `mxc://` URI.
    pub fn emotes(&self) -> Vec<(Range<usize>, Arc<str>)> {
        self.spans
            .iter()
            .filter_map(|s| s.style.emote.clone().map(|e| (s.range.clone(), e)))
            .collect()
    }

    /// Adds text with `style` at the end.
    pub fn push(&mut self, text: &str, style: Style) {
        if text.is_empty() {
            return;
        }
        let start = self.text.len();
        self.text.push_str(text);
        self.add_span(start..self.text.len(), style);
    }

    fn add_span(&mut self, range: Range<usize>, style: Style) {
        if style == Style::default() {
            return;
        }
        // Text nodes of one element come as several pushes: one span.
        if let Some(last) = self.spans.last_mut()
            && style.emote.is_none()
            && last.style == style
            && last.range.end == range.start
        {
            last.range.end = range.end;
            return;
        }
        self.spans.push(Span { range, style });
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Para(Para),
    /// A code block, as typed.
    Pre(String),
    Quote(Vec<Block>),
    List {
        ordered: bool,
        start: u32,
        items: Vec<Vec<Block>>,
    },
    Rule,
}

/// Every custom emoji picture (`mxc://` URI) the blocks hold, once each.
pub fn emote_urls(blocks: &[Block]) -> Vec<Arc<str>> {
    fn walk(blocks: &[Block], out: &mut Vec<Arc<str>>) {
        for block in blocks {
            match block {
                Block::Para(p) => {
                    for (_, url) in p.emotes() {
                        if !out.contains(&url) {
                            out.push(url);
                        }
                    }
                }
                Block::Quote(inner) => walk(inner, out),
                Block::List { items, .. } => {
                    for item in items {
                        walk(item, out);
                    }
                }
                Block::Pre(_) | Block::Rule => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(blocks, &mut out);
    out
}

/// What a test sees as the text of blocks (as the DOM's `textContent`: no
/// separators between blocks, no list markers).
pub fn text_of(blocks: &[Block]) -> String {
    let mut out = String::new();
    for block in blocks {
        match block {
            Block::Para(p) => out.push_str(&p.text),
            Block::Pre(text) => out.push_str(text),
            Block::Quote(inner) => out.push_str(&text_of(inner)),
            Block::List { items, .. } => {
                for item in items {
                    out.push_str(&text_of(item));
                }
            }
            Block::Rule => {}
        }
    }
    out
}

fn push_with_spoilers(para: &mut Para, text: &str, style: Style) {
    let mut at = 0;
    while let Some(start) = text[at..].find("||").map(|i| i + at) {
        if start > at {
            para.push(&text[at..start], style.clone());
        }
        let content_start = start + 2;
        if let Some(end) = text[content_start..].find("||").map(|i| i + content_start) {
            let mut spoiler_style = style.clone();
            spoiler_style.spoiler = true;
            para.push(&text[content_start..end], spoiler_style);
            at = end + 2;
        } else {
            para.push(&text[start..], style);
            return;
        }
    }
    if at < text.len() {
        para.push(&text[at..], style);
    }
}

/// A plain body: its text as written (line breaks kept), bare web links found.
pub fn plain(body: &str) -> Vec<Block> {
    let mut para = Para::default();
    for segment in super::linkify::segments(body) {
        match segment {
            super::linkify::Segment::Text(text) => push_with_spoilers(&mut para, &text, Style::default()),
            super::linkify::Segment::Link { text, url } => para.push(
                &text,
                Style {
                    link: Some(url.into()),
                    ..Style::default()
                },
            ),
        }
    }
    vec![Block::Para(para)]
}

/// Sanitised HTML as blocks.
pub fn html(source: &str) -> Vec<Block> {
    let parsed = Html::parse(source);
    let mut out = Vec::new();
    let mut inline = Inline::default();
    for node in parsed.children() {
        walk(&node, &Style::default(), &mut inline, &mut out);
    }
    flush(&mut inline, &mut out);
    out
}

/// Text being gathered into a paragraph, with HTML's whitespace rules (runs
/// of white space are one space; none at the start or end of a line).
#[derive(Default)]
struct Inline {
    para: Para,
}

impl Inline {
    fn text(&mut self, text: &str, style: &Style) {
        let mut piece = String::new();
        for c in text.chars() {
            if c.is_whitespace() && c != '\u{a0}' {
                let after_break = if piece.is_empty() {
                    self.para.text.is_empty() || self.para.text.ends_with([' ', '\n'])
                } else {
                    piece.ends_with(' ')
                };
                if !after_break {
                    piece.push(' ');
                }
            } else {
                piece.push(c);
            }
        }
        self.para.push(&piece, style.clone());
    }

    fn text_with_spoilers(&mut self, text: &str, style: &Style) {
        let mut at = 0;
        while let Some(start) = text[at..].find("||").map(|i| i + at) {
            if start > at {
                self.text(&text[at..start], style);
            }
            let content_start = start + 2;
            if let Some(end) = text[content_start..].find("||").map(|i| i + content_start) {
                let mut spoiler_style = style.clone();
                spoiler_style.spoiler = true;
                self.text(&text[content_start..end], &spoiler_style);
                at = end + 2;
            } else {
                self.text(&text[start..], style);
                return;
            }
        }
        if at < text.len() {
            self.text(&text[at..], style);
        }
    }

    fn line_break(&mut self) {
        self.trim_end();
        self.para.text.push('\n');
    }

    fn trim_end(&mut self) {
        let trimmed = self.para.text.trim_end_matches(' ').len();
        self.para.text.truncate(trimmed);
        for span in &mut self.para.spans {
            span.range.end = span.range.end.min(trimmed);
        }
        self.para.spans.retain(|s| s.range.start < s.range.end);
    }
}

fn flush(inline: &mut Inline, out: &mut Vec<Block>) {
    inline.trim_end();
    let mut para = std::mem::take(&mut inline.para);
    // A trailing break closes the line, it does not open an empty one.
    while para.text.ends_with('\n') {
        para.text.pop();
        let len = para.text.len();
        for span in &mut para.spans {
            span.range.end = span.range.end.min(len);
        }
        para.spans.retain(|s| s.range.start < s.range.end);
    }
    if !para.text.is_empty() {
        out.push(Block::Para(para));
    }
}

fn attr(node: &NodeRef, name: &str) -> Option<String> {
    let el = node.as_element()?;
    el.attrs
        .borrow()
        .iter()
        .find(|a| &*a.name.local == name)
        .map(|a| a.value.to_string())
}

fn text_content(node: &NodeRef, out: &mut String) {
    match node.data() {
        NodeData::Text(t) => out.push_str(&t.borrow()),
        NodeData::Element(el) if &*el.name.local == "br" => out.push('\n'),
        _ => {
            for child in node.children() {
                text_content(&child, out);
            }
        }
    }
}

fn sub_blocks(node: &NodeRef, style: &Style) -> Vec<Block> {
    let mut out = Vec::new();
    let mut inline = Inline::default();
    for child in node.children() {
        walk(&child, style, &mut inline, &mut out);
    }
    flush(&mut inline, &mut out);
    out
}

fn walk(node: &NodeRef, style: &Style, inline: &mut Inline, out: &mut Vec<Block>) {
    let el = match node.data() {
        NodeData::Text(text) => {
            // Bare web links in the text of a formatted message are links too
            // (but not inside a link or code).
            if style.link.is_some() || style.code {
                inline.text(&text.borrow(), style);
            } else {
                for segment in super::linkify::segments(&text.borrow()) {
                    match segment {
                        super::linkify::Segment::Text(piece) => inline.text_with_spoilers(&piece, style),
                        super::linkify::Segment::Link { text, url } => {
                            let mut linked = style.clone();
                            linked.link = Some(url.into());
                            inline.para.push(&text, linked);
                        }
                    }
                }
            }
            return;
        }
        NodeData::Element(el) => el,
        _ => return,
    };
    let name: &str = &el.name.local;
    let styled = |apply: &dyn Fn(&mut Style)| {
        let mut next = style.clone();
        apply(&mut next);
        next
    };
    match name {
        "br" => inline.line_break(),
        "p" | "div" | "section" | "center" | "details" | "summary" | "li" | "table" | "thead"
        | "tbody" | "tfoot" | "tr" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
            flush(inline, out);
            let inner = if name.starts_with('h') && name.len() == 2 {
                styled(&|s| s.bold = true)
            } else {
                style.clone()
            };
            out.extend(sub_blocks(node, &inner));
        }
        "blockquote" => {
            flush(inline, out);
            out.push(Block::Quote(sub_blocks(node, style)));
        }
        "ul" | "ol" => {
            flush(inline, out);
            let items = node
                .children()
                .filter(|c| c.as_element().is_some_and(|e| &*e.name.local == "li"))
                .map(|li| sub_blocks(&li, style))
                .collect();
            out.push(Block::List {
                ordered: name == "ol",
                start: attr(node, "start")
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(1),
                items,
            });
        }
        "pre" => {
            flush(inline, out);
            let mut code = String::new();
            text_content(node, &mut code);
            out.push(Block::Pre(code.trim_end_matches('\n').to_owned()));
        }
        "hr" => {
            flush(inline, out);
            out.push(Block::Rule);
        }
        "strong" | "b" => walk_children(node, &styled(&|s| s.bold = true), inline, out),
        "em" | "i" => walk_children(node, &styled(&|s| s.italic = true), inline, out),
        "u" => walk_children(node, &styled(&|s| s.underline = true), inline, out),
        "s" | "strike" | "del" => walk_children(node, &styled(&|s| s.strike = true), inline, out),
        "code" => walk_children(node, &styled(&|s| s.code = true), inline, out),
        "span" => {
            if attr(node, "data-mx-spoiler").is_some() {
                walk_children(node, &styled(&|s| s.spoiler = true), inline, out);
            } else {
                walk_children(node, style, inline, out);
            }
        }
        "a" => match attr(node, "href") {
            Some(href) => {
                let mention = is_pill(&href);
                let next = styled(&|s| {
                    s.link = Some(href.as_str().into());
                    s.mention = mention;
                });
                walk_children(node, &next, inline, out);
            }
            None => walk_children(node, style, inline, out),
        },
        "img" => {
            // A picture from a pack (custom emoji; the sanitiser drops its
            // `data-mx-emoticon`, so it is known by its `:shortcode:` alt
            // text): inline, as itself.
            let shortcode = |a: &String| {
                a.len() > 2
                    && a.starts_with(':')
                    && a.ends_with(':')
                    && !a[1..a.len() - 1].contains([':', ' '])
            };
            let named = attr(node, "alt")
                .filter(shortcode)
                .or_else(|| attr(node, "title").filter(shortcode));
            if let (Some(src), Some(alt)) = (
                attr(node, "src").filter(|s| s.starts_with("mxc://")),
                named,
            ) {
                let mut emote = style.clone();
                emote.emote = Some(src.as_str().into());
                inline.para.push(&alt, emote);
                return;
            }
            let alt = attr(node, "alt")
                .or_else(|| attr(node, "title"))
                .unwrap_or_else(|| "image".into());
            inline.text(&format!("[{alt}]"), style);
        }
        "td" | "th" => {
            walk_children(node, style, inline, out);
            inline.text(" ", style);
        }
        _ => walk_children(node, style, inline, out),
    }
}

fn walk_children(node: &NodeRef, style: &Style, inline: &mut Inline, out: &mut Vec<Block>) {
    for child in node.children() {
        walk(&child, style, inline, out);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn para(blocks: &[Block], at: usize) -> &Para {
        match &blocks[at] {
            Block::Para(p) => p,
            other => panic!("not a paragraph: {other:?}"),
        }
    }

    fn styled(p: &Para, needle: &str) -> Style {
        let start = p.text.find(needle).expect("text present");
        p.spans
            .iter()
            .find(|s| s.range.start <= start && start < s.range.end)
            .map(|s| s.style.clone())
            .unwrap_or_default()
    }

    #[test]
    fn pictures_from_packs_are_inline_emoji_with_their_shortcode_as_text() {
        let blocks = html(
            "<p>look <img data-mx-emoticon src=\"mxc://x/a\" alt=\":party:\" height=\"32\"> and <img src=\"mxc://x/a\" alt=\":party:\"><img src=\"mxc://x/b\" title=\":blob:\"> <img src=\"mxc://x/c\" alt=\"a cat\"> end</p>",
        );
        let p = para(&blocks, 0);
        assert_eq!(p.text, "look :party: and :party::blob: [a cat] end");
        let found = p.emotes();
        let named: Vec<(&str, &str)> = found
            .iter()
            .map(|(r, u)| (&p.text[r.clone()], &**u))
            .collect();
        assert_eq!(
            named,
            [
                (":party:", "mxc://x/a"),
                (":party:", "mxc://x/a"),
                (":blob:", "mxc://x/b"),
            ],
            "touching emoji stay apart; other pictures stay a description"
        );
        assert_eq!(emote_urls(&blocks).len(), 2, "each picture once");
    }

    #[test]
    fn spoilers_become_spans_from_html_and_markdown() {
        let from_html = html("<p>look at <span data-mx-spoiler>this spoiler</span> text</p>");
        let p1 = para(&from_html, 0);
        assert_eq!(p1.text, "look at this spoiler text");
        assert!(styled(p1, "this spoiler").spoiler);
        assert!(!styled(p1, "look at").spoiler);

        let from_plain = plain("check this ||secret code|| out");
        let p2 = para(&from_plain, 0);
        assert_eq!(p2.text, "check this secret code out");
        assert!(styled(p2, "secret code").spoiler);
        assert!(!styled(p2, "check this").spoiler);
    }

    #[test]
    fn inline_styles_become_spans() {
        let blocks = html("<p>a <strong>bold</strong> and <em>it</em> <del>x</del> <code>c</code></p>");
        assert_eq!(blocks.len(), 1);
        let p = para(&blocks, 0);
        assert_eq!(p.text, "a bold and it x c");
        assert!(styled(p, "bold").bold);
        assert!(styled(p, "it").italic);
        assert!(styled(p, "x").strike);
        assert!(styled(p, "c").code);
        assert_eq!(styled(p, "a "), Style::default());
    }

    #[test]
    fn nested_styles_combine() {
        let blocks = html("<b><i>both</i> bold</b>");
        let p = para(&blocks, 0);
        let both = styled(p, "both");
        assert!(both.bold && both.italic);
        let bold = styled(p, "bold");
        assert!(bold.bold && !bold.italic);
    }

    #[test]
    fn links_and_mentions_keep_their_targets() {
        let blocks = html(
            "hi <a href=\"https://matrix.to/#/@bob:localhost\">Bob</a> see <a href=\"https://example.org\">here</a>",
        );
        let p = para(&blocks, 0);
        assert_eq!(p.text, "hi Bob see here");
        let links = p.links();
        assert_eq!(links.len(), 2);
        assert_eq!(&p.text[links[0].0.clone()], "Bob");
        assert_eq!(&*links[0].1, "https://matrix.to/#/@bob:localhost");
        assert!(p.spans[0].style.mention && !p.spans[1].style.mention);
        assert_eq!(&p.text[links[1].0.clone()], "here");
        assert_eq!(&*links[1].1, "https://example.org");
    }

    #[test]
    fn bare_urls_in_formatted_text_are_links_except_in_code() {
        let blocks = html(
            "<p><strong>bold</strong> and https://example.org/rich-1. <code>https://example.org/code</code> <a href=\"https://a.example\">https://b.example</a></p>",
        );
        let p = para(&blocks, 0);
        let links = p.links();
        assert_eq!(links.len(), 2, "{links:?}");
        assert_eq!(&p.text[links[0].0.clone()], "https://example.org/rich-1");
        assert_eq!(&*links[0].1, "https://example.org/rich-1");
        assert_eq!(&*links[1].1, "https://a.example", "an anchor keeps its own target");
        assert!(p.text.contains("rich-1. https://example.org/code"));
    }

    #[test]
    fn bare_domains_in_formatted_text_are_links_except_in_code() {
        let blocks = html(
            "<p>see matrix.org and <code>github.com/noahpro99/morpheus</code> but not <code>main.rs</code></p>",
        );
        let p = para(&blocks, 0);
        let links = p.links();
        assert_eq!(links.len(), 1, "{links:?}");
        assert_eq!(&p.text[links[0].0.clone()], "matrix.org");
        assert_eq!(&*links[0].1, "https://matrix.org");
        assert!(
            p.text.contains("github.com/noahpro99/morpheus"),
            "a code span keeps its text: {}",
            p.text
        );
    }

    #[test]
    fn an_anchor_without_a_target_is_plain_text() {
        let p = &html("<a>nowhere</a>");
        assert!(para(p, 0).links().is_empty());
    }

    #[test]
    fn white_space_collapses_and_breaks_stay() {
        let blocks = html("<p>one \n  two<br>three<br/></p>");
        assert_eq!(para(&blocks, 0).text, "one two\nthree");
    }

    #[test]
    fn paragraphs_quotes_lists_and_code_blocks() {
        let blocks = html(
            "<p>first</p><blockquote><p>quoted</p></blockquote><ul><li>a</li><li>b</li></ul>\
             <ol start=\"3\"><li>c</li></ol><pre><code>let x = 1;\n  y\n</code></pre><hr>",
        );
        assert_eq!(blocks.len(), 6);
        assert_eq!(para(&blocks, 0).text, "first");
        match &blocks[1] {
            Block::Quote(inner) => assert_eq!(para(inner, 0).text, "quoted"),
            other => panic!("{other:?}"),
        }
        match &blocks[2] {
            Block::List {
                ordered,
                start,
                items,
            } => {
                assert!(!ordered);
                assert_eq!(*start, 1);
                assert_eq!(items.len(), 2);
                assert_eq!(text_of(&items[1]), "b");
            }
            other => panic!("{other:?}"),
        }
        match &blocks[3] {
            Block::List { ordered, start, .. } => assert!(*ordered && *start == 3),
            other => panic!("{other:?}"),
        }
        assert_eq!(blocks[4], Block::Pre("let x = 1;\n  y".into()));
        assert_eq!(blocks[5], Block::Rule);
        assert_eq!(text_of(&blocks), "firstquotedabclet x = 1;\n  y");
    }

    #[test]
    fn every_basic_markdown_element_renders() {
        let p = html("<p><strong>b</strong> <em>i</em> <del>s</del> <code>c</code> <a href=\"https://e.org\">t</a></p>");
        let p = para(&p, 0);
        assert!(styled(p, "b").bold && styled(p, "i").italic && styled(p, "s").strike);
        assert!(styled(p, "c").code);
        assert_eq!(p.links().len(), 1);
        for h in 1..=3 {
            let blocks = html(&format!("<h{h}>Head</h{h}><p>x</p>"));
            assert!(styled(para(&blocks, 0), "Head").bold, "h{h}");
        }
        let blocks = html("<pre><code class=\"language-rust\">fn a() {}\n</code></pre>");
        assert_eq!(blocks, vec![Block::Pre("fn a() {}".into())]);
        let blocks = html("<ul>\n<li>a\n<ul>\n<li>b</li>\n</ul>\n</li>\n<li>c</li>\n</ul>");
        match &blocks[0] {
            Block::List { items, .. } => {
                assert_eq!(items.len(), 2);
                assert!(items[0].iter().any(|b| matches!(b, Block::List { .. })), "nested");
            }
            other => panic!("{other:?}"),
        }
        let blocks = html("<blockquote>\n<p>a</p>\n<p>b</p>\n</blockquote>");
        assert!(matches!(&blocks[0], Block::Quote(inner) if inner.len() == 2));
    }

    #[test]
    fn headings_are_bold() {
        let blocks = html("<h2>Title</h2><p>text</p>");
        assert!(styled(para(&blocks, 0), "Title").bold);
        assert!(!styled(para(&blocks, 1), "text").bold);
    }

    #[test]
    fn plain_bodies_find_links_and_keep_line_breaks() {
        let blocks = plain("see https://example.org/x.\nsecond line");
        let p = para(&blocks, 0);
        assert_eq!(p.text, "see https://example.org/x.\nsecond line");
        let links = p.links();
        assert_eq!(links.len(), 1);
        assert_eq!(&p.text[links[0].0.clone()], "https://example.org/x");
        assert_eq!(&*links[0].1, "https://example.org/x");
    }

    #[test]
    fn images_read_as_their_description() {
        let blocks = html("<img src=\"mxc://x/y\" alt=\"a cat\">");
        assert_eq!(para(&blocks, 0).text, "[a cat]");
    }
}

#[cfg(test)]
mod pill_tests {
    use super::is_pill;

    #[test]
    fn people_and_rooms_are_pills_but_messages_and_sites_are_not() {
        assert!(is_pill("https://matrix.to/#/@bob:localhost"));
        assert!(is_pill("https://matrix.to/#/%40bob:localhost"));
        assert!(is_pill("https://matrix.to/#/#random:localhost"));
        assert!(is_pill("https://matrix.to/#/!abc:localhost?via=localhost"));
        assert!(!is_pill("https://matrix.to/#/!abc:localhost/$event"));
        assert!(!is_pill("https://example.org/#/@bob:localhost"));
    }
}

/// A member of a room, to match a typed "@name" against.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Person {
    /// `@name:server`.
    pub id: String,
    /// Their display name in the room.
    pub name: String,
}

/// The room's members as "@name" can write them, built once per member list
/// (a big room has thousands: matching a message must not go through them
/// all, and the timeline matches every row it draws, every frame).
#[derive(Clone, Debug, Default)]
pub struct Mentions {
    people: Vec<Person>,
    /// Every way to write each person (display name, localpart, whole ID),
    /// lower-cased, and whose it is; one that fits two people names neither.
    keys: std::collections::HashMap<String, usize>,
    /// The lengths of those keys in bytes, longest first.
    lengths: Vec<usize>,
}

impl Mentions {
    pub fn new(people: Vec<Person>) -> Self {
        let mut keys: std::collections::HashMap<String, Option<usize>> =
            std::collections::HashMap::new();
        for (n, person) in people.iter().enumerate() {
            let id = person.id.trim_start_matches('@');
            let local = id.split(':').next().unwrap_or(id);
            for key in [person.name.as_str(), local, id] {
                let key = key.trim().to_lowercase();
                if key.is_empty() {
                    continue;
                }
                keys.entry(key)
                    .and_modify(|whose| {
                        if *whose != Some(n) {
                            *whose = None;
                        }
                    })
                    .or_insert(Some(n));
            }
        }
        let keys: std::collections::HashMap<String, usize> = keys
            .into_iter()
            .filter_map(|(key, whose)| Some((key, whose?)))
            .collect();
        let mut lengths: Vec<usize> = keys.keys().map(String::len).collect();
        lengths.sort_unstable_by(|a, b| b.cmp(a));
        lengths.dedup();
        Self {
            people,
            keys,
            lengths,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// The longest key `rest` starts with (not followed by more of a word),
    /// as its length and whose it is.
    fn longest_at(&self, rest: &str) -> Option<(usize, usize)> {
        self.lengths.iter().find_map(|&len| {
            let head = rest.get(..len)?;
            let n = *self.keys.get(&head.to_lowercase())?;
            let after = rest[len..].chars().next();
            (!after.is_some_and(|c| c.is_alphanumeric() || c == '_')).then_some((len, n))
        })
    }
}

/// Plain "@name" in `blocks` (no link, not code) where `name` is a member's
/// display name or the localpart of their ID (or the whole ID), as the
/// longest of them there, and nobody else's: those ranges made mention pills
/// (links to matrix.to, as a client's would have sent). Returns the new
/// blocks and the IDs found, or `None` if there is nothing to change.
pub fn name_mentions(blocks: &[Block], people: &Mentions) -> Option<(Vec<Block>, Vec<String>)> {
    if people.is_empty() {
        return None;
    }
    let mut found = Vec::new();
    let out = mention_blocks(blocks, people, &mut found);
    (!found.is_empty()).then_some((out, found))
}

fn mention_blocks(blocks: &[Block], people: &Mentions, found: &mut Vec<String>) -> Vec<Block> {
    blocks
        .iter()
        .map(|block| match block {
            Block::Para(para) => Block::Para(mention_para(para, people, found)),
            Block::Quote(inner) => Block::Quote(mention_blocks(inner, people, found)),
            Block::List { ordered, start, items } => Block::List {
                ordered: *ordered,
                start: *start,
                items: items
                    .iter()
                    .map(|item| mention_blocks(item, people, found))
                    .collect(),
            },
            other => other.clone(),
        })
        .collect()
}

fn mention_para(para: &Para, people: &Mentions, found: &mut Vec<String>) -> Para {
    let text = &para.text;
    let covered = |at: usize| {
        para.spans
            .iter()
            .any(|s| (s.style.link.is_some() || s.style.code) && s.range.contains(&at))
    };
    let mut out = para.clone();
    let mut at = 0;
    while let Some(found_at) = text[at..].find('@').map(|i| i + at) {
        at = found_at + 1;
        let before = text[..found_at].chars().next_back();
        if before.is_some_and(|c| c.is_alphanumeric() || c == '_') || covered(found_at) {
            continue;
        }
        let Some((len, n)) = people.longest_at(&text[found_at + 1..]) else {
            continue;
        };
        let range = found_at..found_at + 1 + len;
        let id = &people.people[n].id;
        found.push(id.clone());
        out.spans.push(Span {
            range: range.clone(),
            style: Style {
                mention: true,
                link: Some(format!("https://matrix.to/#/{id}").into()),
                ..Style::default()
            },
        });
        at = range.end;
    }
    out.spans.sort_by_key(|s| s.range.start);
    out
}

#[cfg(test)]
mod name_mention_tests {
    use super::*;

    fn people() -> Vec<Person> {
        vec![
            Person { id: "@bob:x".into(), name: "Bob Smith".into() },
            Person { id: "@bobby:x".into(), name: "Bobby".into() },
            Person { id: "@amy:x".into(), name: "Same".into() },
            Person { id: "@ann:x".into(), name: "Same".into() },
        ]
    }

    fn pills(text: &str) -> Vec<String> {
        match name_mentions(&plain(text), &Mentions::new(people())) {
            Some((_, ids)) => ids,
            None => Vec::new(),
        }
    }

    #[test]
    fn names_localparts_and_ids_match_the_longest() {
        assert_eq!(pills("hi @bob."), ["@bob:x"]);
        assert_eq!(pills("hi @Bob Smith!"), ["@bob:x"]);
        assert_eq!(pills("hi @bobby and @bob:x"), ["@bobby:x", "@bob:x"]);
    }

    #[test]
    fn unknown_ambiguous_and_embedded_are_left_alone() {
        assert!(pills("@nobody").is_empty());
        assert!(pills("@same").is_empty());
        assert!(pills("mail me@bob now").is_empty());
        assert!(pills("@bobcat").is_empty());
    }

    /// A big public room's thousands of members: matching every row drawn,
    /// every frame, must stay cheap (#112: the window froze for seconds).
    #[test]
    fn thousands_of_members_match_quickly() {
        let people: Vec<Person> = (0..5000)
            .map(|i| Person {
                id: format!("@user{i:04}:example.org"),
                name: format!("User {i:04}"),
            })
            .collect();
        let started = std::time::Instant::now();
        let mentions = Mentions::new(people);
        let row = plain("thanks @user0042, and @User 4999 too; me@example.org");
        for _ in 0..200 {
            let (_, ids) = name_mentions(&row, &mentions).expect("pills");
            assert_eq!(ids, ["@user0042:example.org", "@user4999:example.org"]);
        }
        let took = started.elapsed();
        assert!(took < std::time::Duration::from_secs(2), "took {took:?}");
    }
}
