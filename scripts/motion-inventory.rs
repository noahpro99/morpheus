//! Motion inventory (#1037): every place the UI can insert, remove, move or restyle a view, found
//! from the code by a script instead of remembered, and a drift test so new UI cannot skip the
//! decision "does this animate?".
//!
//! Std only, like `crates/view-model/src/android_rules.rs`: `rustc` alone builds it, so CI runs it in seconds.
//!
//!   just motion-inventory   rewrite docs/motion-inventory.csv (keeps every classification, new sites start as `new`)
//!   just motion-check       the drift test: fails when the code and the CSV disagree (and checks the trigger cross-check)
//!
//! What counts as a site (heuristics, deliberately wide: a false positive is classified `not-ui`, a miss is a hole):
//! * Compose (apps/android): `if`/`else`/`when` whose branch emits a composable (a line that starts with `Capital(` or
//!   `Capital {`), `items(`/`LazyColumn`/loops that emit, dialogs, sheets, menus and popups, and state-driven modifiers.
//! * SwiftUI (apps/ios): `if`/`else`/`switch` whose branch emits a view, `ForEach`, `.sheet/.overlay/...`, state-driven modifiers.
//! * GPUI (apps/desktop): `.when(`/`.when_some(`, `if`/`match`/`for` whose branch builds an element, `.children(`, lists,
//!   `.then(|| element)`, `deferred`/`anchored`, state-driven style arguments.
//! * Every animation API call (`animate*AsState`, `AnimatedVisibility`, `.transition`, `withAnimation`, `motion::*`, ...) is
//!   a row of kind `animation-api`, status `animated`.
//!
//! A row is identified by platform + file + enclosing function + kind + condition text (+ the n-th such row in the file),
//! never by its line, so edits above a site do not disturb it. `file:line` is refreshed by `just motion-inventory`.
//!
//! Statuses: `animated`, `instant-on-purpose` (the note says why), `todo` (honest gap, #1029), `not-ui` (the heuristic matched
//! something that is not a view change; the note says why), and `new` (found by the script, not classified yet: fails the check).
//!
//! Section 2 of the cross-check is docs/motion-triggers.csv: every event the UI consumes and every user action (the actions
//! of crates/view-model/src/screens.rs, the tappable ids of each platform) per platform maps to a row's `trigger` or is
//! marked `no-visual-change`.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

const PLATFORMS: &[&str] = &["android", "ios", "desktop"];
const STATUSES: &[&str] = &["animated", "instant-on-purpose", "todo", "not-ui", "new"];
const HEADER: &str = "platform,file:line,scope,kind,condition,element,status,trigger,note";
const TRIGGER_HEADER: &str = "type,id,platform,status,via,note";

#[derive(Clone, Debug, PartialEq)]
struct Site {
    platform: &'static str,
    file: String,
    line: usize,
    scope: String,
    kind: &'static str,
    cond: String,
    element: String,
}

impl Site {
    fn key(&self) -> String {
        format!("{}|{}|{}|{}|{}", self.platform, self.file, self.scope, self.kind, self.cond)
    }
}

#[derive(Clone, Debug, Default)]
struct Row {
    platform: String,
    line_ref: String,
    scope: String,
    kind: String,
    cond: String,
    element: String,
    status: String,
    trigger: String,
    note: String,
}

impl Row {
    fn file(&self) -> &str {
        self.line_ref.rsplit_once(':').map(|(f, _)| f).unwrap_or(&self.line_ref)
    }
    fn key(&self) -> String {
        format!("{}|{}|{}|{}|{}", self.platform, self.file(), self.scope, self.kind, self.cond)
    }
}

// ---------------------------------------------------------------------------------------------------------------------------
// Source cleaning: comments blanked, and a second copy with string contents blanked too (for brace matching).

struct Source {
    /// Comments removed, strings kept (columns line up with `skel`).
    code: Vec<String>,
    /// Comments and string contents replaced by spaces / underscores.
    skel: Vec<String>,
}

fn clean(text: &str, platform: &str) -> Source {
    let c: Vec<char> = text.chars().collect();
    let mut code = String::new();
    let mut skel = String::new();
    let (mut i, mut in_str, mut line_c, mut block) = (0, false, false, 0usize);
    let rust = platform == "desktop";
    while i < c.len() {
        let ch = c[i];
        let next = c.get(i + 1).copied().unwrap_or(' ');
        if ch == '\n' {
            line_c = false;
            code.push('\n');
            skel.push('\n');
            i += 1;
            continue;
        }
        if line_c {
            code.push(' ');
            skel.push(' ');
            i += 1;
            continue;
        }
        if block > 0 {
            if ch == '*' && next == '/' {
                block -= 1;
                code.push_str("  ");
                skel.push_str("  ");
                i += 2;
            } else if ch == '/' && next == '*' {
                block += 1;
                code.push_str("  ");
                skel.push_str("  ");
                i += 2;
            } else {
                code.push(' ');
                skel.push(' ');
                i += 1;
            }
            continue;
        }
        if in_str {
            if ch == '\\' && next != '\n' {
                code.push(ch);
                code.push(next);
                skel.push_str("__");
                i += 2;
                continue;
            }
            if ch == '"' {
                in_str = false;
                code.push('"');
                skel.push('"');
            } else {
                code.push(ch);
                skel.push('_');
            }
            i += 1;
            continue;
        }
        if ch == '/' && next == '/' {
            line_c = true;
            code.push_str("  ");
            skel.push_str("  ");
            i += 2;
            continue;
        }
        if ch == '/' && next == '*' {
            block = 1;
            code.push_str("  ");
            skel.push_str("  ");
            i += 2;
            continue;
        }
        if ch == '"' {
            in_str = true;
            code.push('"');
            skel.push('"');
            i += 1;
            continue;
        }
        // A char literal in Rust/Kotlin/Swift can hold a quote or a brace: '"', '{'.
        if ch == '\'' && !rust && next != '\n' && c.get(i + 2) == Some(&'\'') {
            code.push_str(&format!("'{next}'"));
            skel.push_str("'_'");
            i += 3;
            continue;
        }
        if ch == '\'' && rust && c.get(i + 2) == Some(&'\'') && next != '\\' {
            code.push_str(&format!("'{next}'"));
            skel.push_str("'_'");
            i += 3;
            continue;
        }
        code.push(ch);
        skel.push(ch);
        i += 1;
    }
    Source { code: code.lines().map(String::from).collect(), skel: skel.lines().map(String::from).collect() }
}

// ---------------------------------------------------------------------------------------------------------------------------
// Small text helpers (no regex crate).

fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The index of `word` in `s` at a word boundary, from `from`.
fn find_word(s: &str, word: &str, from: usize) -> Option<usize> {
    let mut start = from;
    while let Some(p) = s.get(start..)?.find(word) {
        let at = start + p;
        let before = s[..at].chars().next_back();
        let after = s[at + word.len()..].chars().next();
        if !before.is_some_and(is_ident) && !after.is_some_and(is_ident) {
            return Some(at);
        }
        start = at + word.len();
    }
    None
}

fn squash(s: &str) -> String {
    let mut out = String::new();
    for w in s.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(w);
    }
    if out.chars().count() > 110 {
        let cut: String = out.chars().take(110).collect();
        return format!("{cut}...");
    }
    out
}

/// Position just past the bracket that closes the one at `open` (in the joined text), or the text's end.
fn close_of(s: &str, open: usize) -> usize {
    let b = s.as_bytes();
    let (o, cl) = match b[open] {
        b'(' => (b'(', b')'),
        b'{' => (b'{', b'}'),
        b'[' => (b'[', b']'),
        _ => return open + 1,
    };
    let mut depth = 0i32;
    for (k, &ch) in b.iter().enumerate().skip(open) {
        if ch == o {
            depth += 1;
        } else if ch == cl {
            depth -= 1;
            if depth == 0 {
                return k + 1;
            }
        }
    }
    s.len()
}

/// Joins `lines[from..]` (at most `max` of them) with newlines and returns (text, start offsets of each line).
struct Window {
    text: String,
    starts: Vec<usize>,
}

fn window(lines: &[String], from: usize, max: usize) -> Window {
    let mut text = String::new();
    let mut starts = Vec::new();
    for l in lines.iter().skip(from).take(max) {
        starts.push(text.len());
        text.push_str(l);
        text.push('\n');
    }
    Window { text, starts }
}

// ---------------------------------------------------------------------------------------------------------------------------
// Platform knowledge.

const KT_NOT_VIEWS: &[&str] = &[
    "Modifier", "Color", "Log", "Unit", "Arrangement", "Alignment", "Brush", "TextStyle", "Intent", "Uri", "Dp", "Offset", "Size",
    "Json", "File", "Duration", "Instant", "Regex", "Pair", "Triple", "Throwable", "Exception", "IllegalStateException",
    "IllegalArgumentException", "Result", "Handler", "Looper", "Thread", "Settings", "Build", "Bitmap", "Canvas", "Path",
    "Paint", "Rect", "Matrix", "Locale", "String", "Int", "Long", "Float", "Double", "Boolean", "Screen", "Dispatchers", "Job",
    "CompletableDeferred", "Mutex", "Context", "Bundle", "Toast", "Date", "Calendar", "Timber", "FontWeight", "FontFamily",
    "TextRange", "AnnotatedString", "SpanStyle", "ParagraphStyle", "KeyEvent", "Key", "ImeAction", "KeyboardOptions",
    "KeyboardActions", "PaddingValues", "RoundedCornerShape", "CircleShape", "Shape", "TweenSpec", "SpringSpec",
    "EnterTransition", "ExitTransition", "ComponentName", "PendingIntent", "NotificationCompat", "Notification",
];

const SW_NOT_VIEWS: &[&str] = &[
    "Task", "DispatchQueue", "NotificationCenter", "UIApplication", "Logger", "Haptics", "CATransaction", "Date", "URL",
    "UIImpactFeedbackGenerator", "UINotificationFeedbackGenerator", "UISelectionFeedbackGenerator", "Data", "JSONDecoder",
    "JSONEncoder", "String", "Int", "Double", "Bool", "UUID", "Calendar", "Locale", "Timer", "RunLoop", "Bundle", "ProcessInfo",
    "FileManager", "UserDefaults", "Binding", "CGFloat", "CGSize", "CGPoint", "CGRect", "Animation", "Result", "Array", "Set",
    "Dictionary", "Optional", "Self", "AnyView", "Capsule", "RoundedRectangle", "Circle", "Rectangle", "UnitPoint", "Edge",
    "EdgeInsets", "Alignment", "Font", "Image", "OSLog", "Mirror", "Thread", "Unmanaged", "UIPasteboard", "UIDevice",
    "UIScreen", "UIFont", "UIColor", "UIImage", "Swift", "Foundation", "AVAudioSession", "Dispatch",
];

/// Whether `body` emits a view: a line that starts with one, or (a one-line body `{ Text(x).testID("t") }`, `{ A(); B() }`) a piece of one.
/// The pieces matter: before #1037 the sweep missed every one-line conditional, so changes there had no row.
fn emits(platform: &str, body: &str) -> bool {
    if emits_lines(platform, body) {
        return true;
    }
    if platform == "desktop" {
        return false;
    }
    let pieces: String = body.lines().flat_map(|l| l.split(|c: char| c == '{' || c == ';' || c == '}').map(|p| format!("{}\n", p.trim()))).collect();
    emits_lines(platform, &pieces)
}

fn emits_lines(platform: &str, body: &str) -> bool {
    for line in body.lines() {
        let t = line.trim_start();
        match platform {
            "android" => {
                for pre in ["item {", "item(", "items(", "itemsIndexed(", "stickyHeader", "AnimatedVisibility(", "SettingsGroup"] {
                    if t.starts_with(pre) {
                        return true;
                    }
                }
                if starts_capital_call(t, KT_NOT_VIEWS, false) {
                    return true;
                }
            }
            "ios" => {
                if starts_capital_call(t, SW_NOT_VIEWS, true) || t.starts_with("ForEach") || t.starts_with("Image(") || t.starts_with("Text(") {
                    return true;
                }
                for m in [".sheet(", ".overlay(", ".fullScreenCover(", ".popover(", ".alert(", ".confirmationDialog(", ".background("] {
                    if t.starts_with(m) && !t.starts_with(".background(.") && m != ".background(" {
                        return true;
                    }
                }
            }
            _ => {
                for m in [
                    "div()", "h_flex()", "v_flex()", "svg()", "img(", ".child(", ".children(", "into_any_element", "into_element",
                    "deferred(", "anchored(", "uniform_list(", "list(", "Modal", "button(", "icon(", "avatar(",
                ] {
                    if line.contains(m) {
                        return true;
                    }
                }
            }
        }
    }
    false
}

fn starts_capital_call(t: &str, stop: &[&str], swift: bool) -> bool {
    let t = t.strip_prefix("return ").unwrap_or(t);
    let t = if swift { t.strip_prefix("case ").map(|_| "").unwrap_or(t) } else { t };
    let mut it = t.char_indices();
    let Some((_, c0)) = it.next() else { return false };
    if !c0.is_ascii_uppercase() {
        return false;
    }
    let end = t.find(|c: char| !is_ident(c)).unwrap_or(t.len());
    let name = &t[..end];
    if stop.contains(&name) {
        return false;
    }
    let rest = t[end..].trim_start();
    // Module-style names (`Foo.bar(`) are calls on a namespace, a view only in Swift's `Color.clear` style, which we skip.
    rest.starts_with('(') || rest.starts_with('{') || (swift && rest.starts_with('<'))
}

fn strip_quote_pairs(s: &str) -> String {
    s.to_string()
}

/// The first test tag / accessibility identifier / element id mentioned in `text`.
fn element_id(platform: &str, text: &str) -> String {
    let pats: &[&str] = match platform {
        "android" => &["testTag(\""],
        "ios" => &["testID(\"", "testID(identifier", "accessibilityIdentifier(\"", "accessibilityIdentifier(identifier", "id: \""],
        _ => &[".id(\"", ".id(format!(\"", "ElementId::from(\"", "ElementId::Name(\""],
    };
    let mut best: Option<(usize, String)> = None;
    for p in pats {
        if let Some(at) = text.find(p) {
            let rest = &text[at + p.len()..];
            let val = if p.ends_with('"') {
                rest.split('"').next().unwrap_or("").to_string()
            } else {
                squash(rest.split(')').next().unwrap_or(""))
            };
            if !val.is_empty() && best.as_ref().is_none_or(|(b, _)| at < *b) {
                best = Some((at, val));
            }
        }
    }
    best.map(|(_, v)| strip_quote_pairs(&v)).unwrap_or_default()
}

// ---------------------------------------------------------------------------------------------------------------------------
// Scanner.

struct Scope {
    indent: usize,
    name: String,
}

fn declaration(platform: &str, skel: &str) -> Option<String> {
    let t = skel.trim_start();
    match platform {
        "android" => {
            if let Some(p) = find_word(t, "fun", 0) {
                let rest = t[p + 3..].trim_start();
                let rest = if rest.starts_with('<') { rest[close_angle(rest)..].trim_start() } else { rest };
                let name: String = rest.chars().take_while(|c| is_ident(*c) || *c == '.').collect();
                let name = name.rsplit('.').next().unwrap_or("").to_string();
                if !name.is_empty() && p <= 40 {
                    return Some(name);
                }
            }
            for kw in ["class", "object", "interface"] {
                if let Some(rest) = t.strip_prefix(kw).and_then(|r| r.strip_prefix(' ')).or_else(|| t.split_once(&format!(" {kw} ")).map(|(_, r)| r)) {
                    let name: String = rest.chars().take_while(|c| is_ident(*c)).collect();
                    if !name.is_empty() && !t.contains("::") {
                        return Some(format!("{name}"));
                    }
                }
            }
            None
        }
        "ios" => {
            for kw in ["func", "struct", "class", "enum", "extension", "actor"] {
                if let Some(p) = find_word(t, kw, 0).filter(|p| *p <= 30) {
                    let name: String = t[p + kw.len()..].trim_start().chars().take_while(|c| is_ident(*c)).collect();
                    if !name.is_empty() {
                        return Some(name);
                    }
                }
            }
            for kw in ["var", "let"] {
                if let Some(p) = find_word(t, kw, 0).filter(|p| *p <= 30) {
                    let after = t[p + kw.len()..].trim_start();
                    if after.contains(": some View") || after.contains(": some Scene") {
                        let name: String = after.chars().take_while(|c| is_ident(*c)).collect();
                        return Some(name);
                    }
                }
            }
            None
        }
        _ => {
            if let Some(p) = find_word(t, "fn", 0).filter(|p| *p <= 40) {
                let name: String = t[p + 2..].trim_start().chars().take_while(|c| is_ident(*c)).collect();
                if !name.is_empty() {
                    return Some(name);
                }
            }
            if t.starts_with("impl") {
                let head = t.trim_start_matches("impl").trim_start();
                let head = if head.starts_with('<') { head[close_angle(head)..].trim_start() } else { head };
                let head = head.split(" for ").last().unwrap_or(head);
                let name: String = head.trim_start().chars().take_while(|c| is_ident(*c)).collect();
                if !name.is_empty() {
                    return Some(format!("impl {name}"));
                }
            }
            None
        }
    }
}

fn close_angle(s: &str) -> usize {
    let mut d = 0;
    for (i, c) in s.char_indices() {
        if c == '<' {
            d += 1;
        } else if c == '>' {
            d -= 1;
            if d == 0 {
                return i + 1;
            }
        }
    }
    s.len()
}

fn scopes_for(platform: &str, skel: &[String]) -> Vec<String> {
    let mut stack: Vec<Scope> = Vec::new();
    let mut out = Vec::new();
    for line in skel {
        if !line.trim().is_empty() {
            let ind = indent_of(line);
            if let Some(name) = declaration(platform, line) {
                while stack.last().is_some_and(|s| s.indent >= ind) {
                    stack.pop();
                }
                stack.push(Scope { indent: ind, name });
            } else {
                let t = line.trim_start();
                let closing = t.starts_with(')') || t.starts_with('}') || t.starts_with(']');
                while stack.last().is_some_and(|s| if closing { s.indent > ind } else { s.indent >= ind && false || s.indent > ind }) {
                    stack.pop();
                }
            }
        }
        out.push(stack.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join("."));
    }
    out
}

fn is_literal(arg: &str) -> bool {
    let a = arg.trim();
    a.is_empty()
        || a.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | 'f' | 'F' | '-' | ' ' | '_' | 'd' | 'p' | 'x' | 'e' | 'L'))
        || a.ends_with(".dp") && a[..a.len() - 3].chars().all(|c| c.is_ascii_digit() || c == '.' || c == '-')
        || a.starts_with('.') && !a.contains('(') && !a.contains(' ')
}

fn has_conditional(arg: &str) -> bool {
    find_word(arg, "if", 0).is_some() || arg.contains(" ? ") || find_word(arg, "when", 0).is_some() || find_word(arg, "match", 0).is_some()
}

const STYLE_WORDS: &[&str] = &[
    "alpha", "offset", "scale", "rotat", "opacity", "color", "background", "border", "tint", "size", "height", "width", "padding",
    "elevation", "shape", "frame", "blur", "clip", "weight", "fill", "bg(", "radius",
];

const ANIM_KT: &[&str] = &[
    "AnimatedVisibility", "AnimatedContent", "Crossfade", "animateFloatAsState", "animateColorAsState", "animateDpAsState",
    "animateIntAsState", "animateOffsetAsState", "animateValueAsState", "animateSizeAsState", "animateItem", "updateTransition",
    "Animatable(", "animateContentSize", "rememberInfiniteTransition", "animateIntOffsetAsState", "animateDecay", ".animateTo(",
    "animateScrollTo", "animateScrollToItem", "animateScrollBy", "SharedTransitionLayout", "animateEnterExit", "AnimatedPane",
    "animatedVisibility", "tween(", "spring(", "AnimationSpec", "animateRectAsState", "Transition<", "animateBounds",
];
const ANIM_SW: &[&str] = &[
    ".transition(", ".animation(", "withAnimation", "matchedGeometryEffect", ".contentTransition", ".symbolEffect", "PhaseAnimator",
    "keyframeAnimator", ".navigationTransition", "TimelineView", "withTransaction", ".scrollTransition", "animatableData",
];
const ANIM_RS: &[&str] = &["motion::", "with_animation(", "Animation::new", ".with_animation", "AnimationExt"];

fn anim_call(platform: &str, code: &str) -> Option<String> {
    let list = match platform {
        "android" => ANIM_KT,
        "ios" => ANIM_SW,
        _ => ANIM_RS,
    };
    for a in list {
        if let Some(at) = code.find(a) {
            // `val x = animateFloatAsState(...)`, `.animateItem()`: the call itself is the condition.
            let rest = &code[at..];
            let end = rest.find(|c: char| !(is_ident(c) || c == ':' || c == '.')).unwrap_or(rest.len());
            let name = &rest[..end];
            let name = if name.is_empty() { a.trim_end_matches(['(', '<']) } else { name };
            return Some(name.trim_matches('.').to_string());
        }
    }
    None
}

fn scan_file(platform: &'static str, rel: &str, text: &str) -> Vec<Site> {
    let src = clean(text, platform);
    let scopes = scopes_for(platform, &src.skel);
    let n = src.skel.len();
    let mut sites: Vec<Site> = Vec::new();
    let mut last_if: HashMap<usize, String> = HashMap::new();
    // Names bound to an animate*AsState in a scope (Kotlin) or a `withAnimation` target: styling that reads them is animated.
    let mut animated_names: HashMap<String, BTreeSet<String>> = HashMap::new();
    if platform == "android" {
        for (i, l) in src.skel.iter().enumerate() {
            if l.contains("animate") && l.contains("AsState") {
                if let Some(p) = find_word(l, "val", 0) {
                    let name: String = l[p + 3..].trim_start().chars().take_while(|c| is_ident(*c)).collect();
                    animated_names.entry(scopes[i].clone()).or_default().insert(name);
                }
            }
        }
    }
    for i in 0..n {
        let skel = &src.skel[i];
        let code = &src.code[i];
        if skel.trim().is_empty() {
            continue;
        }
        let scope = scopes[i].clone();
        let w = window(&src.skel, i, 120);
        let wc = window(&src.code, i, 120);
        let push = |kind: &'static str, cond: String, body_start: usize, body_end: usize, extra: &str, sites: &mut Vec<Site>| {
            let ctx_from = i.saturating_sub(2);
            let before = src.code[ctx_from..i].join("\n");
            let body = &wc.text[body_start.min(wc.text.len())..body_end.min(wc.text.len())];
            let mut id = element_id(platform, body);
            if id.is_empty() {
                id = element_id(platform, &format!("{before}\n{extra}"));
            }
            sites.push(Site { platform, file: rel.to_string(), line: i + 1, scope: scope.clone(), kind, cond: squash(&cond), element: id });
        };

        // ---- animation APIs: one row per call. Their enclosing statements still get rows of their own below.
        if let Some(call) = anim_call(platform, code) {
            // The animation spec helpers (`tween(`, `spring(`) alone are an argument of another call on the same line: skip those.
            let helper = matches!(call.as_str(), "tween" | "spring" | "AnimationSpec" | "Transition");
            if !helper {
                let id = element_id(platform, &format!("{}\n{}", src.code[i.saturating_sub(2)..=i].join("\n"), w.text.lines().take(6).collect::<Vec<_>>().join("\n")));
                sites.push(Site { platform, file: rel.to_string(), line: i + 1, scope: scope.clone(), kind: "animation-api", cond: squash(&call), element: id });
            }
        }

        // ---- if / else if / else
        if let Some(found) = find_if(platform, skel) {
            let (cond, body_range) = if_parts(platform, &w, skel, found);
            if let Some((bs, be)) = body_range {
                let body = &w.text[bs..be];
                if emits(platform, body) {
                    // A bare `if` in Kotlin/Swift/Rust that only wraps a body: one row per link of the chain.
                    push("cond-insert", cond.clone(), bs, be, "", &mut sites);
                }
                last_if.insert(indent_of(skel), cond.clone());
            }
        } else if let Some(at) = find_word(skel, "else", 0) {
            // A bare `else`: the branch of the nearest `if` at this indent.
            let after = skel[at + 4..].trim_start();
            if !after.starts_with("if") {
                let range = branch_after(&w, skel, at + 4, platform);
                if let Some((bs, be)) = range {
                    let body = &w.text[bs..be];
                    if emits(platform, body) {
                        let head = last_if.get(&indent_of(skel)).cloned().unwrap_or_else(|| "?".into());
                        push("cond-insert", format!("else of {head}"), bs, be, "", &mut sites);
                    }
                }
            }
        }

        // ---- Kotlin `x?.let { Composable }`: the same conditional insert as `if (x != null)` (#1037: the sweep missed these).
        if platform == "android" {
            for pat in ["?.let {", "?.let{", "?.run {", "?.also {"] {
                if let Some(at) = skel.find(pat) {
                    let open = at + pat.len() - 1;
                    let close = close_of(&w.text, open);
                    let body = &w.text[open..close.min(w.text.len())];
                    if emits(platform, body) {
                        let recv = code[..at].trim_end().rsplit(|c: char| c == ' ' || c == '(' || c == '{').next().unwrap_or("").to_string();
                        push("cond-insert", format!("{recv}{}", pat.trim_end_matches(['{', ' '])), open, close, "", &mut sites);
                    }
                }
            }
        }

        // ---- switches: when / switch / match
        let sw = match platform {
            "android" => find_word(skel, "when", 0).filter(|_| {
                let t = skel.trim_start();
                t.starts_with("when") || t.contains("= when") || t.contains("-> when") || t.contains("(when")
            }),
            "ios" => find_word(skel, "switch", 0).filter(|_| skel.trim_start().starts_with("switch ")),
            _ => find_word(skel, "match", 0).filter(|at| {
                let t = skel.trim_start();
                (t.starts_with("match ") || t.starts_with("let ") || t.starts_with("=> match") || t[..].contains("= match ") || t.contains("(match ")) && skel[*at..].contains('{') || *at == skel.len()
            }),
        };
        if let Some(at) = sw {
            let after = &w.text[at..];
            if let Some(open) = after.find('{') {
                // subject
                let head = &wc.text[at..at + open];
                let subject = head.trim_start_matches(|c: char| is_ident(c)).trim().trim().to_string();
                let subject = match subject.strip_prefix('(').and_then(|s| s.strip_suffix(')')) { Some(s) if platform == "android" => s.trim().to_string(), _ => subject };
                let close = close_of(&w.text, at + open);
                let body = &w.text[at + open..close.min(w.text.len())];
                if emits(platform, body) {
                    let subject = if subject.is_empty() { "(conditions)".to_string() } else { subject };
                    push("switch", subject, at + open, close, "", &mut sites);
                }
            }
        }

        // ---- loops that emit
        let lp = match platform {
            "android" => find_word(skel, "for", 0).filter(|_| skel.trim_start().starts_with("for (")).map(|_| "for"),
            "desktop" => find_word(skel, "for", 0).filter(|_| skel.trim_start().starts_with("for ")).map(|_| "for"),
            _ => None,
        };
        if let Some(kw) = lp {
            let at = skel.find(kw).unwrap();
            if let Some(open) = w.text[at..].find('{') {
                let head = &wc.text[at..at + open];
                let close = close_of(&w.text, at + open);
                let body = &w.text[at + open..close.min(w.text.len())];
                if emits(platform, body) {
                    push("list", head.trim().to_string(), at + open, close, "", &mut sites);
                }
            }
        }
        if platform == "android" || platform == "ios" {
            let foreach = if platform == "android" { [".forEach {", ".forEachIndexed {", ".map {"].as_slice() } else { [".forEach {", ".map {"].as_slice() };
            for pat in foreach {
                if let Some(at) = skel.find(pat) {
                    let open = at + pat.len() - 1;
                    let close = close_of(&w.text, open);
                    let body = &w.text[open..close.min(w.text.len())];
                    if emits(platform, body) {
                        let recv = code[..at].trim().rsplit(|c: char| c == ' ' || c == '(').next().unwrap_or("").to_string();
                        push("list", format!("{recv}{pat}"), open, close, "", &mut sites);
                    }
                }
            }
        }

        // ---- lists, per platform
        match platform {
            "android" => {
                for pat in ["items(", "itemsIndexed(", "LazyColumn(", "LazyRow(", "LazyVerticalGrid(", "LazyHorizontalGrid(", "LazyVerticalStaggeredGrid(", "HorizontalPager(", "VerticalPager(", "FlowRow(", "FlowColumn("] {
                    if let Some(at) = find_word(skel, pat.trim_end_matches('('), 0).filter(|a| skel[*a..].starts_with(pat) && !skel[..*a].trim_end().ends_with("fun")) {
                        let open = at + pat.len() - 1;
                        let close = close_of(&w.text, open);
                        let arg = first_arg(&wc.text[open + 1..close.saturating_sub(1).max(open + 1)]);
                        let cond = if pat.starts_with("items") { format!("{}{}", pat, arg) } else { pat.to_string() };
                        let after_close = close.min(w.text.len());
                        let end = w.text[after_close..].find('}').map(|p| after_close + p + 1).unwrap_or(after_close);
                        push("list", cond, after_close, (after_close + 900).min(w.text.len()).max(end.min(w.text.len())), "", &mut sites);
                    }
                }
                for pat in ["ModalBottomSheet(", "AlertDialog(", "BasicAlertDialog(", "Popup(", "DropdownMenu(", "ExposedDropdownMenu(", "Dialog(", "SnackbarHost(", "Snackbar(", "ModalNavigationDrawer(", "BottomSheetScaffold(", "DatePickerDialog(", "TimePickerDialog(", "ModalDrawerSheet(", "PlainTooltip(", "TooltipBox("] {
                    if let Some(at) = find_word(skel, pat.trim_end_matches('('), 0).filter(|a| skel[*a..].starts_with(pat) && !skel[..*a].trim_end().ends_with("fun")) {
                        let _ = at;
                        push("overlay", pat.trim_end_matches('(').to_string(), w.starts[0], w.text.len().min(900), "", &mut sites);
                    }
                }
            }
            "ios" => {
                if let Some(at) = skel.find("ForEach(") {
                    let open = at + 7;
                    let close = close_of(&w.text, open);
                    let arg = first_arg(&wc.text[open + 1..close.saturating_sub(1).max(open + 1)]);
                    push("list", format!("ForEach({arg}"), close, (close + 700).min(w.text.len()), "", &mut sites);
                }
                for pat in [".sheet(", ".fullScreenCover(", ".popover(", ".alert(", ".confirmationDialog(", ".overlay(", ".navigationDestination(", ".contextMenu", ".fileImporter(", ".photosPicker(", ".toolbar {", ".safeAreaInset(", ".inspector("] {
                    if let Some(at) = skel.find(pat) {
                        let open = at + pat.len() - 1;
                        let (arg, end) = if skel[open..].starts_with('(') {
                            let c = close_of(&w.text, open);
                            (first_arg(&wc.text[open + 1..c.saturating_sub(1).max(open + 1)]), c)
                        } else {
                            (String::new(), open + 1)
                        };
                        let cond = format!("{}{}", pat.trim_start_matches('.').trim_end_matches(['(', ' ', '{']), if arg.is_empty() { String::new() } else { format!(" {arg}") });
                        push("overlay", cond, end, (end + 600).min(w.text.len()), "", &mut sites);
                    }
                }
                if skel.trim_start().starts_with("NavigationLink") || skel.trim_start().starts_with("Menu(") || skel.trim_start().starts_with("Menu {") {
                    let cond = skel.trim().chars().take(40).collect::<String>();
                    push("overlay", cond, 0, w.text.len().min(600), "", &mut sites);
                }
            }
            _ => {
                if let Some(at) = skel.find(".when(").or_else(|| skel.find(".when_some(")) {
                    let some = skel[at..].starts_with(".when_some(");
                    let open = at + if some { 10 } else { 5 } + 1 - 1;
                    let open = w.text[open..].find('(').map(|p| open + p).unwrap_or(open);
                    let close = close_of(&w.text, open);
                    let inner = &wc.text[open + 1..close.saturating_sub(1).max(open + 1)];
                    let cond = first_arg(inner);
                    let rest = &w.text[open + 1..close.saturating_sub(1).max(open + 1)];
                    let kind = if emits(platform, &rest[cond.len().min(rest.len())..]) { "cond-insert" } else { "style-state" };
                    push(kind, format!("{}{}", if some { "some " } else { "" }, cond), open, close, "", &mut sites);
                }
                if let Some(at) = skel.find(".children(") {
                    let open = at + 9;
                    let close = close_of(&w.text, open);
                    let arg = first_arg(&wc.text[open + 1..close.saturating_sub(1).max(open + 1)]);
                    if !(arg.starts_with('[') || arg.starts_with("vec![")) {
                        push("list", format!(".children({arg})"), open, close, "", &mut sites);
                    }
                }
                for pat in ["uniform_list(", "deferred(", "anchored(", "list("] {
                    if let Some(at) = find_word(skel, pat.trim_end_matches('('), 0).filter(|a| skel[*a..].starts_with(pat) && !skel[..*a].trim_end().ends_with("fn")) {
                        let open = at + pat.len() - 1;
                        let close = close_of(&w.text, open);
                        let arg = first_arg(&wc.text[open + 1..close.saturating_sub(1).max(open + 1)]);
                        let kind = if pat == "deferred(" || pat == "anchored(" { "overlay" } else { "list" };
                        push(kind, format!("{pat}{arg}"), open, close, "", &mut sites);
                    }
                }
                for pat in [".then(||", ".then_some("] {
                    if let Some(at) = skel.find(pat) {
                        let open = at + pat.len() - 1;
                        let open = if skel[open..].starts_with('(') { open } else { w.text[open..].find('(').map(|p| open + p).unwrap_or(open) };
                        let close = close_of(&w.text, open.min(w.text.len() - 1));
                        let body = &w.text[at..close.min(w.text.len())];
                        if emits(platform, body) {
                            let recv: String = code[..at].trim().chars().rev().take(70).collect::<Vec<_>>().into_iter().rev().collect();
                            push("cond-insert", format!("{}{}", recv.trim(), pat), at, close, "", &mut sites);
                        }
                    }
                }
                if code.contains("Option<AnyElement>") {
                    let name: String = code
                        .split_once("let ")
                        .map(|(_, r)| r.trim_start_matches("mut ").chars().take_while(|c| is_ident(*c)).collect())
                        .unwrap_or_default();
                    push("cond-insert", format!("Option<AnyElement> {name}"), 0, w.text.len().min(600), "", &mut sites);
                }
            }
        }

        // ---- state-driven styling
        for (m, wide) in style_calls(platform) {
            let mut from = 0;
            while let Some(p) = skel[from..].find(m) {
                let at = from + p;
                from = at + m.len();
                if platform == "android" && at > 0 && is_ident(skel[..at].chars().next_back().unwrap_or(' ')) && !m.starts_with('.') {
                    continue;
                }
                let open = at + m.len() - 1;
                if !skel[open..].starts_with('(') {
                    continue;
                }
                let close = close_of(&w.text, open);
                let arg = squash(&wc.text[open + 1..close.saturating_sub(1).max(open + 1)]);
                let cond_arg = has_conditional(&arg);
                if is_literal(&arg) || (!cond_arg && !wide) {
                    continue;
                }
                if platform == "desktop" && !cond_arg {
                    continue;
                }
                let ids = idents(&arg);
                let animated = animated_names.get(&scope).is_some_and(|set| ids.iter().any(|x| set.contains(x)));
                let cond = format!("{}({})", m.trim_start_matches('.').trim_end_matches('('), arg);
                let kind = if animated { "style-state-animated" } else { "style-state" };
                let _ = kind;
                push("style-state", cond, open, close, "", &mut sites);
            }
        }
        // Inline conditionals feeding a colour/size/alpha-named binding: `color = if (x) a else b`, `val alpha = if ...`.
        if platform != "desktop" {
            if let Some(eq) = skel.find("= if ").or_else(|| skel.find("= when ")).or_else(|| skel.find("(if (")).or_else(|| skel.find(", if (")) {
                let lower = skel[..eq].to_ascii_lowercase();
                if STYLE_WORDS.iter().any(|s| lower.contains(s)) && !sites.last().is_some_and(|l| l.line == i + 1 && l.kind == "style-state") {
                    let cond = squash(&wc.text[..wc.text.find('\n').unwrap_or(wc.text.len())]);
                    if !cond.starts_with("if ") && !cond.starts_with("if(") && !is_import_like(&cond) {
                        push("style-state", cond, 0, w.text.find('\n').unwrap_or(0), "", &mut sites);
                    }
                }
            }
        } else if let Some(eq) = skel.find("(if ") {
            let lower = skel[..eq].to_ascii_lowercase();
            let rest = skel[eq..].to_ascii_lowercase();
            if (STYLE_WORDS.iter().any(|s| lower.contains(s)) || STYLE_WORDS.iter().any(|s| rest.contains(s))) && !skel.contains(".bg(") {
                let cond = squash(&wc.text[..wc.text.find('\n').unwrap_or(wc.text.len())]);
                push("style-state", cond, 0, 0, "", &mut sites);
            }
        }
    }
    dedupe_same_line(sites)
}

fn is_import_like(s: &str) -> bool {
    s.starts_with("import ") || s.starts_with("use ")
}

fn idents(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in s.chars().chain(std::iter::once(' ')) {
        if is_ident(c) {
            cur.push(c);
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    out
}

fn style_calls(platform: &str) -> Vec<(&'static str, bool)> {
    match platform {
        // (call, any non-literal argument counts)
        "android" => vec![(".alpha(", true), (".offset(", true), (".scale(", true), (".rotate(", true), ("graphicsLayer", false), (".size(", false), (".height(", false), (".width(", false), (".background(", false), (".border(", false)],
        "ios" => vec![(".opacity(", true), (".offset(", true), (".scaleEffect(", true), (".rotationEffect(", true), (".frame(", false), (".foregroundStyle(", false), (".background(", false), (".blur(", true), (".padding(", false), (".fill(", false), (".foregroundColor(", false), (".tint(", false)],
        _ => vec![(".opacity(", false), (".bg(", false), (".text_color(", false), (".border_color(", false), (".w(", false), (".h(", false), (".size(", false), (".min_h(", false), (".max_h(", false), (".mt(", false), (".mb(", false), (".ml(", false), (".mr(", false), (".top(", false), (".bottom(", false), (".left(", false), (".right(", false), (".p(", false), (".px(", false), (".py(", false), (".gap(", false)],
    }
}

fn first_arg(inner: &str) -> String {
    let mut depth = 0i32;
    let mut end = inner.len();
    for (i, c) in inner.char_indices() {
        match c {
            '(' | '[' | '{' | '<' if c != '<' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            ',' if depth == 0 => {
                end = i;
                break;
            }
            _ => {}
        }
    }
    squash(&inner[..end])
}

/// Finds an `if` that starts a conditional: (position, is_else_if). Skips `#if`, `guard`, and `if` inside `else if` duplicates.
fn find_if(platform: &str, skel: &str) -> Option<usize> {
    let mut from = 0;
    while let Some(at) = find_word(skel, "if", from) {
        from = at + 2;
        if skel[..at].ends_with('#') {
            continue;
        }
        let after = &skel[at + 2..];
        if platform == "android" && !after.starts_with(" (") && !after.starts_with('(') {
            continue;
        }
        if after.starts_with('=') || after.starts_with(':') || after.starts_with(',') {
            continue;
        }
        // An `if` that opens an expression that continues in a modifier (`.alpha(if ...`) is a style site, not an insertion.
        let before = skel[..at].trim_end();
        let t = skel.trim_start();
        let statement_start = t.starts_with("if") || t.starts_with("} else if") || t.starts_with("else if") || before.ends_with("else") || before.ends_with("->") || before.ends_with("=>") || before.ends_with("= ") || before.ends_with('=') || before.ends_with("return") || before.ends_with('(') || before.ends_with("{") || before.ends_with("try") || before.ends_with("in") || before.ends_with(';');
        if statement_start {
            return Some(at);
        }
    }
    None
}

/// The condition text and the byte range of the branch body (within the window) for the `if` at `at`.
fn if_parts(platform: &str, w: &Window, skel: &str, at: usize) -> (String, Option<(usize, usize)>) {
    let first = w.text.lines().next().unwrap_or("");
    let _ = first;
    let base = at; // the first line starts at 0 in the window
    let after = at + 2;
    let text = &w.text;
    if platform == "android" {
        let open = text[after..].find('(').map(|p| after + p).unwrap_or(after);
        let close = close_of(text, open);
        let cond = squash(&text[open + 1..close.saturating_sub(1).max(open + 1)]);
        let rest = text[close..].trim_start();
        let rest_off = text.len() - rest.len();
        if rest.starts_with('{') {
            let end = close_of(text, rest_off);
            return (cond, Some((rest_off, end)));
        }
        // single statement, to the end of its balanced parens/lines
        let end = statement_end(text, rest_off);
        return (cond, Some((rest_off, end)));
    }
    // Swift / Rust: the condition runs to the `{` at depth 0.
    let mut depth = 0i32;
    let mut open = None;
    for (i, c) in text[after..].char_indices() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            '{' if depth == 0 => {
                open = Some(after + i);
                break;
            }
            _ => {}
        }
        if i > 600 {
            break;
        }
    }
    let _ = (base, skel);
    match open {
        Some(o) => {
            let cond = squash(&text[after..o]);
            let end = close_of(text, o);
            (cond, Some((o, end)))
        }
        None => (squash(&text[after..after.min(text.len())]), None),
    }
}

fn statement_end(text: &str, from: usize) -> usize {
    let mut depth = 0i32;
    let b = text.as_bytes();
    let mut k = from;
    while k < b.len() {
        match b[k] {
            b'(' | b'{' | b'[' => depth += 1,
            b')' | b'}' | b']' => depth -= 1,
            b'\n' if depth <= 0 => {
                // continuation lines: a following line starting with `.`/`?:`/`else` continues the statement
                let nxt = text[k + 1..].trim_start();
                if !(nxt.starts_with('.') || nxt.starts_with("?:") || nxt.starts_with("else")) {
                    return k;
                }
            }
            _ => {}
        }
        if depth < 0 {
            return k;
        }
        k += 1;
    }
    text.len()
}

fn branch_after(w: &Window, skel: &str, at: usize, platform: &str) -> Option<(usize, usize)> {
    let _ = (skel, platform);
    let rest = w.text[at..].trim_start();
    let off = w.text.len() - rest.len();
    if rest.starts_with('{') {
        Some((off, close_of(&w.text, off)))
    } else if platform == "android" {
        Some((off, statement_end(&w.text, off)))
    } else {
        None
    }
}

/// Two rows from one line with the same key (e.g. a style call found twice) collapse; the key already carries the text.
fn dedupe_same_line(sites: Vec<Site>) -> Vec<Site> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for s in sites {
        if seen.insert((s.line, s.kind, s.cond.clone())) {
            out.push(s);
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------------------------------------
// Files.

fn walk(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = rd.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            walk(&p, ext, out);
        } else if p.extension().is_some_and(|e| e == ext) {
            out.push(p);
        }
    }
}

fn rel(root: &Path, p: &Path) -> String {
    p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/")
}

fn scan_all(root: &Path) -> Vec<Site> {
    let mut sites = Vec::new();
    let mut files = Vec::new();
    walk(&root.join("apps/android/app/src/main/kotlin"), "kt", &mut files);
    for f in &files {
        sites.extend(scan_file("android", &rel(root, f), &fs::read_to_string(f).unwrap_or_default()));
    }
    let mut files = Vec::new();
    walk(&root.join("apps/ios/Morpheus"), "swift", &mut files);
    for f in &files {
        sites.extend(scan_file("ios", &rel(root, f), &fs::read_to_string(f).unwrap_or_default()));
    }
    let mut files = Vec::new();
    walk(&root.join("apps/desktop/src"), "rs", &mut files);
    for f in &files {
        let r = rel(root, f);
        if r.starts_with("apps/desktop/src/e2e/") {
            continue;
        }
        sites.extend(scan_file("desktop", &r, &fs::read_to_string(f).unwrap_or_default()));
    }
    sites
}

// ---------------------------------------------------------------------------------------------------------------------------
// CSV.

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn csv_parse(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let (mut row, mut cur, mut quoted) = (Vec::new(), String::new(), false);
    let mut it = text.chars().peekable();
    while let Some(c) = it.next() {
        if quoted {
            if c == '"' {
                if it.peek() == Some(&'"') {
                    cur.push('"');
                    it.next();
                } else {
                    quoted = false;
                }
            } else {
                cur.push(c);
            }
        } else {
            match c {
                '"' => quoted = true,
                ',' => row.push(std::mem::take(&mut cur)),
                '\n' => {
                    row.push(std::mem::take(&mut cur));
                    rows.push(std::mem::take(&mut row));
                }
                '\r' => {}
                _ => cur.push(c),
            }
        }
    }
    if !cur.is_empty() || !row.is_empty() {
        row.push(cur);
        rows.push(row);
    }
    rows
}

fn read_rows(path: &Path) -> Vec<Row> {
    let Ok(text) = fs::read_to_string(path) else { return Vec::new() };
    let mut it = csv_parse(&text).into_iter();
    it.next(); // header
    it.filter(|r| r.len() >= 9)
        .map(|r| Row { platform: r[0].clone(), line_ref: r[1].clone(), scope: r[2].clone(), kind: r[3].clone(), cond: r[4].clone(), element: r[5].clone(), status: r[6].clone(), trigger: r[7].clone(), note: r[8].clone() })
        .collect()
}

fn write_rows(path: &Path, rows: &[Row]) {
    let mut out = String::from(HEADER);
    out.push('\n');
    for r in rows {
        let f = [&r.platform, &r.line_ref, &r.scope, &r.kind, &r.cond, &r.element, &r.status, &r.trigger, &r.note];
        out.push_str(&f.iter().map(|s| csv_field(s)).collect::<Vec<_>>().join(","));
        out.push('\n');
    }
    fs::write(path, out).unwrap();
}

/// New rows for `sites`, each taking the classification of the existing row with the same key (n-th with n-th).
fn merge(sites: &[Site], old: &[Row]) -> (Vec<Row>, usize, usize) {
    let mut pool: BTreeMap<String, Vec<&Row>> = BTreeMap::new();
    for r in old {
        pool.entry(r.key()).or_default().push(r);
    }
    for v in pool.values_mut() {
        v.reverse();
    }
    let mut rows = Vec::new();
    let mut added = 0;
    for s in sites {
        let prev = pool.get_mut(&s.key()).and_then(|v| v.pop());
        let (status, trigger, note) = match prev {
            Some(p) => (p.status.clone(), p.trigger.clone(), p.note.clone()),
            None if s.kind == "animation-api" => ("animated".into(), String::new(), "uses the animation API".into()),
            None => {
                added += 1;
                ("new".into(), String::new(), String::new())
            }
        };
        rows.push(Row {
            platform: s.platform.into(),
            line_ref: format!("{}:{}", s.file, s.line),
            scope: s.scope.clone(),
            kind: s.kind.into(),
            cond: s.cond.clone(),
            element: s.element.clone(),
            status,
            trigger,
            note,
        });
    }
    let removed: usize = pool.values().map(|v| v.len()).sum();
    (rows, added, removed)
}

// ---------------------------------------------------------------------------------------------------------------------------
// Section 2: the trigger cross-check. docs/motion-triggers.csv: type,id,platform,status,via,note.
//   type: event | action | screen-item | ui-id
//   status: covered (a row of the platform lists `via` in its trigger column) | no-visual-change (note says why) | gap (no row yet: a todo)

#[derive(Clone, Debug, Default)]
struct Trigger {
    ty: String,
    id: String,
    platform: String,
    status: String,
    via: String,
    note: String,
}

fn read_triggers(path: &Path) -> Vec<Trigger> {
    let Ok(text) = fs::read_to_string(path) else { return Vec::new() };
    let mut it = csv_parse(&text).into_iter();
    it.next();
    it.filter(|r| r.len() >= 6).map(|r| Trigger { ty: r[0].clone(), id: r[1].clone(), platform: r[2].clone(), status: r[3].clone(), via: r[4].clone(), note: r[5].clone() }).collect()
}

fn write_triggers(path: &Path, rows: &[Trigger]) {
    let mut out = String::from(TRIGGER_HEADER);
    out.push('\n');
    for r in rows {
        let f = [&r.ty, &r.id, &r.platform, &r.status, &r.via, &r.note];
        out.push_str(&f.iter().map(|s| csv_field(s)).collect::<Vec<_>>().join(","));
        out.push('\n');
    }
    fs::write(path, out).unwrap();
}

/// Events the UI consumes: these are curated (they come from the core's diff and event types, listed in docs/motion-triggers.md
/// of the file's header comment in the CSV notes), and the check keeps every one on every platform.
const EVENTS: &[&str] = &[
    "ev:timeline.append", "ev:timeline.prepend", "ev:timeline.insert", "ev:timeline.set", "ev:timeline.remove", "ev:timeline.reset",
    "ev:timeline.local-echo", "ev:timeline.send-state", "ev:roomlist.insert", "ev:roomlist.remove", "ev:roomlist.reorder",
    "ev:roomlist.unread", "ev:roomlist.reset", "ev:members.change", "ev:typing", "ev:receipts", "ev:reactions", "ev:edits",
    "ev:redactions", "ev:threads", "ev:pins", "ev:presence", "ev:unread-counts", "ev:call.participants", "ev:call.speaking",
    "ev:call.mute", "ev:call.state", "ev:connection-state", "ev:toast", "ev:error", "ev:link-preview", "ev:media-arrival",
    "ev:profile-change", "ev:invites", "ev:verification", "ev:sync-state", "ev:theme-change", "ev:resize",
];

/// User action classes (curated): what a person can do, however each platform exposes it. Every class is listed for every platform.
const ACTIONS: &[&str] = &[
    "do:send-message", "do:type-in-composer", "do:edit-message", "do:delete-message", "do:reply", "do:react", "do:open-thread", "do:pin",
    "do:attach-file", "do:open-page", "do:open-sheet", "do:open-menu", "do:open-dialog", "do:dismiss", "do:toggle-setting",
    "do:change-setting", "do:select-room", "do:switch-server", "do:switch-account", "do:sign-in", "do:sign-out", "do:search",
    "do:scroll", "do:drag-reorder", "do:context-menu", "do:copy", "do:start-call", "do:leave-call", "do:call-controls",
    "do:mute-toggle", "do:navigate-back", "do:hover", "do:press", "do:resize", "do:keyboard-shortcut", "do:open-palette",
    "do:open-media", "do:open-profile", "do:create-room", "do:invite", "do:accept-invite", "do:verify", "do:screen-item",
    "do:expand-collapse", "do:select-text", "do:jump-to-latest", "do:emoji-picker",
];

/// Action tokens derived from code: (id, type) per platform. Screens items from screens.rs for all platforms, tappable ids per platform.
fn derive_actions(root: &Path) -> Vec<(String, &'static str, &'static str)> {
    let mut out: Vec<(String, &'static str, &'static str)> = Vec::new();
    let screens = fs::read_to_string(root.join("crates/view-model/src/screens.rs")).unwrap_or_default();
    let src = clean(&screens, "desktop");
    let mut ids = BTreeSet::new();
    let mut cmds = BTreeSet::new();
    for l in &src.code {
        for f in ["item(\"", "row(\"", "toggle(\"", "command(\""] {
            let mut from = 0;
            while let Some(p) = l[from..].find(f) {
                let at = from + p;
                from = at + f.len();
                let before = l[..at].chars().next_back();
                if before.is_some_and(is_ident) {
                    continue;
                }
                let id: String = l[at + f.len()..].split('"').next().unwrap_or("").into();
                if !id.is_empty() {
                    ids.insert(id);
                }
            }
        }
        for f in ["Action::Command(\"", "Action::ConfirmCommand(\"", "Action::Page(\"", "Action::Sheet(\""] {
            let mut from = 0;
            while let Some(p) = l[from..].find(f) {
                let at = from + p;
                from = at + f.len();
                let kind = f.trim_start_matches("Action::").split('(').next().unwrap_or("");
                let name: String = l[at + f.len()..].split('"').next().unwrap_or("").into();
                if !name.is_empty() {
                    cmds.insert(format!("{kind}:{name}"));
                }
            }
        }
    }
    for p in PLATFORMS {
        for id in &ids {
            out.push((format!("act:screen-item:{id}"), "screen-item", p));
        }
        for c in &cmds {
            out.push((format!("act:screen-action:{c}"), "action", p));
        }
    }
    // Tappable ids per platform: an id in a call that also has a click handler on the same or the next lines.
    for (plat, dir, ext, tap) in [
        ("android", "apps/android/app/src/main/kotlin", "kt", ["onClick", "clickable", "onLongClick", "Button(", "IconButton(", "onCheckedChange", "Switch(", "onValueChange"].as_slice()),
        ("ios", "apps/ios/Morpheus", "swift", ["Button", "onTapGesture", "Toggle(", "NavigationLink", "action:", "onLongPressGesture"].as_slice()),
        ("desktop", "apps/desktop/src", "rs", ["on_click", "on_mouse_down", "on_mouse_up", "on_action", "on_key_down", "on_toggle", "button("].as_slice()),
    ] {
        let mut files = Vec::new();
        walk(&root.join(dir), ext, &mut files);
        let mut found = BTreeSet::new();
        for f in files {
            let r = rel(root, &f);
            if r.starts_with("apps/desktop/src/e2e/") {
                continue;
            }
            let text = fs::read_to_string(&f).unwrap_or_default();
            let src = clean(&text, plat);
            for (i, l) in src.code.iter().enumerate() {
                let id = element_id(plat, l);
                if id.is_empty() {
                    continue;
                }
                let lo = i.saturating_sub(6);
                let hi = (i + 7).min(src.code.len());
                let near = src.code[lo..hi].join("\n");
                if tap.iter().any(|t| near.contains(t)) {
                    found.insert(normalise_id(&id));
                }
            }
        }
        for id in found {
            out.push((format!("ui:{id}"), "ui-id", plat));
        }
    }
    out.sort();
    out.dedup();
    out
}

fn normalise_id(id: &str) -> String {
    // Dynamic ids collapse to their static prefix: `room-{}` / `room-\(id)` / `room-${id}` -> `room-*`.
    let cut = id.find(['{', '\\', '$']).unwrap_or(id.len());
    let base = &id[..cut];
    if cut < id.len() {
        format!("{base}*")
    } else {
        base.to_string()
    }
}

/// What a row stands for: the triggers it cites, and its own element id (`ui:<id>`), which covers that tappable id.
fn row_tokens(r: &Row) -> BTreeSet<String> {
    let mut t = trigger_tokens(&r.trigger);
    if !r.element.is_empty() {
        t.insert(format!("ui:{}", normalise_id(&r.element)));
    }
    t
}

fn trigger_tokens(trigger: &str) -> BTreeSet<String> {
    trigger.split(';').map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect()
}

fn check_triggers(root: &Path, rows: &[Row], problems: &mut Vec<String>) {
    let path = root.join("docs/motion-triggers.csv");
    let trig = read_triggers(&path);
    if trig.is_empty() {
        problems.push("docs/motion-triggers.csv is missing or empty (run `just motion-inventory`)".into());
        return;
    }
    let mut by_plat: HashMap<&str, BTreeSet<String>> = HashMap::new();
    for r in rows {
        for t in row_tokens(r) {
            by_plat.entry(match r.platform.as_str() { "android" => "android", "ios" => "ios", _ => "desktop" }).or_default().insert(t);
        }
    }
    let listed: BTreeSet<(String, String)> = trig.iter().map(|t| (t.id.clone(), t.platform.clone())).collect();
    // 1. Every event and derived action is listed for every platform it applies to.
    for ev in EVENTS.iter().chain(ACTIONS) {
        for p in PLATFORMS {
            if !listed.contains(&(ev.to_string(), p.to_string())) {
                problems.push(format!("trigger {ev} has no entry for {p} in docs/motion-triggers.csv"));
            }
        }
    }
    for (id, _, p) in derive_actions(root) {
        if !listed.contains(&(id.clone(), p.to_string())) {
            problems.push(format!("action {id} ({p}) has no entry in docs/motion-triggers.csv (run `just motion-inventory`)"));
        }
    }
    let derived: BTreeSet<(String, String)> = derive_actions(root).into_iter().map(|(i, _, p)| (i, p.to_string())).collect();
    for t in &trig {
        if t.ty == "event" || t.ty == "action-class" {
            if !EVENTS.contains(&t.id.as_str()) && !ACTIONS.contains(&t.id.as_str()) {
                problems.push(format!("trigger {} is not a known event or action class", t.id));
            }
        } else if !derived.contains(&(t.id.clone(), t.platform.clone())) {
            problems.push(format!("action {} ({}) no longer exists in the code: remove its line from docs/motion-triggers.csv", t.id, t.platform));
        }
        if !PLATFORMS.contains(&t.platform.as_str()) {
            problems.push(format!("trigger {}: unknown platform {}", t.id, t.platform));
        }
        match t.status.as_str() {
            "covered" => {
                let via = if t.via.is_empty() { t.id.clone() } else { t.via.clone() };
                let ok = by_plat.get(t.platform.as_str()).is_some_and(|s| s.contains(&via));
                if !ok {
                    problems.push(format!("trigger {} ({}) is marked covered but no {} row lists `{}` in its trigger column", t.id, t.platform, t.platform, via));
                }
            }
            "no-visual-change" => {
                if t.note.trim().is_empty() {
                    problems.push(format!("trigger {} ({}) is no-visual-change without a note", t.id, t.platform));
                }
            }
            "gap" => {}
            s => problems.push(format!("trigger {} ({}): status `{s}` is not covered | no-visual-change | gap", t.id, t.platform)),
        }
    }
    // 2. Every token a row cites exists in the triggers file.
    let known: BTreeSet<String> = trig.iter().flat_map(|t| [t.id.clone(), if t.via.is_empty() { t.id.clone() } else { t.via.clone() }]).collect();
    for r in rows {
        for t in trigger_tokens(&r.trigger) {
            if !known.contains(&t) {
                problems.push(format!("{}: trigger `{t}` is not in docs/motion-triggers.csv", r.line_ref));
            }
        }
    }
}

fn regenerate_triggers(root: &Path, rows: &[Row]) {
    let path = root.join("docs/motion-triggers.csv");
    let old = read_triggers(&path);
    let oldmap: HashMap<(String, String), Trigger> = old.into_iter().map(|t| ((t.id.clone(), t.platform.clone()), t)).collect();
    let mut cites: HashMap<&str, BTreeSet<String>> = HashMap::new();
    for r in rows {
        for t in row_tokens(r) {
            cites.entry(match r.platform.as_str() { "android" => "android", "ios" => "ios", _ => "desktop" }).or_default().insert(t);
        }
    }
    let mut all: Vec<(String, &'static str, &'static str)> = Vec::new();
    for ev in EVENTS.iter().chain(ACTIONS) {
        for p in PLATFORMS {
            all.push((ev.to_string(), if ev.starts_with("do:") { "action-class" } else { "event" }, p));
        }
    }
    all.extend(derive_actions(root));
    let mut out = Vec::new();
    for (id, ty, p) in all {
        let t = match oldmap.get(&(id.clone(), p.to_string())) {
            Some(t) => t.clone(),
            None => {
                // Auto-link: a row that cites the id itself covers it. Core-screen items and actions are drawn by each platform's one
                // screen renderer, so they are covered through the renderer's own token (`do:screen-item`, `do:open-page`, `do:open-sheet`).
                // Anything else stays a `gap` until someone maps it.
                let via = if id.starts_with("act:screen-item:") {
                    "do:screen-item".to_string()
                } else if id.starts_with("act:screen-action:Page") {
                    "do:open-page".to_string()
                } else if id.starts_with("act:screen-action:Sheet") {
                    "do:open-sheet".to_string()
                } else if id.starts_with("act:screen-action:") {
                    "do:screen-item".to_string()
                } else {
                    id.clone()
                };
                let covered = cites.get(p).is_some_and(|s| s.contains(&via));
                let via = if via == id { String::new() } else { via };
                Trigger { ty: ty.into(), id: id.clone(), platform: p.into(), status: if covered { "covered".into() } else { "gap".into() }, via, note: String::new() }
            }
        };
        out.push(t);
    }
    write_triggers(&path, &out);
}

// ---------------------------------------------------------------------------------------------------------------------------
// Commands.

fn repo_root() -> PathBuf {
    let mut dir = std::env::current_dir().unwrap();
    loop {
        if dir.join("apps/desktop").is_dir() && dir.join("docs").is_dir() {
            return dir;
        }
        if !dir.pop() {
            panic!("run from inside the morpheus repository");
        }
    }
}

fn generate(root: &Path) {
    let sites = scan_all(root);
    let path = root.join("docs/motion-inventory.csv");
    let old = read_rows(&path);
    let (rows, added, removed) = merge(&sites, &old);
    write_rows(&path, &rows);
    regenerate_triggers(root, &rows);
    println!("{} sites; {} new (status `new`: classify them), {} rows dropped (the site is gone)", rows.len(), added, removed);
    summary(&rows);
}

fn summary(rows: &[Row]) {
    let mut counts: BTreeMap<(String, String), usize> = BTreeMap::new();
    for r in rows {
        *counts.entry((r.platform.clone(), r.status.clone())).or_default() += 1;
    }
    for p in PLATFORMS {
        let parts: Vec<String> = STATUSES.iter().map(|s| format!("{s} {}", counts.get(&(p.to_string(), s.to_string())).copied().unwrap_or(0))).collect();
        let total: usize = STATUSES.iter().map(|s| counts.get(&(p.to_string(), s.to_string())).copied().unwrap_or(0)).sum();
        println!("  {p:<8} {total:>4}  ({})", parts.join(", "));
    }
}

fn check(root: &Path) -> Vec<String> {
    let sites = scan_all(root);
    let rows = read_rows(&root.join("docs/motion-inventory.csv"));
    let mut problems = Vec::new();
    let mut want: BTreeMap<String, usize> = BTreeMap::new();
    let mut at: BTreeMap<String, String> = BTreeMap::new();
    for s in &sites {
        *want.entry(s.key()).or_default() += 1;
        at.entry(s.key()).or_insert(format!("{}:{}", s.file, s.line));
    }
    let mut have: BTreeMap<String, usize> = BTreeMap::new();
    for r in &rows {
        *have.entry(r.key()).or_default() += 1;
    }
    for (k, n) in &want {
        let h = have.get(k).copied().unwrap_or(0);
        if h < *n {
            problems.push(format!("{}: a motion site is not in docs/motion-inventory.csv ({}): classify it with `just motion-inventory`, then set its status", at[k], k.replace('|', " | ")));
        }
    }
    for (k, n) in &have {
        if want.get(k).copied().unwrap_or(0) < *n {
            problems.push(format!("docs/motion-inventory.csv lists a site that no longer exists ({}): run `just motion-inventory`", k.replace('|', " | ")));
        }
    }
    for r in &rows {
        if !STATUSES.contains(&r.status.as_str()) {
            problems.push(format!("{}: status `{}` is not one of {}", r.line_ref, r.status, STATUSES.join(", ")));
        } else if r.status == "new" {
            problems.push(format!("{}: `{}` ({}) is not classified yet: animated, instant-on-purpose (with a note), todo or not-ui", r.line_ref, r.cond, r.kind));
        } else if (r.status == "instant-on-purpose" || r.status == "not-ui") && r.note.trim().is_empty() {
            problems.push(format!("{}: `{}` is {} without a reason in the note column", r.line_ref, r.cond, r.status));
        }
    }
    check_triggers(root, &rows, &mut problems);
    problems
}

fn main() {
    let root = repo_root();
    match std::env::args().nth(1).as_deref() {
        Some("generate") => generate(&root),
        Some("check") => {
            let problems = check(&root);
            if problems.is_empty() {
                println!("motion inventory is in step with the code");
                summary(&read_rows(&root.join("docs/motion-inventory.csv")));
            } else {
                for p in problems.iter().take(60) {
                    eprintln!("{p}");
                }
                eprintln!("{} problem(s)", problems.len());
                std::process::exit(1);
            }
        }
        _ => eprintln!("usage: motion-inventory generate | check"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The drift test: the CSV and the triggers file match the code.
    #[test]
    fn inventory_matches_the_code() {
        let problems = check(&repo_root());
        assert!(problems.is_empty(), "{} problem(s):\n{}", problems.len(), problems.iter().take(60).cloned().collect::<Vec<_>>().join("\n"));
    }

    #[test]
    fn compose_branch_that_emits_is_a_site() {
        let s = scan_file("android", "x.kt", "@Composable\nfun Row(a: Boolean) {\n    if (a) {\n        Text(\"hi\", Modifier.testTag(\"t\"))\n    }\n    if (a) { Log.d(\"x\") }\n}\n");
        assert_eq!(s.len(), 1, "{s:?}");
        assert_eq!((s[0].kind, s[0].cond.as_str(), s[0].scope.as_str(), s[0].element.as_str()), ("cond-insert", "a", "Row", "t"));
    }

    #[test]
    fn swift_conditional_view_and_else() {
        let s = scan_file("ios", "X.swift", "struct V: View {\n    var body: some View {\n        VStack {\n            if show {\n                Text(\"a\")\n            } else {\n                Image(systemName: \"x\")\n            }\n        }\n    }\n}\n");
        let kinds: Vec<_> = s.iter().map(|x| x.cond.clone()).collect();
        assert_eq!(kinds, vec!["show", "else of show"], "{s:?}");
    }

    #[test]
    fn gpui_when_and_children() {
        let s = scan_file("desktop", "x.rs", "fn view() {\n    div()\n        .when(open, |d| d.child(div()))\n        .when(hot, |d| d.bg(red))\n        .children(rows.iter().map(row))\n}\n");
        let k: Vec<_> = s.iter().map(|x| (x.kind, x.cond.clone())).collect();
        assert_eq!(k, vec![("cond-insert", "open".into()), ("style-state", "hot".into()), ("list", ".children(rows.iter().map(row))".into())], "{s:?}");
    }

    #[test]
    fn animation_api_is_a_row() {
        let s = scan_file("android", "x.kt", "fun A() {\n    val a by animateFloatAsState(1f)\n}\n");
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].kind, "animation-api");
    }

    #[test]
    fn key_does_not_depend_on_the_line() {
        let a = scan_file("android", "x.kt", "fun A(b: Boolean) {\n    if (b) {\n        Text(\"x\")\n    }\n}\n");
        let b = scan_file("android", "x.kt", "// moved\n\n\nfun A(b: Boolean) {\n    if (b) {\n        Text(\"x\")\n    }\n}\n");
        assert_eq!(a[0].key(), b[0].key());
        assert_ne!(a[0].line, b[0].line);
    }
}

#[cfg(test)]
mod blind_spot_tests {
    use super::*;

    /// A Kotlin `x?.let { Composable }` is a conditional insert just as an `if (x != null)` is.
    #[test]
    fn kotlin_safe_call_let_that_emits_is_a_site() {
        let s = scan_file("android", "x.kt", "@Composable\nfun Banner(reply: Reply?) {\n    Column {\n        reply?.let { Text(it.text, Modifier.testTag(\"banner\")) }\n    }\n}\n");
        assert_eq!(s.len(), 1, "{s:?}");
        assert_eq!((s[0].kind, s[0].cond.as_str(), s[0].element.as_str()), ("cond-insert", "reply?.let", "banner"));
    }

    #[test]
    fn kotlin_let_that_does_not_emit_is_not_a_site() {
        let s = scan_file("android", "x.kt", "@Composable\nfun Banner(reply: Reply?) {\n    reply?.let { Log.d(\"x\", it.text) }\n}\n");
        assert!(s.is_empty(), "{s:?}");
    }

    /// A one-line Swift `if cond { View }` inside a stack is a site (once, not twice).
    #[test]
    fn swift_one_line_if_in_a_stack_is_a_site() {
        let s = scan_file("ios", "X.swift", "struct V: View {\n    var body: some View {\n        VStack {\n            Text(\"a\")\n            if let role = card?.role { Text(role).testID(\"card-role\") }\n        }\n    }\n}\n");
        assert_eq!(s.len(), 1, "{s:?}");
        assert_eq!(s[0].element, "card-role");
    }

    #[test]
    fn swift_one_line_if_after_a_modifier_chain_is_a_site() {
        let s = scan_file("ios", "X.swift", "struct V: View {\n    var body: some View {\n        HStack { Text(\"a\"); if ready { Image(systemName: \"x\") } }\n    }\n}\n");
        assert_eq!(s.len(), 1, "{s:?}");
    }
}
