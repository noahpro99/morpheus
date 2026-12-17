//! Our own Material 3 rules for the Android app's Kotlin (#468), checked like `i18n::hardcoded`: this
//! test reads apps/android/app/src and fails on drift from the spec, so a screen cannot slip a raw
//! font size, an off-grid gap, an unstyled `Text`, an emoji icon or a hand-made copy of a Material 3
//! component past review. What is right as it is goes in the allow lists below with the reason; an
//! entry nothing uses any more fails too, so the lists cannot grow stale.
//!
//! The rules:
//! 1. No raw `.sp` font size, and no `.dp` value off the 4 dp grid, outside the theme and token files.
//! 2. Every `Text(` takes a `MaterialTheme.typography` style, unless it sits inside a component that gives
//!    it one (a ListItem's slots, a Button, a dialog's title and text, ...).
//! 3. No emoji or symbol characters as icons (icons are drawables; [`EMOJI_ALLOWED`] lists the exceptions).
//! 4. No hand-made radio, switch, checkbox, search field, or clickable box posing as a button.
//! 6. A server's icon is always a squircle: `ServerIcon`, never `Avatar(.., square = ..)` outside Avatar.kt, never a CircleShape (#510).
//! 5. No back button: no back or arrow-left icon, no `navigationIcon`, no "Back" label (#481). Android has system back (the
//!    gesture and the button), and a screen's `BackHandler` must reach the same place; [`BACK_ALLOWED`] lists what is not a back button.
//! 7. Total Material 3 (#857): every colour a `MaterialTheme.colorScheme` role or a ui/Theme.kt token (no raw `Color(0x..)`,
//!    no `Palette.*` fill outside the theme file), every shape `MaterialTheme.shapes` or a Radius token (no raw
//!    `RoundedCornerShape(<n>.dp)`), every text style `MaterialTheme.typography` (no `TextStyle` or `fontSize` made by hand),
//!    every clickable surface a Material 3 component (no `Modifier.clickable`/`combinedClickable` outside the token files),
//!    no hand-made dialog, sheet, menu, snackbar, toggle, slider or progress, every list row a `ListItem` or the shared row,
//!    and every container a `Card`/`Surface`/the shared `SettingsGroup` (no `Box`/`Row`/`Column` painting its own background).

use std::path::{Path, PathBuf};

/// The files that define the tokens and the Material 3 helpers: raw sizes live here and nowhere else.
const TOKEN_FILES: &[&str] = &["ui/Theme.kt", "ui/M3.kt"];

/// `.dp` values that are not on the 4 dp grid but are right: (value, why). A value that is only right in one
/// place goes in [`OFF_GRID_IN`] instead.
const OFF_GRID_ANYWHERE: &[(&str, &str)] = &[
    ("1", "a hairline: Material 3's divider and outline are 1 dp"),
    ("2", "a stroke or indicator thickness: Material 3 draws these at 2 dp"),
];

/// Off-grid `.dp` values right in one file: (file, value, why).
const OFF_GRID_IN: &[(&str, &str, &str)] = &[];

/// Where a `Text(` without a style is fine: the lambda it is in belongs to a component (or a slot of one)
/// that sets the style the spec asks for.
const GIVES_A_TEXT_STYLE: &[&str] = &[
    // Named slots of ListItem, TextField, dialogs, bars, chips.
    "headlineContent", "supportingContent", "overlineContent", "trailingContent", "title", "text", "label", "placeholder",
    "supportingText", "prefix", "suffix", "confirmButton", "dismissButton",
    // Components that wrap their content in a text style.
    "Button", "TextButton", "OutlinedButton", "FilledTonalButton", "ElevatedButton", "DropdownMenuItem", "Tab",
    "NavigationBarItem", "NavigationRailItem", "FilterChip", "AssistChip", "InputChip", "SuggestionChip", "Snackbar",
    "Badge", "ListItem", "TopAppBar", "CenterAlignedTopAppBar", "AlertDialog", "ExtendedFloatingActionButton",
    "SegmentedButton",
];

/// `Text(` calls right without a style anywhere else: (file, the line's code, why).
const TEXT_WITHOUT_STYLE_IN: &[(&str, &str, &str)] = &[
    ("ui/RoomScreen.kt", "Text(title ?: t(\"Message\")", "the composer's label: the TextField gives it a style that animates between the field text and the floating label, and an explicit style would stop the shrink"),
];

/// Files where emoji or symbol characters are right: (file, the text, why).
const EMOJI_ALLOWED: &[(&str, &str, &str)] = &[
    ("ui/RoomScreen.kt", "Say hi! 👋", "the button's label is the greeting it sends: a message, not an icon"),
    ("ui/RoomScreen.kt", "quickReactions", "the reactions offered on a message are emoji: they are what gets sent, not icons"),
];

/// Where a back-looking icon or label is right: (file, the text, why). A back button is never right; this is for the icon used as
/// something else (a calendar's previous month, a carousel).
const BACK_ALLOWED: &[(&str, &str, &str)] = &[
    ("ui/Components.kt", "navigationIcon", "TopBar's optional navigation icon slot (#724): the shared bar the screenshot previews draw, no screen calls it (#896)"),
    ("ui/OnboardingScreen.kt", "onboarding-back", "the first-run setup's Back goes a step back within the flow (#934), its own step control, not a screen's navigation; system back does the same, and Skip leaves the flow"),
];

/// What marks a back button in the source.
const BACK_MARKS: &[&str] = &["ic_ms_chevron_left", "ic_ms_arrow_back", "ArrowBack", "navigationIcon", "t(\"Back\")", "backTag", "onBack =", "onBack:", "-back\"", "testTag(\"back\")"];

/// Where a hand-made control is right: (file, the pattern, why).
const HAND_MADE_ALLOWED: &[(&str, &str, &str)] = &[
    ("ui/RoomScreen.kt", "BasicTextField", "the composer: the state-based BasicTextField wrapped in Material 3's TextFieldDefaults.DecorationBox (its text style, floating label and colours), since material3 1.3 has no state-based TextField and the String one cannot take a TextFieldState (#770)"),
    ("ui/PictureViewer.kt", "window.Dialog(", "the full-screen picture viewer is a platform Dialog window (it must sit over the system bars and take its own Back and swipes), not a modal card; its chrome is M3"),
];

/// #857: where a raw hex colour is right: (file, the line's code, why). Raw colours live in ui/Theme.kt.
const RAW_COLOUR_ALLOWED: &[(&str, &str, &str)] = &[];

/// #857: where a `Palette.` token is right outside ui/Theme.kt: (file, the member, why). The scheme's roles are
/// read through `MaterialTheme.colorScheme`; what is not a role (the core's fixed green) stays a Theme.kt token.
const PALETTE_ALLOWED: &[(&str, &str, &str)] = &[];

/// #857: where a raw `RoundedCornerShape(<n>.dp)` is right: (file, the line's code, why). Shapes come from
/// `MaterialTheme.shapes` or the Radius tokens of ui/Theme.kt.
const RAW_SHAPE_ALLOWED: &[(&str, &str, &str)] = &[];

/// #857: where a `TextStyle` built by hand or a `fontSize` outside the type scale is right: (file, the line's code, why).
const FONT_SIZE_ALLOWED: &[(&str, &str, &str)] = &[];

/// #857: where a `Modifier.clickable`/`combinedClickable` is right: (file, the line's code, why). A clickable
/// surface is a Material 3 component (Button, IconButton, ListItem, Card(onClick), Surface(onClick), a chip).
const CLICKABLE_ALLOWED: &[(&str, &str, &str)] = &[];

/// #857: where a `Box`/`Row`/`Column` painting its own `.background(` is right: (file, the line's code, why).
/// A container is a Card, a Surface or the shared SettingsGroup.
const CONTAINER_ALLOWED: &[(&str, &str, &str)] = &[];

/// #857: where a list row drawn without a `ListItem`/shared row is right: (file, the fun's name, why).
const ROW_ALLOWED: &[(&str, &str, &str)] = &[
    ("ui/RoomScreen.kt", "MessageRow", "a timeline message (bubble, sender, reply and reactions): a chat message, not a list row"),
    ("ui/SettingsBlocks.kt", "SettingsInfoRow", "a ListItem merges its texts into one node; this row keeps the headline and the supporting line apart (each tagged, read by tests and screen readers) with the same colours, 56 dp height and settings-group shape (#874)"),
];

fn kotlin_files() -> Vec<(String, String)> {
    fn walk(dir: &Path, root: &Path, out: &mut Vec<(String, String)>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        let mut entries: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                walk(&path, root, out);
            } else if path.extension().is_some_and(|e| e == "kt") {
                let rel = path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
                out.push((rel, std::fs::read_to_string(&path).unwrap()));
            }
        }
    }
    let root = android_src();
    let mut out = Vec::new();
    // The app's code (main, debug, release); not the tests, which draw with raw values on purpose.
    for set in ["main", "debug", "release"] {
        let dir = root.join(set).join("kotlin/dev/morpheus/app");
        walk(&dir, &dir, &mut out);
    }
    assert!(!out.is_empty(), "no Kotlin found under {}", root.display());
    out
}

/// The file with comments blanked (line numbers kept) in two forms: `code` keeps string text, `shape` also
/// blanks what is inside strings, so braces and parentheses in text do not confuse a scan.
fn lex(text: &str) -> (Vec<u8>, Vec<u8>) {
    let b = text.as_bytes();
    let mut code = b.to_vec();
    let mut shape = b.to_vec();
    let blank = |v: &mut Vec<u8>, from: usize, to: usize| {
        for byte in &mut v[from..to] {
            if *byte != b'\n' {
                *byte = b' ';
            }
        }
    };
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'/' && b.get(i + 1) == Some(&b'/') {
            let end = b[i..].iter().position(|&c| c == b'\n').map_or(b.len(), |p| i + p);
            blank(&mut code, i, end);
            blank(&mut shape, i, end);
            i = end;
        } else if b[i] == b'/' && b.get(i + 1) == Some(&b'*') {
            let (mut depth, mut j) = (1, i + 2);
            while j < b.len() && depth > 0 {
                if b[j] == b'/' && b.get(j + 1) == Some(&b'*') {
                    depth += 1;
                    j += 2;
                } else if b[j] == b'*' && b.get(j + 1) == Some(&b'/') {
                    depth -= 1;
                    j += 2;
                } else {
                    j += 1;
                }
            }
            blank(&mut code, i, j);
            blank(&mut shape, i, j);
            i = j;
        } else if b[i] == b'"' {
            let raw = b[i..].starts_with(b"\"\"\"");
            let mut j = i + if raw { 3 } else { 1 };
            loop {
                if j >= b.len() {
                    break;
                }
                if raw && b[j..].starts_with(b"\"\"\"") {
                    j += 3;
                    break;
                }
                if !raw && b[j] == b'\\' {
                    j += 2;
                    continue;
                }
                if !raw && b[j] == b'"' {
                    j += 1;
                    break;
                }
                j += 1;
            }
            let open = if raw { 3 } else { 1 };
            blank(&mut shape, i + open, j.saturating_sub(open).max(i + open));
            i = j;
        } else if b[i] == b'\'' && b.get(i + 2) == Some(&b'\'') {
            i += 3;
        } else if b[i] == b'\'' && b.get(i + 1) == Some(&b'\\') {
            i += 4;
        } else {
            i += 1;
        }
    }
    (code, shape)
}

fn line_of(text: &[u8], at: usize) -> usize {
    text[..at.min(text.len())].iter().filter(|&&c| c == b'\n').count() + 1
}

fn is_ident(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

/// The index just past the `)` that closes the `(` at `open`.
fn close_paren(shape: &[u8], open: usize) -> usize {
    let mut depth = 0;
    for (k, &c) in shape.iter().enumerate().skip(open) {
        match c {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return k + 1;
                }
            }
            _ => {}
        }
    }
    shape.len()
}

/// The identifier ending just before `end` (skipping spaces).
fn ident_before(shape: &[u8], mut end: usize) -> String {
    while end > 0 && shape[end - 1].is_ascii_whitespace() {
        end -= 1;
    }
    let mut start = end;
    while start > 0 && is_ident(shape[start - 1]) {
        start -= 1;
    }
    String::from_utf8_lossy(&shape[start..end]).into_owned()
}

/// The component or slot names of the lambdas around `at`, innermost first: `Button { Text(..) }` gives
/// `Button`; `headlineContent = { Text(..) }` gives `headlineContent`.
fn enclosing_lambdas(shape: &[u8], at: usize) -> Vec<String> {
    let mut names = Vec::new();
    let mut depth = 0i32;
    let mut i = at;
    while i > 0 {
        i -= 1;
        match shape[i] {
            b'}' => depth += 1,
            b'{' => {
                if depth > 0 {
                    depth -= 1;
                    continue;
                }
                let mut j = i;
                while j > 0 && shape[j - 1].is_ascii_whitespace() {
                    j -= 1;
                }
                if j > 0 && shape[j - 1] == b'=' {
                    names.push(ident_before(shape, j - 1));
                } else if j > 0 && shape[j - 1] == b')' {
                    // `Name(args) { .. }`: walk back to the matching `(`.
                    let mut d = 0;
                    let mut k = j - 1;
                    loop {
                        match shape[k] {
                            b')' => d += 1,
                            b'(' => {
                                d -= 1;
                                if d == 0 {
                                    break;
                                }
                            }
                            _ => {}
                        }
                        if k == 0 {
                            break;
                        }
                        k -= 1;
                    }
                    names.push(ident_before(shape, k));
                } else {
                    names.push(ident_before(shape, j));
                }
            }
            _ => {}
        }
    }
    names
}

#[derive(Default)]
struct Used {
    off_grid: Vec<(String, String)>,
    off_grid_anywhere: Vec<String>,
    text_style: Vec<(String, String)>,
    emoji: Vec<(String, String)>,
    hand_made: Vec<(String, String)>,
    back: Vec<(String, String)>,
    raw_colour: Vec<(String, String)>,
    palette: Vec<(String, String)>,
    raw_shape: Vec<(String, String)>,
    font_size: Vec<(String, String)>,
    clickable: Vec<(String, String)>,
    container: Vec<(String, String)>,
    row: Vec<(String, String)>,
}

fn find_all(hay: &[u8], needle: &str) -> Vec<usize> {
    let n = needle.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i + n.len() <= hay.len() {
        if &hay[i..i + n.len()] == n {
            out.push(i);
        }
        i += 1;
    }
    out
}

fn is_emoji_or_symbol(c: char) -> bool {
    matches!(c as u32,
        0x2190..=0x21FF | 0x2300..=0x23FF | 0x2460..=0x27BF | 0x2900..=0x297F | 0x2B00..=0x2BFF | 0xFE0F | 0x1F000..=0x1FFFF)
}

/// Every violation of every rule, as `file:line: what`.
fn violations() -> (Vec<String>, Used) {
    let mut out = Vec::new();
    let mut used = Used::default();
    for (file, text) in kotlin_files() {
        let (code, shape) = lex(&text);
        let token_file = TOKEN_FILES.contains(&file.as_str());
        let code_str = String::from_utf8_lossy(&code).into_owned();
        let line_text = |at: usize| code_str.lines().nth(line_of(&code, at) - 1).unwrap_or("").trim().to_owned();

        // 1. Raw sizes. A number followed by `.sp` / `.dp`.
        if !token_file {
            for (unit, at) in find_all(&shape, ".sp").into_iter().map(|a| ("sp", a)).chain(find_all(&shape, ".dp").into_iter().map(|a| ("dp", a))) {
                let end = at + 3;
                if shape.get(end).is_some_and(|&c| is_ident(c)) {
                    continue;
                }
                let mut s = at;
                while s > 0 && (shape[s - 1].is_ascii_digit() || shape[s - 1] == b'.') {
                    s -= 1;
                }
                let num = String::from_utf8_lossy(&shape[s..at]).into_owned();
                if num.is_empty() || !num.chars().next().unwrap().is_ascii_digit() {
                    continue;
                }
                if unit == "sp" {
                    out.push(format!("{file}:{}: raw font size {num}.sp: use a MaterialTheme.typography role", line_of(&shape, at)));
                    continue;
                }
                let value: f64 = num.parse().unwrap_or(1.0);
                if value % 4.0 == 0.0 {
                    continue;
                }
                if OFF_GRID_ANYWHERE.iter().any(|(v, _)| *v == num) {
                    used.off_grid_anywhere.push(num);
                } else if OFF_GRID_IN.iter().any(|(f, v, _)| *f == file && *v == num) {
                    used.off_grid.push((file.clone(), num));
                } else {
                    out.push(format!("{file}:{}: {num}.dp is off the 4 dp grid: use a Space/Size/Radius token or a multiple of 4", line_of(&shape, at)));
                }
            }
        }

        // 2. Text without a typography style.
        for at in find_all(&shape, "Text(") {
            if at > 0 && (is_ident(shape[at - 1]) || shape[at - 1] == b'.') {
                continue;
            }
            let end = close_paren(&shape, at + 4);
            let args = String::from_utf8_lossy(&code[at..end]);
            if args.contains("MaterialTheme.typography") || args.contains("style =") || args.contains("style=") || args.contains("textStyle") {
                continue;
            }
            if enclosing_lambdas(&shape, at).iter().any(|n| GIVES_A_TEXT_STYLE.contains(&n.as_str())) {
                continue;
            }
            // A slot or component named earlier on the same line: `supportingContent = x?.let { { Text(it) } }`,
            // `DropdownMenuItem({ Text(it) }, ..)`.
            let line_start = shape[..at].iter().rposition(|&c| c == b'\n').map_or(0, |p| p + 1);
            let before = String::from_utf8_lossy(&shape[line_start..at]).into_owned();
            if GIVES_A_TEXT_STYLE.iter().any(|n| before.contains(&format!("{n} =")) || before.contains(&format!("{n}(")) || before.contains(&format!("{n} {{"))) {
                continue;
            }
            let line = line_text(at);
            if TEXT_WITHOUT_STYLE_IN.iter().any(|(f, l, _)| *f == file && line.contains(l)) {
                used.text_style.push((file.clone(), line));
                continue;
            }
            out.push(format!("{file}:{}: Text without a MaterialTheme.typography style: {line}", line_of(&shape, at)));
        }

        // 3. Emoji and symbols in strings.
        for (n, line) in code_str.lines().enumerate() {
            if !line.chars().any(is_emoji_or_symbol) {
                continue;
            }
            if let Some((_, text, _)) = EMOJI_ALLOWED.iter().find(|(f, t, _)| *f == file && line.contains(t)) {
                used.emoji.push((file.clone(), (*text).to_owned()));
                continue;
            }
            out.push(format!("{file}:{}: emoji or symbol character: icons are drawables (R.drawable.ic_ms_*): {}", n + 1, line.trim()));
        }

        // 6. Server icons.
        if file != "ui/Avatar.kt" {
            for (n, line) in code_str.lines().enumerate() {
                if line.contains("Avatar(") && line.contains("square = ") {
                    out.push(format!("{file}:{}: a server's icon is drawn with ServerIcon (a squircle), not Avatar(square = ..): {}", n + 1, line.trim()));
                }
            }
        }

        // 4b. Icons are Material Symbols Rounded (ic_ms_*, #538): no Lucide drawable is referenced any more, except the desktop's two deafen icons
        // (headphones, headphone-off: #598), which are the same strokes as the desktop draws.
        for (n, line) in text.lines().enumerate() {
            let rest = line.replace(concat!("ic_", "lucide_headphones"), "").replace(concat!("ic_", "lucide_headphone_off"), "");
            if rest.contains(concat!("ic_", "lucide_")) {
                out.push(format!("{file}:{}: Lucide icon: use the Material Symbols ic_ms_<symbol> drawable (scripts/android-icons.map): {}", n + 1, line.trim()));
            }
        }

        // 5. Back buttons.
        for (n, line) in code_str.lines().enumerate() {
            let Some(mark) = BACK_MARKS.iter().find(|m| line.contains(**m)) else { continue };
            if let Some((_, text, _)) = BACK_ALLOWED.iter().find(|(f, t, _)| *f == file && line.contains(t)) {
                used.back.push((file.clone(), (*text).to_owned()));
                continue;
            }
            out.push(format!("{file}:{}: back button ({mark}): no on-screen back; system back goes back: {}", n + 1, line.trim()));
        }

        // 4. Hand-made Material 3 controls.
        let hand_made = |at: usize, what: &str, pattern: &str, out: &mut Vec<String>, used: &mut Used| {
            if token_file && what.starts_with("search") {
                return;
            }
            if HAND_MADE_ALLOWED.iter().any(|(f, p, _)| *f == file && *p == pattern) {
                used.hand_made.push((file.clone(), pattern.to_owned()));
                return;
            }
            out.push(format!("{file}:{}: hand-made {what}: use the Material 3 component ({pattern})", line_of(&shape, at)));
        };
        for at in find_all(&shape, "fun ") {
            let name = String::from_utf8_lossy(&shape[at + 4..]).chars().take_while(|&c| c.is_ascii_alphanumeric() || c == '_').collect::<String>();
            for word in ["Radio", "Switch", "Checkbox", "CheckBox"] {
                if name.contains(word) && !token_file && String::from_utf8_lossy(&shape[at.saturating_sub(40)..at]).contains("@Composable") {
                    hand_made(at, &format!("{} (fun {name})", word.to_lowercase()), &format!("fun {name}"), &mut out, &mut used);
                }
            }
        }
        for at in find_all(&shape, "BasicTextField(") {
            if !token_file {
                hand_made(at, "search or text field", "BasicTextField", &mut out, &mut used);
            }
        }
        for name in ["Box(", "Row(", "Column("] {
            for at in find_all(&shape, name) {
                if at > 0 && (is_ident(shape[at - 1]) || shape[at - 1] == b'.') {
                    continue;
                }
                let end = close_paren(&shape, at + name.len() - 1);
                let args = String::from_utf8_lossy(&shape[at..end]).into_owned();
                let styled = args.contains(".background(") || args.contains(".border(");
                if !args.contains(".clickable") && !args.contains(".combinedClickable") || !styled {
                    continue;
                }
                // A box with a click, a fill and a text inside: a button made by hand.
                let body_end = {
                    let mut j = end;
                    while j < shape.len() && shape[j].is_ascii_whitespace() {
                        j += 1;
                    }
                    if shape.get(j) == Some(&b'{') {
                        let mut d = 0;
                        let mut k = j;
                        while k < shape.len() {
                            match shape[k] {
                                b'{' => d += 1,
                                b'}' => {
                                    d -= 1;
                                    if d == 0 {
                                        break;
                                    }
                                }
                                _ => {}
                            }
                            k += 1;
                        }
                        k
                    } else {
                        end
                    }
                };
                let body = String::from_utf8_lossy(&shape[at..body_end.min(shape.len())]).into_owned();
                if body.contains("Text(") {
                    hand_made(at, "clickable box posing as a button", &format!("{name} clickable+background"), &mut out, &mut used);
                }
            }
        }

        // 7. #857: every colour is a MaterialTheme.colorScheme role or a ui/Theme.kt token.
        if !token_file {
            for at in find_all(&shape, "Color(0x") {
                let line = line_text(at);
                if let Some((_, pat, _)) = RAW_COLOUR_ALLOWED.iter().find(|(f, p, _)| *f == file && line.contains(p)) {
                    used.raw_colour.push((file.clone(), (*pat).to_owned()));
                    continue;
                }
                out.push(format!("{file}:{}: raw hex colour: every colour is a MaterialTheme.colorScheme role or a ui/Theme.kt token: {line}", line_of(&shape, at)));
            }
            for at in find_all(&shape, "Color.Black").into_iter().chain(find_all(&shape, "Color.White")) {
                if at > 0 && is_ident(shape[at - 1]) {
                    continue;
                }
                let line = line_text(at);
                if let Some((_, pat, _)) = RAW_COLOUR_ALLOWED.iter().find(|(f, p, _)| *f == file && line.contains(p)) {
                    used.raw_colour.push((file.clone(), (*pat).to_owned()));
                    continue;
                }
                out.push(format!("{file}:{}: raw black or white: a MaterialTheme.colorScheme role or a ui/Theme.kt token (a media backdrop, a QR code): {line}", line_of(&shape, at)));
            }
            for at in find_all(&shape, "Palette.") {
                if at > 0 && is_ident(shape[at - 1]) {
                    continue;
                }
                let mut m = at + 8;
                while m < shape.len() && is_ident(shape[m]) {
                    m += 1;
                }
                let member = String::from_utf8_lossy(&shape[at + 8..m]).into_owned();
                let line = line_text(at);
                if let Some((_, pat, _)) = PALETTE_ALLOWED.iter().find(|(f, p, _)| *f == file && *p == member) {
                    used.palette.push((file.clone(), (*pat).to_owned()));
                    continue;
                }
                out.push(format!("{file}:{}: Palette.{member} outside the theme file: read the colour from MaterialTheme.colorScheme or a ui/Theme.kt token: {line}", line_of(&shape, at)));
            }
        }

        // 8. #857: every shape is a MaterialTheme.shapes shape or a Radius token.
        if !token_file {
            for at in find_all(&shape, "RoundedCornerShape(") {
                let end = close_paren(&shape, at + 18);
                let args = String::from_utf8_lossy(&shape[at + 19..end]).into_owned();
                let raw = args.as_bytes().iter().enumerate().any(|(i, _)| i > 0 && args.as_bytes()[i - 1].is_ascii_digit() && args[i..].starts_with(".dp"));
                if !raw {
                    continue;
                }
                let line = line_text(at);
                if let Some((_, pat, _)) = RAW_SHAPE_ALLOWED.iter().find(|(f, p, _)| *f == file && line.contains(p)) {
                    used.raw_shape.push((file.clone(), (*pat).to_owned()));
                    continue;
                }
                out.push(format!("{file}:{}: raw corner radius: use MaterialTheme.shapes or a Radius token (ui/Theme.kt): {line}", line_of(&shape, at)));
            }
        }

        // 9. #857: every text style is a MaterialTheme.typography role: no `TextStyle` built by hand,
        // no literal `fontSize = <number>` (a size read or derived from the type scale is fine).
        if !token_file {
            for at in find_all(&shape, "TextStyle(") {
                let line = line_text(at);
                if let Some((_, pat, _)) = FONT_SIZE_ALLOWED.iter().find(|(f, p, _)| *f == file && line.contains(p)) {
                    used.font_size.push((file.clone(), (*pat).to_owned()));
                    continue;
                }
                out.push(format!("{file}:{}: text style made by hand (TextStyle): use a MaterialTheme.typography role: {line}", line_of(&shape, at)));
            }
            for at in find_all(&shape, "fontSize") {
                let mut k = at + 8;
                while k < shape.len() && shape[k] == b' ' {
                    k += 1;
                }
                if k >= shape.len() || shape[k] != b'=' {
                    continue;
                }
                k += 1;
                while k < shape.len() && shape[k] == b' ' {
                    k += 1;
                }
                if k >= shape.len() || !shape[k].is_ascii_digit() {
                    continue;
                }
                let line = line_text(at);
                if let Some((_, pat, _)) = FONT_SIZE_ALLOWED.iter().find(|(f, p, _)| *f == file && line.contains(p)) {
                    used.font_size.push((file.clone(), (*pat).to_owned()));
                    continue;
                }
                out.push(format!("{file}:{}: literal font size: use a MaterialTheme.typography role: {line}", line_of(&shape, at)));
            }
        }

        // 10. #857: every clickable surface is a Material 3 component.
        if !token_file {
            for needle in [".clickable(", ".combinedClickable(", ".clickable {", ".combinedClickable {"] {
                for at in find_all(&shape, needle) {
                    let line = line_text(at);
                    if let Some((_, pat, _)) = CLICKABLE_ALLOWED.iter().find(|(f, p, _)| *f == file && line.contains(p)) {
                        used.clickable.push((file.clone(), (*pat).to_owned()));
                        continue;
                    }
                    out.push(format!("{file}:{}: clickable surface drawn by hand: use a Material 3 component (Button, IconButton, ListItem, Card(onClick), Surface(onClick), a chip): {line}", line_of(&shape, at)));
                }
            }
        }

        // 11. #857: every container is a Card, a Surface or the shared SettingsGroup.
        if !token_file {
            for name in ["Box(", "Row(", "Column(", "BoxWithConstraints("] {
                for at in find_all(&shape, name) {
                    if at > 0 && (is_ident(shape[at - 1]) || shape[at - 1] == b'.') {
                        continue;
                    }
                    let end = close_paren(&shape, at + name.len() - 1);
                    let args = String::from_utf8_lossy(&shape[at..end]).into_owned();
                    if !args.contains(".background(") {
                        continue;
                    }
                    let line = line_text(at);
                    if let Some((_, pat, _)) = CONTAINER_ALLOWED.iter().find(|(f, p, _)| *f == file && line.contains(p)) {
                        used.container.push((file.clone(), (*pat).to_owned()));
                        continue;
                    }
                    out.push(format!("{file}:{}: hand-made container (a {name} that paints its own background): a Card, a Surface or the shared SettingsGroup: {line}", line_of(&shape, at)));
                }
            }
        }

        // 12. #857: every list row is a ListItem or the shared row; every control, dialog, sheet and menu is Material 3's or the shared one.
        let fun_body = |at: usize| -> String {
            // The fun's parameter list, then its body's braces.
            let open = match shape[at..].iter().position(|&c| c == b'(') {
                Some(p) => at + p,
                None => return String::new(),
            };
            let after = close_paren(&shape, open);
            let open_brace = match shape[after..].iter().position(|&c| c == b'{') {
                Some(p) => after + p,
                None => return String::new(),
            };
            let (mut depth, mut k) = (0i32, open_brace);
            while k < shape.len() {
                match shape[k] {
                    b'{' => depth += 1,
                    b'}' => {
                        depth -= 1;
                        if depth == 0 {
                            return String::from_utf8_lossy(&shape[open_brace..=k]).into_owned();
                        }
                    }
                    _ => {}
                }
                k += 1;
            }
            String::new()
        };
        // 12. #857: every list row is a ListItem or the shared row; every control, dialog, sheet and menu is
        // Material 3's or the shared one (the token files define the shared components, so they are exempt).
        if !token_file {
            let has_word = |name: &str, word: &str| {
                let mut from = 0;
                while let Some(p) = name[from..].find(word) {
                    let at = from + p;
                    let before_ok = at == 0 || !name[..at].chars().last().is_some_and(|c| c.is_alphanumeric());
                    let after = at + word.len();
                    let after_ok = after >= name.len() || !name[after..].chars().next().is_some_and(|c| c.is_alphanumeric());
                    if before_ok && after_ok {
                        return true;
                    }
                    from = at + 1;
                }
                false
            };
            for at in find_all(&shape, "fun ") {
                let name = String::from_utf8_lossy(&shape[at + 4..]).chars().take_while(|&c| c.is_ascii_alphanumeric() || c == '_').collect::<String>();
                // A UI component, not a remember*/lowercase helper.
                if !name.bytes().next().is_some_and(|c| c.is_ascii_uppercase()) {
                    continue;
                }
                let composable = String::from_utf8_lossy(&shape[at.saturating_sub(60)..at]).contains("@Composable");
                if !composable {
                    continue;
                }
                let body = fun_body(at);
                // A list row: a ListItem or one of the shared rows of ui/M3.kt.
                if name.ends_with("Row") && !["ListItem(", "ListRow(", "ChoiceRow(", "ToggleRow(", "CheckRow("].iter().any(|c| body.contains(c)) {
                    if let Some((_, pat, _)) = ROW_ALLOWED.iter().find(|(f, p, _)| *f == file && *p == name) {
                        used.row.push((file.clone(), (*pat).to_owned()));
                    } else {
                        out.push(format!("{file}:{}: list row drawn by hand (fun {name}): a ListItem or the shared row (ui/M3.kt)", line_of(&shape, at)));
                    }
                }
                // A control drawn by hand: the Material 3 component must be in its body.
                for (word, component) in [
                    ("Radio", "RadioButton("), ("Switch", "Switch("), ("Checkbox", "Checkbox("), ("CheckBox", "Checkbox("),
                    ("Slider", "Slider("), ("Progress", "ProgressIndicator("), ("Toggle", "Switch("),
                ] {
                    if has_word(&name, word) && !body.contains(component) {
                        hand_made(at, &format!("{word} (fun {name})"), &format!("fun {name}"), &mut out, &mut used);
                    }
                }
                // A dialog, sheet or menu drawn by hand: the Material 3 (or shared) component must be in its body.
                for (word, component) in [("Dialog", "Dialog("), ("Sheet", "Sheet("), ("Menu", "Menu("), ("Snackbar", "Snackbar(")] {
                    if name.ends_with(word) && !body.contains(component) {
                        hand_made(at, &format!("{word} (fun {name})"), &format!("fun {name}"), &mut out, &mut used);
                    }
                }
            }
        }
        // A hand-made overlay window: the shared ModalBottomSheet/ConfirmDialog/Toasts, not a raw one.
        if !token_file {
            for needle in ["Popup(", "PopupProperties(", "android.app.Dialog", "window.Dialog(", "Snackbar("] {
                for at in find_all(&shape, needle) {
                    let line = line_text(at);
                    if let Some((_, p, _)) = HAND_MADE_ALLOWED.iter().find(|(f, p, _)| *f == file && line.contains(p)) {
                        used.hand_made.push((file.clone(), (*p).to_owned()));
                        continue;
                    }
                    out.push(format!("{file}:{}: hand-made overlay ({needle}): the shared ModalBottomSheet / ConfirmDialog / Toasts (ui/M3.kt): {line}", line_of(&shape, at)));
                }
            }
        }
    }
    (out, used)
}

#[test]
fn the_android_kotlin_follows_the_material_3_rules() {
    let (found, used) = violations();
    let mut stale = Vec::new();
    for (v, why) in OFF_GRID_ANYWHERE {
        assert!(!why.is_empty());
        if !used.off_grid_anywhere.iter().any(|u| u == v) {
            stale.push(format!("OFF_GRID_ANYWHERE {v}"));
        }
    }
    for (f, v, why) in OFF_GRID_IN {
        assert!(!why.is_empty());
        if !used.off_grid.iter().any(|(uf, uv)| uf == f && uv == v) {
            stale.push(format!("OFF_GRID_IN {f} {v}"));
        }
    }
    for (f, l, why) in TEXT_WITHOUT_STYLE_IN {
        assert!(!why.is_empty());
        if !used.text_style.iter().any(|(uf, ul)| uf == f && ul.contains(l)) {
            stale.push(format!("TEXT_WITHOUT_STYLE_IN {f} {l}"));
        }
    }
    for (f, t, why) in EMOJI_ALLOWED {
        assert!(!why.is_empty());
        if !used.emoji.iter().any(|(uf, ut)| uf == f && ut == t) {
            stale.push(format!("EMOJI_ALLOWED {f} {t}"));
        }
    }
    for (f, p, why) in HAND_MADE_ALLOWED {
        assert!(!why.is_empty());
        if !used.hand_made.iter().any(|(uf, up)| uf == f && up == p) {
            stale.push(format!("HAND_MADE_ALLOWED {f} {p}"));
        }
    }
    for (f, t, why) in BACK_ALLOWED {
        assert!(!why.is_empty());
        if !used.back.iter().any(|(uf, ut)| uf == f && ut == t) {
            stale.push(format!("BACK_ALLOWED {f} {t}"));
        }
    }
    for (f, p, why) in RAW_COLOUR_ALLOWED {
        assert!(!why.is_empty());
        if !used.raw_colour.iter().any(|(uf, up)| uf == f && up == p) {
            stale.push(format!("RAW_COLOUR_ALLOWED {f} {p}"));
        }
    }
    for (f, p, why) in PALETTE_ALLOWED {
        assert!(!why.is_empty());
        if !used.palette.iter().any(|(uf, up)| uf == f && up == p) {
            stale.push(format!("PALETTE_ALLOWED {f} {p}"));
        }
    }
    for (f, p, why) in RAW_SHAPE_ALLOWED {
        assert!(!why.is_empty());
        if !used.raw_shape.iter().any(|(uf, up)| uf == f && up == p) {
            stale.push(format!("RAW_SHAPE_ALLOWED {f} {p}"));
        }
    }
    for (f, p, why) in FONT_SIZE_ALLOWED {
        assert!(!why.is_empty());
        if !used.font_size.iter().any(|(uf, up)| uf == f && up == p) {
            stale.push(format!("FONT_SIZE_ALLOWED {f} {p}"));
        }
    }
    for (f, p, why) in CLICKABLE_ALLOWED {
        assert!(!why.is_empty());
        if !used.clickable.iter().any(|(uf, up)| uf == f && up == p) {
            stale.push(format!("CLICKABLE_ALLOWED {f} {p}"));
        }
    }
    for (f, p, why) in CONTAINER_ALLOWED {
        assert!(!why.is_empty());
        if !used.container.iter().any(|(uf, up)| uf == f && up == p) {
            stale.push(format!("CONTAINER_ALLOWED {f} {p}"));
        }
    }
    for (f, p, why) in ROW_ALLOWED {
        assert!(!why.is_empty());
        if !used.row.iter().any(|(uf, up)| uf == f && up == p) {
            stale.push(format!("ROW_ALLOWED {f} {p}"));
        }
    }
    assert!(found.is_empty() && stale.is_empty(), "\n{} Material 3 rule violation(s):\n{}\nstale allow-list entries: {stale:?}\n", found.len(), found.join("\n"));
}

/// apps/android/app/src, found from the crate (`cargo test`) or from the repository root
/// (`just android-rules` builds this file alone with rustc, as it needs nothing but std).
fn android_src() -> PathBuf {
    let root = match option_env!("CARGO_MANIFEST_DIR") {
        Some(dir) => Path::new(dir).join("../.."),
        None => PathBuf::from("."),
    };
    root.join("apps/android/app/src")
}

/// What turns a list's stretch overscroll off (#516): a list that fits must not scroll but must still stretch when pulled, which
/// `userScrollEnabled = false` (and a null overscroll configuration or effect) would kill.
const OVERSCROLL_OFF: &[&str] = &["userScrollEnabled = false", "userScrollEnabled=false", "LocalOverscrollConfiguration provides null", "overscrollEffect = null", "overscrollEffect=null", ".overscroll(null)", "overScrollMode"];

/// The lines of this Kotlin that switch the overscroll of a scrolling list off.
fn overscroll_disabled(text: &str) -> Vec<usize> {
    let (code, _) = lex(text);
    let code = String::from_utf8_lossy(&code).into_owned();
    code.lines().enumerate().filter(|(_, l)| OVERSCROLL_OFF.iter().any(|p| l.contains(p))).map(|(i, _)| i + 1).collect()
}

#[test]
fn no_list_has_its_stretch_overscroll_turned_off() {
    // The check itself: each way of turning it off is seen, an ordinary list is not.
    assert_eq!(overscroll_disabled("LazyColumn(Modifier.fillMaxSize(), userScrollEnabled = false) {}"), vec![1]);
    assert_eq!(overscroll_disabled("a()\nCompositionLocalProvider(LocalOverscrollConfiguration provides null) {}"), vec![2]);
    assert!(overscroll_disabled("LazyColumn(Modifier.fillMaxSize(), state = s) { /* userScrollEnabled = false */ }").is_empty());
    let bad: Vec<String> = kotlin_files().iter().flat_map(|(f, t)| overscroll_disabled(t).into_iter().map(move |l| format!("{f}:{l}"))).collect();
    assert!(bad.is_empty(), "stretch overscroll turned off (a list that fits must still stretch, #516): {bad:?}");
}

/// The lines of a Kotlin file where a vertical list (`LazyColumn`, `verticalScroll`) does not carry the shared stretch overscroll (#516): its
/// call (or, for `verticalScroll`, the modifier chain just before it) must have `.stretch(`.
fn lists_without_stretch(text: &str) -> Vec<usize> {
    let (code, shape) = lex(text);
    let code = String::from_utf8_lossy(&code).into_owned();
    let shape = String::from_utf8_lossy(&shape).into_owned();
    let line_of = |at: usize| code[..at].bytes().filter(|b| *b == b'\n').count() + 1;
    let mut out = Vec::new();
    let lists: Vec<(usize, usize)> = code.match_indices("LazyColumn(").map(|(at, _)| (at, "LazyColumn".len())).chain(code.match_indices("LazyVerticalGrid(").map(|(at, _)| (at, "LazyVerticalGrid".len()))).collect();
    for (at, name_len) in lists {
        // The call's arguments: to the matching parenthesis.
        let open = at + name_len;
        let mut depth = 0usize;
        let mut end = open;
        for (i, b) in shape.bytes().enumerate().skip(open) {
            match b {
                b'(' => depth += 1,
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        end = i;
                        break;
                    }
                }
                _ => {}
            }
        }
        if !code[open..end].contains(".stretch(") {
            out.push(line_of(at));
        }
    }
    for (at, _) in code.match_indices(".verticalScroll(") {
        let from = at.saturating_sub(300);
        if !code[from..at].contains(".stretch(") {
            out.push(line_of(at));
        }
    }
    out.sort();
    out
}

#[test]
fn every_vertical_list_has_the_shared_stretch() {
    assert_eq!(lists_without_stretch("LazyColumn(Modifier.fillMaxSize()) {}"), vec![1]);
    assert!(lists_without_stretch("LazyColumn(Modifier.stretch(s).fillMaxSize(), state = s) {}").is_empty());
    assert_eq!(lists_without_stretch("a()\nColumn(Modifier.fillMaxSize().verticalScroll(s)) {}"), vec![2]);
    assert!(lists_without_stretch("Column(Modifier.stretch(s).fillMaxSize().verticalScroll(s)) {}").is_empty());
    let bad: Vec<String> = kotlin_files().iter().filter(|(f, _)| !f.ends_with("/Stretch.kt")).flat_map(|(f, t)| lists_without_stretch(t).into_iter().map(move |l| format!("{f}:{l}"))).collect();
    assert!(bad.is_empty(), "vertical lists without the shared stretch overscroll (Modifier.stretch, #516): {bad:?}");
}

/// The drawables whose `<path>` carries `android:translateY` (#567): a path has no such attribute, so Android ignores it and a Material Symbols
/// path (drawn in y -960..0) lands above the canvas and the icon is blank. The move belongs on a `<group>` around the path.
fn paths_with_a_translate(text: &str) -> bool {
    text.split("<path").skip(1).any(|p| p.split('>').next().is_some_and(|attrs| attrs.contains("translateY") || attrs.contains("translateX")))
}

#[test]
fn no_drawable_moves_its_path_with_an_attribute_only_a_group_has() {
    assert!(paths_with_a_translate(r#"<vector><path android:pathData="M0-960" android:translateY="960" /></vector>"#));
    assert!(!paths_with_a_translate(r#"<vector><group android:translateY="960"><path android:pathData="M0-960" /></group></vector>"#));
    let dir = android_src().join("main/res/drawable");
    let mut bad: Vec<String> = std::fs::read_dir(&dir).expect("drawable dir").filter_map(|e| e.ok()).map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "xml"))
        .filter(|p| std::fs::read_to_string(p).is_ok_and(|t| paths_with_a_translate(&t)))
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
    bad.sort();
    assert!(bad.is_empty(), "drawables whose <path> has translateY/translateX (ignored: the icon draws off canvas; wrap the path in <group android:translateY=\"960\">): {bad:?}");
}

#[test]
fn the_stretch_is_the_platforms_and_not_one_of_our_own() {
    // #573: a list that fits is given the platform's overscroll effect (fed by nested scroll); nothing scales or springs the list by hand.
    let files = kotlin_files();
    let (_, text) = files.iter().find(|(f, _)| f.ends_with("ui/Stretch.kt")).expect("ui/Stretch.kt");
    let (code, _) = lex(text);
    let code = String::from_utf8_lossy(&code);
    assert!(code.contains("ScrollableDefaults.overscrollEffect()"), "the stretch uses the platform's overscroll effect");
    for own in ["graphicsLayer", "scaleY", "spring(", "Animatable"] {
        assert!(!code.contains(own), "ui/Stretch.kt draws its own effect ({own}): use the platform's (#573)");
    }
}

/// The source of one Android Kotlin file (`ui/CallScreen.kt`, ...), found from `kotlin_files()`.
fn kotlin_source(file: &str) -> String {
    kotlin_files().into_iter().find(|(f, _)| f == file).unwrap_or_else(|| panic!("{file} not found")).1
}

/// The call's swipe-down dismiss (#683): a committed swipe down finishes fast like Back; `releasing` is cleared at once; touches are
/// not swallowed once the sheet is released and sliding away; the underlying screen is no longer blocked while it leaves.
#[test]
fn swipe_down_dismiss_is_quick_and_does_not_block_input() {
    let call = kotlin_source("ui/CallScreen.kt");
    let root = kotlin_source("ui/Root.kt");
    let m3 = kotlin_source("ui/M3.kt");

    // Dismiss timing: a committed swipe down uses the short `Motion.dismiss`, not the lingering 200-300 ms `Motion.release` (#683).
    assert!(call.contains("drop.animateTo(height, Motion.dismiss())"), "call dismiss must use the short Motion.dismiss spec");
    assert!(!call.contains("Motion.release(height - drop.value"), "call dismiss must not use the 200-300 ms Motion.release tween");
    assert!(m3.contains("fun <T> dismiss()"), "Motion.dismiss exists");
    let dismiss_ms = m3.split("const val Dismiss =").nth(1)
        .and_then(|s| s.trim_start().split(|c: char| !c.is_ascii_digit()).next())
        .and_then(|n| n.parse::<u32>().ok()).expect("Motion.Dismiss ms");
    assert!(dismiss_ms <= 200, "dismiss is snappy, not a lingering 300 ms tween: {dismiss_ms}");
    assert!(m3.contains("tween<T>(Dismiss"), "Motion.dismiss is a short tween");

    // `releasing` is a slide-away marker only; `calls.releasing(false)` runs as soon as the slide is done, it does not linger (#683).
    assert!(call.contains("calls.releasing(true)"), "a committed swipe down marks releasing");
    assert!(call.contains("calls.releasing(false)"), "releasing is cleared when the slide is done");

    // Touches are not swallowed once the sheet is released and moving away (#683): the full-screen scrim stops intercepting pointers.
    assert!(call.contains("var dismissed by remember { mutableStateOf(false) }"), "call screen tracks its own committed dismissal");
    assert!(call.contains("call-scrim"), "the scrim keeps its test tag");
    assert!(call.contains("if (dismissed) Modifier else Modifier.pointerInput(Unit)"), "call-scrim does not intercept pointers once dismissal is committed");

    // The underlying screen is blocked only while the call covers it, not while a swipe-down sheet is sliding away (#683);
    // the call screen stays composed while it slides away.
    assert!(root.contains("val covered = going != null && callOpen"), "underlying is blocked only while the call covers it");
    assert!(!root.contains("val covered = going != null && (callOpen || releasing)"), "releasing does not block the underlying screen");
    assert!(root.contains("val callShown = going != null && (callOpen || releasing)"), "call screen stays composed while sliding away");
    assert!(root.contains("if (callShown && going != null)"), "call screen drawn while shown or sliding away");
}

/// Push setup onboarding (#685): a signed-in phone with no UnifiedPush distributor app is warned once, can dismiss it,
/// and is offered a friendly setup screen whose default is Sunup, one tap to add it to Obtainium / ObtainX, F-Droid and
/// direct-APK options, other push providers, and a "later" dismiss.
#[test]
fn push_setup_warning_and_sunup_onboarding() {
    // `hasDistributor` asks UnifiedPush for installed distributor apps (#685).
    let push = kotlin_source("push/Push.kt");
    assert!(push.contains("fun hasDistributor(context: Context): Boolean"), "Push.hasDistributor(context) exists");
    assert!(push.contains("UnifiedPush.getDistributors(context).isNotEmpty()"), "hasDistributor checks UnifiedPush.getDistributors(context).isNotEmpty()");

    // The warning rule and the model state (#685).
    let model = kotlin_source("AppModel.kt");
    assert!(model.contains("val needsPushSetup"), "AppModel exposes needsPushSetup");
    assert!(model.contains("hasDistributor"), "needsPushSetup reflects Push.hasDistributor");
    assert!(model.contains("fun dismissPushSetup"), "the warning can be dismissed");

    // The setup screen (#685).
    let setup = kotlin_source("ui/PushSetup.kt");
    // The rule: signed in, no distributor. The banner stays until a distributor is configured.
    assert!(setup.contains("fun shouldShowPushSetup(signedIn: Boolean, hasDistributor: Boolean, dismissed: Boolean = false): Boolean"), "shouldShowPushSetup(signedIn, hasDistributor, dismissed)");
    assert!(setup.contains("signedIn && !hasDistributor"), "warning when signed in and no distributor");
    // The friendly words.
    assert!(setup.contains("Enable Background Notifications"), "title: Enable Background Notifications");
    // (Sunup's package id, org.unifiedpush.distributor.sunup, is never shown: only the words people read count.)
    assert!(
        !setup.to_lowercase().replace("org.unifiedpush.distributor.sunup", "").contains("unifiedpush"),
        "no jargon: nobody needs to know what UnifiedPush is to set this up"
    );
    // Sunup is the default recommendation.
    assert!(setup.contains("Sunup"), "Sunup is offered");
    assert!(setup.contains("Recommended"), "Sunup is highlighted as recommended");
    assert!(setup.contains("RECOMMENDED = PushProvider.SUNUP") || setup.contains("RECOMMENDED = SUNUP") || setup.contains("recommended = true"), "Sunup is the default recommendation");
    // One-click add to Obtainium / ObtainX.
    assert!(setup.contains("obtainium://add/https://codeberg.org/Sunup/android"), "Add Sunup to Obtainium / ObtainX deep link");
    assert!(setup.contains("Intent.ACTION_VIEW"), "launch an intent with ACTION_VIEW");
    assert!(setup.contains("https://codeberg.org/Sunup/android/releases"), "fallback to Sunup releases when no app-store app is installed");
    // Secondary options.
    assert!(setup.contains("fdroid.app:org.unifiedpush.distributor.sunup") || setup.contains("https://f-droid.org/packages/org.unifiedpush.distributor.sunup/"), "Install via F-Droid");
    assert!(setup.contains("https://codeberg.org/Sunup/android/releases/latest"), "Direct APK (Codeberg)");
    assert!(setup.contains("obtainium://add/https://github.com/binwiederhier/ntfy-android"), "Other push providers (e.g. ntfy)");
    // Dismiss.
    assert!(setup.contains("I'll do this later") || setup.contains("Dismiss"), "Dismiss / I'll do this later");
    assert!(setup.contains("fun PushSetupSheet") || setup.contains("fun PushSetupScreen"), "a PushSetupSheet / PushSetupScreen");

    // The banner: noticeable, on the signed-in lists, opens the setup screen (#685).
    let signed_in = kotlin_source("ui/SignedIn.kt");
    assert!(signed_in.contains("PushSetupBanner") || signed_in.contains("PushSetupSheet"), "SignedIn shows the push warning banner");
    assert!(signed_in.contains("needsPushSetup"), "the banner follows AppModel.needsPushSetup");
    assert!(signed_in.contains("Background notifications are off"), "warning: Background notifications are off");
    assert!(signed_in.contains("Tap to set up notifications"), "warning: Tap to set up notifications");
}

/// TalkBack reads a reverse-layout list bottom-up unless traversal order is set (#607): the room list's container
/// is a traversal group (`isTraversalGroup = true`) and every item in it — room rows, section headers, invites —
/// carries a `traversalIndex` in visual top-to-bottom order, which for `reverseLayout` counts down from the total.
#[test]
fn room_list_reads_top_to_bottom_for_talkback() {
    let signed_in = kotlin_source("ui/SignedIn.kt");
    let channel_list = {
        let at = signed_in.find("fun ChannelList").expect("ChannelList composable");
        let rest = &signed_in[at..];
        let end = rest[1..].find("\n@Composable").map(|e| e + 1).unwrap_or(rest.len());
        &rest[..end]
    };
    // The container is one traversal group, so TalkBack reads inside it in traversalIndex order, not layout order.
    assert!(channel_list.contains("isTraversalGroup = true"), "room list container is a traversal group (#607)");
    // Every item (row/header/invite) gets a traversalIndex ...
    assert!(channel_list.contains("traversalIndex ="), "room list items set traversalIndex (#607)");
    // ... in visual top-to-bottom order: a reverse-layout list counts down from the total number of items ...
    assert!(channel_list.contains("reverseLayout"), "the room list still reverse-layouts; traversal order must compensate (#607)");
    assert!(
        channel_list.contains("traversalOrder(insertionIndex, totalItems, reverseLayout)")
            || channel_list.contains("totalItems - 1 - insertionIndex"),
        "reverse-layout items count traversalIndex from top to bottom (#607)"
    );
    // ... and the room rows are among the items that get one.
    let room_row_at = channel_list.find("RoomRow(").expect("room rows in ChannelList");
    assert!(channel_list[room_row_at..].contains("modifier = "), "room rows take a traversal-ordered modifier (#607)");
}

/// #688: a swipe onto a chat with no history still opens something. On Servers, swipe left with nothing kept for the
/// server opens the desktop's default channel (#506) and, when there is no such channel, the bottom channel in the
/// reversed Android list — the first text channel, else the first channel (`rooms.firstOrNull { !it.isVoice } ?:
/// rooms.firstOrNull()`, the top channel on desktop). On DMs, swipe right with no DM kept opens the bottom DM in the
/// reversed list (`dms.firstOrNull()`, the top DM on desktop). Both are `SwipeStep.Open`s out of `swipeStep`.
#[test]
fn swipe_step_falls_back_to_bottom_channel_and_dm_when_history_is_empty() {
    let src = std::fs::read_to_string(android_src().join("main/kotlin/dev/morpheus/app/AppModel.kt")).unwrap();
    let (code, shape) = lex(&src);
    let code = String::from_utf8_lossy(&code).into_owned();
    let shape = String::from_utf8_lossy(&shape).into_owned();
    // The `swipeStep` body, comments blanked, strings kept (`code`); braces read off `shape`.
    let at = shape.find("fun swipeStep").expect("AppModel defines swipeStep");
    let open = shape[at..].find('{').expect("swipeStep has a body") + at;
    let bytes = shape.as_bytes();
    let (mut depth, mut end, mut i) = (0i32, open, open);
    while i < bytes.len() {
        match bytes[i] {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    end = i;
                    break;
                }
            }
            _ => {}
        }
        i += 1;
    }
    let body = &code[open..=end];

    // Only fires when the swipe would otherwise do nothing.
    assert!(body.contains("SwipeStep.Nothing"), "the fallback applies when the step is Nothing (#688): {body}");
    assert!(body.contains("SwipeStep.Open"), "the fallback opens a room (#688): {body}");

    // Servers, swipe left (fingerLeft): a server with no channel history still opens a channel (#506 + #688).
    assert!(body.contains("SwipeList.SERVERS"), "servers swipe handled (#688): {body}");
    assert!(body.contains("fingerLeft"), "the server fallback is on a swipe left (#688): {body}");
    assert!(body.contains("rooms.firstOrNull { !it.isVoice } ?: rooms.firstOrNull()"), "bottom channel in the reversed list: first text, else first (#688): {body}");

    // DMs, swipe right (!fingerLeft): a DM list with no history still opens the bottom DM (#688).
    assert!(body.contains("SwipeList.DMS"), "DMs swipe handled (#688): {body}");
    assert!(body.contains("!fingerLeft"), "the DM fallback is on a swipe right (#688): {body}");
    assert!(body.contains("ScopeKind.DMS"), "the DM list is the DMS scope (#688): {body}");
    assert!(body.contains("dms.firstOrNull()"), "bottom DM in the reversed list (top on desktop) (#688): {body}");
}

/// A tiny helper to pull one composable's source out of a Kotlin file (`@Composable fun NAME ...` up to the next `@Composable`).
fn composable_body(src: &str, name: &str) -> String {
    let at = src.find(&format!("fun {name}")).unwrap_or_else(|| panic!("no `fun {name}` in source"));
    let rest = &src[at..];
    let end = rest[1..].find("\n@Composable").map(|e| e + 1).unwrap_or(rest.len());
    rest[..end].to_string()
}

/// #690/#899/#932: the call's controls are a persistent Material 3 standard bottom sheet whose peek is the top row of buttons (the
/// connected group with the hang-up a pill at its end, one balanced row), and whose expanded part holds the voice-call duration
/// timer and the rest of the controls (chat, invite, settings, the camera's flip, the folded Share screen and Camera), with no More
/// button. The timer formats with `uniffi.morpheus_ffi.callTimer(now, snapshot.startedMs)`, ticks every second, is centred muted
/// small text, tagged `call-vc-timer`.
#[test]
fn call_controls_live_in_a_persistent_sheet_with_the_timer_in_its_expanded_part() {
    let call = kotlin_source("ui/CallScreen.kt");

    // The bottom call controls are `CallControls`.
    assert!(call.contains("fun CallControls"), "bottom controls composable is CallControls (#690)");

    let body = composable_body(&call, "CallControls");

    // The timer text uses the shared FFI formatter against the call's start, ticking every second.
    assert!(
        body.contains("uniffi.morpheus_ffi.callTimer(") || body.contains("callTimer("),
        "timer text formats with uniffi.morpheus_ffi.callTimer(now, snapshot.startedMs) (#690): {body}"
    );
    assert!(body.contains("snapshot.startedMs"), "timer counts from snapshot.startedMs (#690): {body}");
    assert!(body.contains("System.currentTimeMillis"), "a live `now` is read (#690): {body}");
    assert!(body.contains("delay(1000") || body.contains("delay(1_000"), "`now` updates every second (#690): {body}");
    assert!(body.contains("LaunchedEffect"), "the ticking runs in a coroutine loop (#690): {body}");

    // Rendered as centred muted small text with a stable test tag...
    assert!(body.contains("testTag(\"call-vc-timer\")"), "timer has testTag call-vc-timer (#690): {body}");
    assert!(body.contains("MaterialTheme.colorScheme.onSurfaceVariant"), "timer is muted (#690): {body}");
    assert!(body.contains("MaterialTheme.typography.labelMedium"), "timer uses labelMedium style (#690): {body}");
    assert!(body.contains("TextAlign.Center") || body.contains("contentAlignment = Alignment.Center") || body.contains("textAlign = androidx.compose.ui.text.style.TextAlign.Center"), "timer is centred (#690): {body}");

    // #932: the peek is the top row of buttons, the group taking the rest of its width with the hang-up a pill at its end.
    let peek_at = body.find("testTag(\"call-controls-peek\")").expect("the sheet's peek row");
    let buttons_at = body.find("ConnectedGroup").expect("the dock's connected group");
    assert!(peek_at < buttons_at, "the top row is the part of the sheet that is always on screen (#932): {body}");
    assert!(body.contains("ConnectedGroup(Modifier.weight(1f))"), "the group takes the row's rest (#899): {body}");
    assert!(body.contains("HangUpPill(Modifier.width(HangUpWidth))"), "the hang-up is a pill at the end of the bar (#899): {body}");
    // A segment keeps its 48 dp target: Share screen (then Camera) wait in the expanded part rather than squeeze the row (#899).
    assert!(body.contains("if ((width - reserved) / segments() < Size.target) dockShare = false"), "Share screen moves off the row when it is too narrow (#899): {body}");
    assert!(body.contains("if ((width - reserved) / segments() < Size.target) dockCamera = false"), "Camera moves off the row when it is still too narrow (#899): {body}");
    assert!(body.contains("if (snapshot.canShareScreen && !dockShare)"), "the expanded part offers the folded Share screen (#899): {body}");
    assert!(body.contains("if (snapshot.canSendVideo && !dockCamera)"), "the expanded part offers the folded Camera (#899): {body}");
    assert!(!body.contains("expandAnim"), "the dock no longer swipes open (#900): {body}");

    // #932: the timer lives in the sheet's expanded part, below the peek, not above the top row.
    let timer_at = body.find("call-vc-timer").expect("timer tag");
    assert!(peek_at < timer_at, "timer sits below the sheet's peek, in its expanded part (#932): {body}");
    // ...and so does the rest of the controls (chat, invite, settings, the camera's flip), with no More button at all.
    for tag in ["call-chat", "call-invite-button", "call-settings", "call-camera-flip"] {
        let at = body.find(&format!("\"{tag}\"")).unwrap_or_else(|| panic!("the sheet keeps the {tag} action (#932): {body}"));
        assert!(timer_at < at || peek_at < at, "{tag} is in the expanded part (#932): {body}");
    }
    assert!(!body.contains("call-more"), "there is no More button any more (#932): {body}");
    assert!(!body.contains("moreOpen"), "nothing is hidden behind More any more (#932): {body}");
    assert!(!call.contains("MoreControlsSheet("), "the modal More sheet is gone (#932)");

    // #932: the controls are a persistent Material 3 standard bottom sheet: a peek that is always shown, a drag handle above it,
    // and it never hides (skipHiddenState), so a swipe down only returns it to the peek; its content scrolls like a sheet's.
    let panel = composable_body(&call, "CallPanel");
    assert!(panel.contains("BottomSheetScaffold("), "the controls are a Material 3 standard bottom sheet, not a modal one (#932): {panel}");
    assert!(panel.contains("rememberStandardBottomSheetState("), "the sheet is a standard sheet's state (#932): {panel}");
    assert!(panel.contains("skipHiddenState = true"), "the sheet never hides: a swipe down settles on its peek (#932): {panel}");
    assert!(panel.contains("sheetPeekHeight = CallPeek"), "the peek shows the top row of buttons (#932): {panel}");
    // #948: the handle is the app's one shared sheet handle (the M3 pill 12 dp from the sheet's top), tagged for the tests; no sheet draws M3's own
    // DragHandle (22 dp down) any more.
    assert!(panel.contains("SheetHandle(tag = \"call-controls-sheet-handle\")"), "the sheet has the shared drag handle to swipe it up (#932, #948): {panel}");
    for file in ["ui/CallScreen.kt", "ui/ActionSheet.kt", "ui/SignedIn.kt", "ui/RoomPages.kt", "ui/PeopleSheet.kt", "ui/PushSetup.kt", "ui/ShieldSheet.kt", "ui/QrLoginSheet.kt", "ui/ColourPicker.kt"] {
        assert!(!kotlin_source(file).contains("BottomSheetDefaults.DragHandle("), "{file} draws the shared SheetHandle, not Material 3's DragHandle (#948)");
    }
    assert!(!panel.contains("fillMaxWidth().testTag(\"call-controls-sheet-handle\")"), "the handle is not stretched across the sheet by a fillMaxWidth: its own 32 dp Surface stays a pill, centred by the scaffold (#932): {panel}");
    assert!(panel.contains(".verticalScroll("), "the sheet's content scrolls when it is taller than the screen (#932): {panel}");
    // (User, 2026-12-15) it must LOOK like an M3 bottom sheet barely open: its own surface, the 28 dp rounded top corners, no line.
    assert!(panel.contains("sheetContainerColor = MaterialTheme.colorScheme.surfaceContainerLow"), "the sheet has M3's own surface, a shade off the call's backdrop (#932): {panel}");
    assert!(panel.contains("sheetShape = RoundedCornerShape(topStart = Radius.sheetTop, topEnd = Radius.sheetTop)"), "the sheet's top corners are the M3 large sheet's 28 dp (#932): {panel}");
    assert!(panel.contains("Radius.sheetTop"), "the top corners are the named 28 dp M3 large sheet radius (#932): {panel}");
    assert!(kotlin_source("ui/Theme.kt").contains("val sheetTop = 28.dp"), "28 dp is the M3 large sheet's top corner (#932)");
    assert!(!panel.contains("HorizontalDivider") && !panel.contains("Divider("), "no divider line across the sheet (#932): {panel}");
    assert!(body.contains("call-controls-peek"), "the sheet's peek row is tagged (#932): {body}");
    // Back (Escape) collapses the expanded sheet before it leaves the call.
    assert!(panel.contains("BackHandler(enabled = sheet.currentValue == androidx.compose.material3.SheetValue.Expanded)"), "back collapses the expanded sheet first (#932): {panel}");
    assert!(panel.contains("sheet.partialExpand()"), "back returns the sheet to its peek (#932): {panel}");
    // #932 (review, 2026-12-15): a standard sheet lays its content out in full from the sheet's top, so at rest the hidden part
    // waits past the window; the call screen's scaffold stops at the navigation bar while the window still draws under it, so the
    // sheet draws only the part it has raised (the timer showed at the very bottom of the screen, under the gesture bar), and the
    // timer of the expanded part is not composed at rest at all, its line reserved at the same height either way.
    assert!(panel.contains("drawWithContent"), "the sheet draws only the part it has raised (#932): {panel}");
    assert!(panel.contains("sheet.requireOffset()"), "the raised height is the sheet's own offset (#932): {panel}");
    assert!(body.contains(".height(timerLine + 8.dp)"), "the timer's line is reserved at the same height whether or not it is drawn (#932): {body}");
    assert!(body.contains("if (open)"), "the timer is composed only once the sheet is on its way up (#932): {body}");
}

/// #932: the audio output switcher is its own modal Material 3 bottom sheet, the outputs as radio list items (one chosen), not a
/// compact menu at the speaker button or a dialog.
#[test]
fn the_output_switcher_is_a_modal_bottom_sheet_of_radio_rows() {
    let call = kotlin_source("ui/CallScreen.kt");
    let sheet = composable_body(&call, "OutputSheet");
    assert!(sheet.contains("ModalBottomSheet("), "the outputs are a Material 3 bottom sheet (#932): {sheet}");
    assert!(sheet.contains("testTag(\"output-panel\")"), "the sheet is tagged output-panel (#932): {sheet}");
    assert!(sheet.contains("ListItem("), "each output is a list item (#932): {sheet}");
    assert!(sheet.contains(".selectable(route.on, role = Role.RadioButton)"), "the outputs are radio rows with one chosen (#932): {sheet}");
    assert!(sheet.contains("RadioButton(selected = route.on"), "a radio button says which output is the chosen one (#932): {sheet}");
    assert!(sheet.contains("testTag(\"route-${route.key}\")"), "each output row keeps its route tag (#932): {sheet}");
    assert!(sheet.contains("testTag(\"route-icon-${route.key}\")"), "each output keeps its icon (#932): {sheet}");
    assert!(sheet.contains("rowColours("), "the output rows sit on the sheet's own surface, not on a second full-width fill (#932): {sheet}");
    assert!(!call.contains("DropdownMenu("), "the compact menu at the speaker button is gone (#932)");
}

/// #691: a fast swipe down on the call screen dismisses at once. The release velocity is real tracked velocity over a short
/// history (not the single last pointer move before release), a fast flick (`velocity > 1000f`) or a long pull
/// (`pulled > 0.15f * height`) dismisses immediately with `calls.letGo(); calls.show(false); drop.animateTo(height, Motion.dismiss())`,
/// `calls.releasing` is cleared the moment the slide finishes, underlying touches are not blocked, and no spring-back `slide`
/// can reject the fling / lock the screen.
#[test]
fn swipe_down_fast_flick_dismisses_with_proper_velocity_tracking() {
    let call = kotlin_source("ui/CallScreen.kt");
    let panel = composable_body(&call, "CallPanel");

    // Proper velocity tracking over pointer history, not the last single move (#691a).
    assert!(
        panel.contains("FlickTracker") || panel.contains("VelocityTracker"),
        "swipe-down uses a velocity tracker over pointer history (FlickTracker / VelocityTracker) (#691)"
    );
    assert!(!call.contains("speed = amount / dt * 1000f"), "not just the single last move before release (#691a)");

    // Fast flick / long pull thresholds (#691).
    assert!(call.contains("1000f"), "fast flick velocity threshold is 1000f (#691)");
    assert!(call.contains("0.15f"), "pulled threshold is 0.15f * height (#691)");

    // Immediate dismissal (#691): let go, hide, slide away fast; nothing waits on spring back.
    assert!(call.contains("drop.animateTo(height, Motion.dismiss())"), "committed swipe down slides away with Motion.dismiss (#691)");
    assert!(call.contains("calls.letGo()"), "committed swipe down lets go (#691)");
    assert!(call.contains("calls.show(false)"), "committed swipe down hides the call (#691)");
    assert!(call.contains("calls.releasing(true)"), "slide-away marks releasing (#691)");
    assert!(call.contains("calls.releasing(false)"), "releasing is cleared the moment dismiss finishes (#691)");
    assert!(call.contains("calls.releasing(false)") && call.contains("finally"), "calls.releasing(false) runs in a finally, immediately when dismiss finishes (#691)");

    // No delayed spring-back / active-slide rejection blocks the fling or the screen (#691b, #691c).
    assert!(!call.contains("if (slide?.isActive == true) return@release"), "a running slide must not reject release / onPostFling (#691b)");
    assert!(!call.contains("if (slide?.isActive == true) return"), "a running slide must not block anything (#691b)");

    // Underlying touches are not swallowed while the sheet slides away (#691c + #683).
    assert!(call.contains("if (dismissed) Modifier else Modifier.pointerInput(Unit)"), "the scrim stops intercepting pointers while dismissing (#691c)");
}

/// Account switch must not flash the previous account's lists (#689): the active sidebar is a resettable
/// `MutableStateFlow`, `accountChanged()` clears it at once (no stale `loaded = true`, no old DMs/servers), and
/// `DmsPane` renders skeletons while the list is loading or empty instead of the old account's entries.
#[test]
fn account_change_immediately_clears_sidebar_so_skeletons_show_during_switch() {
    let model = kotlin_source("AppModel.kt");
    let signed_in = kotlin_source("ui/SignedIn.kt");
    let (_, model_shape) = lex(&model);

    // The active sidebar is backed by a resettable MutableStateFlow (#689), not only a read-only stateIn.
    assert!(model.contains("MutableStateFlow<Sidebar?>"), "sidebar backing is a MutableStateFlow<Sidebar?>");
    assert!(model.contains("_rawSidebar"), "active sidebar state named _rawSidebar");

    // A reset/clear path exists and drops the active list immediately.
    assert!(model.contains("fun clearSidebar"), "a way to reset/clear the active sidebar (#689)");
    let clear_at = model.find("fun clearSidebar").expect("clearSidebar");
    let clear_rest = &model[clear_at..];
    let clear_end = clear_rest[1..].find("\n    fun ").map(|e| e + 1).unwrap_or(clear_rest.len());
    let clear_body = &clear_rest[..clear_end];
    assert!(
        clear_body.contains("_rawSidebar.value = null"),
        "clearSidebar sets _rawSidebar.value = null so bar?.loaded is false and scope is empty (#689): {clear_body}"
    );

    // `accountChanged()` clears the sidebar BEFORE switching the screen, so no old account's list shows while the new one loads.
    let shape_str = String::from_utf8_lossy(&model_shape).into_owned();
    let at = shape_str.find("fun accountChanged").expect("accountChanged");
    let rest = &shape_str[at..];
    let end = rest[1..].find("\n    fun ").map(|e| e + 1).unwrap_or(rest.len());
    let body = &rest[..end];
    assert!(body.contains("clearSidebar"), "accountChanged clears the sidebar at once (#689): {body}");
    let clear_call = body.find("clearSidebar").expect("clearSidebar call in accountChanged");
    let screen_set = body.find("_screen.value").expect("accountChanged sets _screen");
    assert!(clear_call < screen_set, "clearing happens before the screen switches (#689): {body}");

    // `DmsPane` renders skeletons (SkeletonRows(8)) while the sidebar is loading or empty, never old account rows.
    let dms_at = signed_in.find("fun DmsPane").expect("DmsPane composable");
    let dms_rest = &signed_in[dms_at..];
    let dms_end = dms_rest[1..].find("\n@Composable").map(|e| e + 1).unwrap_or(dms_rest.len());
    let dms = &dms_rest[..dms_end];
    assert!(dms.contains("SkeletonRows(8)"), "DmsPane shows SkeletonRows(8) while loading/empty (#689): {dms}");
    assert!(dms.contains("scope == null"), "DmsPane skeletons when there is no DMs scope yet (#689): {dms}");
    assert!(dms.contains("!isLoaded"), "DmsPane skeletons while not loaded (#689): {dms}");
    assert!(dms.contains("bar?.loaded ?: false"), "not-loaded defaults to false (#689): {dms}");
}

/// #694: the skeleton loaders stand in for the rows that are loading, so each one matches the real row's shape and the
/// list builds up bottom-up like the real one (the real lists are `reverseLayout`, the skeleton must not jump when it lands).
#[test]
fn skeleton_rows_match_the_real_row_shape_and_build_up_bottom_up() {
    let components = kotlin_source("ui/Components.kt");
    let signed_in = kotlin_source("ui/SignedIn.kt");
    let rows = format!("{}{}", composable_body(&components, "SkeletonItem"), composable_body(&components, "SkeletonRows"));

    // A skeleton row is the real row's shape: RowHeight (56 dp) tall, the icon centred on the row's icon line, one line of text.
    assert!(rows.contains("Modifier.height(RowHeight)"), "skeleton rows are RowHeight (56 dp) tall like the real rows (#694): {rows}");
    assert!(rows.contains("verticalAlignment = Alignment.CenterVertically"), "the skeleton row centres its icon and its one line of text (#694): {rows}");
    assert!(rows.contains("SkeletonBar(Size.avatar, Size.avatar, round = true)"), "DM skeletons draw the avatar, not a bare name bar (#694): {rows}");
    assert!(rows.contains("SkeletonBar(RowGlyph, RowGlyph, round = false)"), "channel skeletons draw the glyph, not a bare name bar (#694): {rows}");
    assert!(rows.contains("SkeletonBar((100 + (i * 31) % 90).dp, 16.dp)"), "the title is a single line, its width varying (#694): {rows}");
    // Rows sit stacked directly, at the row height, with no excess vertical spacing between them.
    assert!(!rows.contains("Arrangement.spacedBy"), "skeleton rows stack directly at the row height, no extra spacing (#694)");

    // The skeletons build up from the bottom, above the search bar, like the real lists laid out bottom-up.
    let dms = composable_body(&signed_in, "DmsPane");
    assert!(dms.contains("verticalArrangement = Arrangement.Bottom"), "DmsPane's skeleton column lays out bottom-up (#694): {dms}");
    assert!(!dms.contains("padding(top = Space.xl)"), "DmsPane's skeleton column has no top padding offset (#694): {dms}");

    let servers = composable_body(&signed_in, "ServersPane");
    assert!(servers.contains("verticalArrangement = Arrangement.Bottom"), "ServersPane's skeleton columns lay out bottom-up (#694): {servers}");
    assert!(!servers.contains("padding(top = Space.xl)"), "ServersPane's skeleton columns have no top padding offset (#694): {servers}");
}

/// #807: a server's "More channels" loading rows are the shared skeleton item (the real row's exact 56 dp shape), drawn as
/// individual list items in the bottom-first order from the shared placeholder count, and the real rows are the same 56 dp list row.
#[test]
fn more_channels_skeleton_rows_match_the_real_unjoined_rows() {
    let components = kotlin_source("ui/Components.kt");
    let skeleton = composable_body(&components, "SkeletonItem");
    assert!(skeleton.contains("Modifier.height(RowHeight)") || skeleton.contains("modifier.height(RowHeight)"), "a skeleton row is the real row's 56 dp height (#807): {skeleton}");
    let signed_in = kotlin_source("ui/SignedIn.kt");
    let real = composable_body(&signed_in, "UnjoinedChannelRow");
    assert!(real.contains("modifier.height(RowHeight)") && real.contains("ListRow("), "the real unjoined row is a 56 dp shared list row (#807): {real}");
    let list = composable_body(&signed_in, "ChannelList");
    assert!(
        !list.contains("SkeletonRows(3, avatars = false)"),
        "More channels draws real row-sized skeleton items, not one box of shared skeleton rows (#807): {list}"
    );
    assert!(list.contains("SkeletonItem("), "More channels draws one skeleton item per reserved row (#807): {list}");
    assert!(
        list.contains("scope.unjoinedPlaceholder"),
        "More channels reserves its real rows from the shared placeholder count (#807): {list}"
    );
}

/// #696, #729: the inbox screen is bottom-first with clear buttons at the bottom, no top bar, and reverse layout.
#[test]
fn inbox_screen_is_bottom_first_with_clear_buttons_at_bottom() {
    let inbox_file = kotlin_source("ui/InboxScreen.kt");
    let inbox_screen = {
        let at = inbox_file.find("fun InboxScreen").expect("InboxScreen composable");
        let rest = &inbox_file[at..];
        let end = rest[1..].find("\n@Composable").map(|e| e + 1).unwrap_or(rest.len());
        &rest[..end]
    };

    // No top bar at the top of the screen
    assert!(
        !inbox_screen.contains("topBar") || inbox_screen.contains("topBar = null"),
        "InboxScreen should have no top bar at the top of the screen"
    );

    // The inbox list sits bottom-up: the shared `BottomFirstList` reversed (#868, from reverseLayout). It is drawn by `InboxList`,
    // the same file's body the screen hands its data to.
    let inbox_list = composable_body(&inbox_file, "InboxList");
    assert!(
        inbox_list.contains("reverse = true") && inbox_list.contains("BottomFirstList(") && inbox_screen.contains("InboxList("),
        "InboxScreen should use the bottom-first list, reversed, to build up from the bottom (#868): {inbox_list}"
    );

    // The clear/mark read action is present
    assert!(
        inbox_screen.contains("mark-read") || inbox_screen.contains("Mark read") || inbox_screen.contains("Clear all"),
        "InboxScreen should have a clear/mark read action"
    );

    // #729: unread items rest comfortably at the bottom above the action bar with BoxWithConstraints and weight
    assert!(
        inbox_file.contains("BoxWithConstraints") && inbox_screen.contains("weight(1f)"),
        "InboxScreen should wrap the list in BoxWithConstraints(Modifier.weight(1f)...) (#729)"
    );
    assert!(
        inbox_file.contains("contentPadding"),
        "InboxScreen should have contentPadding for bottom reachability (#729)"
    );

    // #880: the inbox is made of the shared Material 3 blocks, nothing of its own: titled groups of list rows, M3 buttons, the shared empty
    // state and skeleton rows; no card, no button, no heading drawn by hand.
    for needed in ["SettingsGroup(", "ListRow(", "SettingsButton(", "EmptyState(", "SkeletonRows("] {
        assert!(inbox_file.contains(needed), "the inbox uses the shared {needed} (#880)");
    }
    for banned in ["Card(", "Button(", "Text(", "SectionHeader(", "HorizontalDivider(", "Color("] {
        let (code, _) = lex(&inbox_file);
        let code = String::from_utf8_lossy(&code).replace("SettingsButton(", "");
        assert!(!code.contains(banned), "the inbox draws no {banned} of its own: use the shared blocks (#880)");
    }
}

/// #895: one shared empty state, drawn in Material 3. A 96 dp secondaryContainer circle with a 48 dp onSecondaryContainer glyph,
/// a titleLarge headline on the surface and a bodyMedium line in onSurfaceVariant, centred and at most 280 dp wide, resting at the
/// bottom near the thumb (like every page), with an optional tonal action. Every screen shows this one, never an empty state of its own.
#[test]
fn empty_states_are_the_one_shared_material_3_component() {
    let components = kotlin_source("ui/Components.kt");
    let body = composable_body(&components, "EmptyState");
    for needed in [
        "MaterialTheme.colorScheme.secondaryContainer",
        "MaterialTheme.colorScheme.onSecondaryContainer",
        "MaterialTheme.typography.titleLarge",
        "MaterialTheme.typography.bodyMedium",
        "MaterialTheme.colorScheme.onSurfaceVariant",
        "Arrangement.Bottom",
        "96.dp",
        "48.dp",
        "280.dp",
        "\"empty-state-icon\"",
        "\"empty-state-action\"",
        "SettingsButtonKind.Tonal",
    ] {
        assert!(body.contains(needed), "the shared EmptyState draws the Material 3 empty state (#895): missing {needed}");
    }
    // Every screen with nothing to show shows the shared one.
    for (file, what) in [("ui/InboxScreen.kt", "the Inbox"), ("ui/SignedIn.kt", "the lists")] {
        assert!(kotlin_source(file).contains("EmptyState("), "{what} shows the shared EmptyState (#895)");
    }
    // And no screen draws an empty state of its own: the tag belongs to the component.
    for (file, text) in kotlin_files() {
        if file == "ui/Components.kt" {
            continue;
        }
        assert!(!text.contains("\"empty-state\""), "{file} draws its own empty state: use the shared EmptyState (#895)");
    }
}

/// #692: the composer's picture and lock sit with the text's start. They live in the floating label,
/// which floats up and gets small on the Material You motion curve (#502), sitting directly above the
/// input text with their left edges flush and aligned. The same labelled field is used in a thread.
#[test]
fn composer_picture_and_lock_align_with_text_start_in_chat_and_thread() {
    let room = kotlin_source("ui/RoomScreen.kt");
    let composer = composable_body(&room, "Composer");
    let label = composable_body(&room, "ChatLabel");

    // The icon row is the field's floating label: moves up and shrinks on the Material You curve (#502, #692).
    assert!(
        composer.contains("label = { ChatLabel("),
        "the picture/lock/name row is the TextField's floating label (#502, #692): {composer}"
    );

    // No hand-written offsets pulling the label off the text's natural start alignment (#692).
    assert!(
        !label.contains("Modifier.offset") && !label.contains(".offset("),
        "no offset pulling the floating label away from the input text's start (#692): {label}"
    );

    // One row of icons on the text's line: centred vertically, spaced by the shared gap.
    assert!(
        label.contains("verticalAlignment = Alignment.CenterVertically"),
        "the icons and the name share the input's vertical alignment (#692): {label}"
    );
    assert!(
        label.contains("horizontalArrangement = Arrangement.spacedBy(Space.xs)"),
        "the icon gaps use the shared Space.xs (#692): {label}"
    );

    // A thread passes the same title to the composer, so its label is the chat's aligned row.
    assert!(
        room.contains("title = title, dm = isDm, encrypted = encrypted, room = listed, server = serverOfRoom"),
        "the thread composer uses the same labelled row as the chat (#692): {room}"
    );
}

// #697: the Set status page rests at the bottom: measured by the e2e test the_set_status_page_rests_at_the_bottom (android_parity.rs); the source-grep rule that stood here passed while the page was at the top.

/// The settings pages whose rows are one rounded container per section (#838).
const SETTINGS_PAGE_FILES: &[&str] = &[
    "ui/SettingsScreen.kt",
    "ui/AccountSettings.kt",
    "ui/SecuritySettings.kt",
    "ui/ThemeSettings.kt",
    "ui/VoiceSettings.kt",
    "ui/StreamerSettings.kt",
    "ui/HelpSettings.kt",
    "ui/RoomSettingsSections.kt",
];

/// What a settings row is: the shared Material 3 rows of ui/M3.kt.
const SETTINGS_ROW_CALLS: &[&str] = &["ListRow(", "ToggleRow(", "ChoiceRow(", "CheckRow("];

/// The source with comments and string literals blanked (braces and names stay where they are), so a rule reads code, not prose.
fn code_only(src: &str) -> String {
    let chars: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                if chars[i] == '\n' {
                    out.push('\n');
                }
                i += 1;
            }
            i = (i + 2).min(chars.len());
        } else if c == '"' {
            let raw = i + 2 < chars.len() && chars[i + 1] == '"' && chars[i + 2] == '"';
            i += if raw { 3 } else { 1 };
            while i < chars.len() {
                if raw {
                    if chars[i] == '"' && i + 2 < chars.len() && chars[i + 1] == '"' && chars[i + 2] == '"' {
                        i += 3;
                        break;
                    }
                } else if chars[i] == '\\' {
                    i += 2;
                    continue;
                } else if chars[i] == '"' || chars[i] == '\n' {
                    i += 1;
                    break;
                }
                if chars[i] == '\n' {
                    out.push('\n');
                }
                i += 1;
            }
            out.push(' ');
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

/// #838: the settings pages draw their rows in the shared rounded Material 3 containers: every settings row (`ListRow`,
/// `ToggleRow`, `ChoiceRow`, `CheckRow`) of a settings page is inside a `SettingsGroup(title, tag) { rows }`, and the group
/// itself is the one component that gives the rows the Material 3 settings shape (the group's large corners at its ends,
/// the small ones between, 2 dp apart on the surface container colour). A new setting on a page that lays its own rows out
/// flat fails here, so every page keeps the Pixel/Android 12+ look.
#[test]
fn settings_page_rows_sit_in_a_settings_group() {
    // The shared component does the work once.
    let m3 = kotlin_source("ui/M3.kt");
    let group = composable_body(&m3, "SettingsGroup");
    assert!(group.contains("Arrangement.spacedBy(SettingsGroupGap)"), "the group's rows are 2 dp apart: {group}");
    assert!(group.contains("SettingsGroupBounds"), "the group lets its rows find their place at its ends: {group}");
    assert!(group.contains("MaterialTheme.typography.titleSmall"), "the group's heading is Material 3's titleSmall: {group}");
    assert!(m3.contains("containerColor = when {") && m3.contains("MaterialTheme.colorScheme.surfaceContainer"), "a grouped row sits on the surface container colour: {m3}");
    assert!(m3.contains("if (first) SettingsGroupCorner else SettingsGroupInnerCorner"), "the first row's corners are the group's: {m3}");
    assert!(m3.contains("if (last) SettingsGroupCorner else SettingsGroupInnerCorner"), "the last row's corners are the group's: {m3}");
    for row in SETTINGS_ROW_CALLS {
        let name = row.trim_end_matches('(');
        let body = composable_body(&m3, name);
        assert!(body.contains(".settingsRow()"), "{name} takes the group's corner shape by its place: {body}");
    }

    for file in SETTINGS_PAGE_FILES {
        let code = code_only(&kotlin_source(file));
        let bytes = code.as_bytes();
        let mut line_starts = vec![0usize];
        for (at, b) in bytes.iter().enumerate() {
            if *b == b'\n' {
                line_starts.push(at + 1);
            }
        }
        // Walk the braces: inside a SettingsGroup's braces (and anything nested in them) a row is one of its rows.
        let mut depth: Vec<bool> = vec![false];
        let mut segment = 0usize;
        let mut at = 0usize;
        while at < bytes.len() {
            match bytes[at] {
                b'{' => {
                    let inside = depth.last().copied().unwrap_or(false) || code[segment..at].contains("SettingsGroup(");
                    depth.push(inside);
                    segment = at + 1;
                }
                b'}' => {
                    if depth.len() > 1 {
                        depth.pop();
                    }
                    segment = at + 1;
                }
                b';' => segment = at + 1,
                _ => {}
            }
            for row in SETTINGS_ROW_CALLS {
                if bytes[at].is_ascii() && code[at..].starts_with(row) {
                    let inside = depth.last().copied().unwrap_or(false);
                    assert!(
                        inside,
                        "{file}:{}: a settings row outside a SettingsGroup (#838): {}",
                        line_starts.iter().take_while(|s| **s <= at).count(),
                        row,
                    );
                }
            }
            at += 1;
        }
    }
}

#[test]
fn settings_list_is_bottom_first() {
    let settings = kotlin_source("ui/SettingsScreen.kt");

    // The page body is the shared bottom-first scaffold (#868): its content rests at the bottom of the screen.
    assert!(
        settings.contains("BottomFirst("),
        "Settings pages use the shared bottom-first scaffold (#868): {settings}"
    );

    // Settings groups list is the shared bottom-first list, reversed, for bottom-up arrangement (#868, from reverseLayout).
    assert!(
        settings.contains("BottomFirstList(") && settings.contains("reverse = true"),
        "Settings groups list should use the shared bottom-first list, reversed, for bottom-up layout (#868)"
    );

    // Settings list has top padding to push rows into lower reach area
    assert!(
        settings.contains("padding(top = reach") || settings.contains("contentPadding"),
        "Settings screen should have top padding to push rows into lower comfortable reach area"
    );
}

/// #902: because a settings page rests at the bottom (#868), its order follows the thumb too: the row most likely
/// to be used is the lowest, the least likely the highest. On Settings home (a reversed bottom-first list, so its
/// first item is the bottom row) the profile row must be the first and Sign out the last, the top row. The phone's
/// page order (`SettingsPage::on_the_phone`, bottom-up) is held by the view-model unit test; the #902 e2e measures
/// the rows on the phone.
#[test]
fn settings_home_is_ordered_for_the_thumb() {
    let settings = kotlin_source("ui/SettingsScreen.kt");
    let body = composable_body(&settings, "SettingsGroups");
    assert!(body.contains("for (group in groups.asReversed())"), "the home draws the phone's page list reversed (its first page is the lowest): {body}");
    let home: Vec<&str> = body
        .match_indices("item(key = \"settings-home-")
        .map(|(at, _)| {
            let rest = &body[at + "item(key = \"settings-home-".len()..];
            &rest[..rest.find('"').expect("the item's key ends with a quote")]
        })
        .collect();
    assert_eq!(home.first().copied(), Some("profile"), "the list is reversed, so the profile row must be the first item: the bottom row, just above the search bar (#902): {home:?}");
    assert_eq!(home.last().copied(), Some("signout"), "Sign out must be the last item: the top row, far from the thumb (#902): {home:?}");
    assert!(home.contains(&"groups"), "the pages sit between them: {home:?}");
}

// #695, #732: the composer's TextField start padding and attach icon alignment.
// In MessageRow, the avatar center is at 32.dp from the screen edge (Space.md 12.dp + Size.avatar 40.dp / 2 = 32.dp),
// and message text starts at 64.dp (Space.md 12.dp + Size.avatar 40.dp + Space.md 12.dp = 64.dp).
// In Composer, outer row padding is Space.sm = 8.dp.
// The attach icon button (Size.target = 48.dp) has start_padding = 0.dp so its center is 8.dp + 24.dp = 32.dp (#732).
// The TextField text and floating label start at 8.dp + 48.dp + 8.dp = 64.dp (#695, #732).
#[test]
fn composer_text_field_start_padding_alignment() {
    let room = kotlin_source("ui/RoomScreen.kt");
    let composer = composable_body(&room, "Composer");

    // The attach button is centered in the rounded corner radius (center at 28.dp) (#732, #737)
    assert!(
        composer.contains("IconAction(dev.morpheus.app.R.drawable.ic_ms_add, t(\"Attach a file\"), \"attach\", onAttach")
            && composer.contains("modifier = Modifier.padding(start = inset)"),
        "the attach button must be centered in the rounded corner radius (#732, #737): {composer}"
    );

    // Where the text starts is a rendered position, not a spelling: the e2e test `the_composer_lines_up_with_the_messages_the_attach_button_with_the_avatars_and_the_text_with_the_text` (android_chat.rs) measures it (#695, #723, #732, #735, #737).
}

/// #851: the strip around the composer (dock, outer column, reply/edit banner) and around search bars must not
/// paint its own container background, so only the pill keeps a fill and the surrounding area uses the page's surface.
#[test]
fn composer_and_search_wrappers_have_no_container_background() {
    let room = kotlin_source("ui/RoomScreen.kt");
    let dock = composable_body(&room, "ComposerDock");
    assert!(!dock.contains(".background("), "ComposerDock must not paint a background (#851): {dock}");
    let banner = composable_body(&room, "ComposerBanner");
    assert!(!banner.contains(".background("), "ComposerBanner must not paint a background (#851): {banner}");
    let composer = composable_body(&room, "Composer");
    assert!(
        !composer.contains("Column(Modifier.background("),
        "Composer outer Column must not paint a background (#851): {composer}"
    );

    let list_bar = kotlin_source("ui/ListBar.kt");
    let bar = composable_body(&list_bar, "ListSearchBar");
    assert!(
        !bar.contains("Column(modifier.background(") && !bar.contains("Column(Modifier.background("),
        "ListSearchBar outer Column must not paint a background (#851): {bar}"
    );

    let search_panel = kotlin_source("ui/SearchPanel.kt");
    let panel = composable_body(&search_panel, "SearchPanel");
    assert!(!panel.contains(".background("), "SearchPanel must not paint a wrapper background (#851): {panel}");
}


/// Settings pages that are not in SETTINGS_PAGE_FILES but are reached from Settings, with the same rules (#874).
const SETTINGS_SUBPAGE_FILES: &[&str] = &["ui/BridgesScreen.kt"];

/// What a settings page may not call itself: a heading, a button or a text field. Each has a shared block (ui/SettingsBlocks.kt,
/// ui/M3.kt) that is the one place the Material 3 look of it is decided.
const SETTINGS_HAND_MADE: &[(&str, &str)] = &[
    ("SmallHeading", "a section title is a `SettingsGroup(title, tag)` (or `SettingsTitle`)"),
    ("Heading", "a section title is a `SettingsGroup(title, tag)` (or `SettingsTitle`)"),
    ("Button", "an action is a `ListRow` in a group, or a `SettingsButton`"),
    ("OutlinedButton", "an action is a `ListRow` in a group, or a `SettingsButton`"),
    ("FilledTonalButton", "an action is a `ListRow` in a group, or a `SettingsButton`"),
    ("TextButton", "an action is a `ListRow` in a group, or a `SettingsButton`"),
    ("OutlinedTextField", "an input is a `SettingsTextField`"),
    ("TextField", "an input is a `SettingsTextField`"),
    ("Slider", "a slider is a `SettingsSlider` row in a group"),
    ("LinearProgressIndicator", "a level is a `SettingsMeter` row in a group"),
    ("OutlinedCard", "a choice among looks is a `SettingsTile` in a `SettingsTileGrid`"),
];

/// #874: every Settings page is built from the shared settings blocks. A page that draws its own heading, button or text field (the
/// look of the Account, Security, Voice, Help and Bridges pages before this rule: loose headings, pill buttons, plain text between
/// containers) fails here.
#[test]
fn settings_pages_are_made_of_the_shared_settings_blocks() {
    let blocks = kotlin_source("ui/SettingsBlocks.kt");
    for block in ["SettingsButton", "SettingsNote", "SettingsTitle", "SettingsTextField", "SettingsInfoRow", "SettingsTileGrid", "SettingsTile"] {
        assert!(blocks.contains(&format!("fun {block}(")), "the shared settings block {block} is in ui/SettingsBlocks.kt");
    }
    assert!(blocks.contains("MaterialTheme.typography.titleSmall") && blocks.contains("MaterialTheme.typography.bodyMedium"), "the blocks use the Material 3 type scale");
    let mut found = Vec::new();
    for file in SETTINGS_PAGE_FILES.iter().chain(SETTINGS_SUBPAGE_FILES) {
        // A room's own settings sections (ui/RoomSettingsSections.kt) are the room's, not Settings pages.
        if *file == "ui/RoomSettingsSections.kt" {
            continue;
        }
        let code = code_only(&kotlin_source(file));
        let bytes = code.as_bytes();
        let mut at = 0;
        while at < bytes.len() {
            if is_ident(bytes[at]) {
                let start = at;
                while at < bytes.len() && is_ident(bytes[at]) {
                    at += 1;
                }
                let name = &code[start..at];
                let declared = code[..start].trim_end().ends_with("fun");
                if at < bytes.len() && bytes[at] == b'(' && !declared {
                    if let Some((_, why)) = SETTINGS_HAND_MADE.iter().find(|(n, _)| *n == name) {
                        let line = code[..start].matches('\n').count() + 1;
                        found.push(format!("{file}:{line}: {name}( drawn by the page: {why}"));
                    }
                }
            } else {
                at += 1;
            }
        }
    }
    assert!(found.is_empty(), "settings pages draw their own parts (#874):\n{}", found.join("\n"));
}

/// The pages the long-press sheets open (#927): they are settings pages too, made of the shared blocks rather than of their own
/// headings, buttons and fields (the loose outlined fields, the small filled Save at the left, the full-width outlined buttons
/// these pages had before this rule).
const SHEET_PAGE_BODIES: &[(&str, &str)] = &[
    ("ui/RoomPages.kt", "InvitePage"),
    ("ui/RoomPages.kt", "CreatePage"),
    ("ui/RoomPages.kt", "EditPage"),
    ("ui/RoomPages.kt", "PrivacyPage"),
    ("ui/RoomPages.kt", "ReportPage"),
    ("ui/RoomPages.kt", "ReportUserPage"),
    ("ui/RoomPages.kt", "NicknamePage"),
    ("ui/RoomPages.kt", "StatusPage"),
    ("ui/RoomPages.kt", "LockSetPage"),
    ("ui/RoomPages.kt", "LockRemovePage"),
    ("ui/RoomPages.kt", "CreateServerPage"),
    ("ui/RoomPages.kt", "CategoryPage"),
    ("ui/RoomPages.kt", "ProfilePage"),
    ("ui/RoomPages.kt", "LeavePage"),
    ("ui/RoomPages.kt", "RenameFolderPage"),
    ("ui/RoomPages.kt", "ReactionsPage"),
    ("ui/RoomPages.kt", "FullProfilePage"),
    ("ui/ChannelOrderPage.kt", "ChannelOrderPage"),
    ("ui/ModViewPage.kt", "ModViewPage"),
    ("ui/RoomSettingsSections.kt", "PermissionsSection"),
    ("ui/RoomSettingsSections.kt", "EmojiSection"),
];

/// #927: the pages a sheet opens are the Settings pages' Material 3 blocks: each one is built of `SettingsGroup`s of rows, and draws
/// none of its own headings, buttons, fields or cards — a value the user types is typed in the dialog its row opens (#881), and the
/// page's action is a row (the last one, at the foot near the thumb, #902).
#[test]
fn the_pages_the_sheets_open_are_made_of_the_shared_settings_blocks() {
    for (file, page) in SHEET_PAGE_BODIES {
        let source = kotlin_source(file);
        let body = composable_body(&code_only(&source), page);
        assert!(!body.is_empty(), "{file}: {page} is not a composable?");
        assert!(body.contains("SettingsGroup("), "{file}: {page} is made of SettingsGroups (#927): {body}");
        let rows = ["ListRow(", "ToggleRow(", "ChoiceRow(", "CheckRow(", "SettingsInfoRow("].iter().any(|row| body.contains(row));
        assert!(rows, "{file}: {page} holds its things in rows of its groups (#927): {body}");
        // The page itself draws no heading, button, field, slider or card: each has its shared block (SettingsBlocks.kt, M3.kt).
        for (call, why) in [
            ("SmallHeading(", "a section title is a `SettingsGroup(title, tag)`"),
            ("SectionHeader(", "a section title is a `SettingsGroup(title, tag)`"),
            ("Button(", "an action is a `ListRow`, or a `SettingsButton`"),
            ("OutlinedButton(", "an action is a `ListRow`, or a `SettingsButton`"),
            ("FilledTonalButton(", "an action is a `ListRow`, or a `SettingsButton`"),
            ("TextButton(", "an action is a `ListRow`, or a `SettingsButton`"),
            ("OutlinedTextField(", "the text is typed in the dialog its row opens (`SettingsTextDialog`, #881)"),
            ("TextField(", "the text is typed in the dialog its row opens (`SettingsTextDialog`, #881)"),
            ("Slider(", "a slider is a `SettingsSlider` row in a group"),
            ("LinearProgressIndicator(", "a level is a `SettingsMeter` row in a group"),
            ("OutlinedCard(", "a choice among looks is a `SettingsTile` in a `SettingsTileGrid`"),
        ] {
            assert!(!body.contains(call), "{file}: {page} draws {call} itself (#927): {why}: {body}");
        }
        // And no text field of its own at all: every field is inside the dialog its row opens.
        assert!(!body.contains("SettingsTextField("), "{file}: {page} keeps a text field on the page itself (#881, #927): {body}");
    }
}

/// What a title bar is on the phone: the shared `TopBar` or any Material 3 top app bar, and the tags a bar's title carries.
const TITLE_BARS: &[&str] = &["TopBar(", "TopAppBar(", "CenterAlignedTopAppBar(", "MediumTopAppBar(", "LargeTopAppBar(", "titleTag"];

/// #896: the files that may draw a title bar, and why. Every other Android screen opens on its content.
const TITLE_BAR_ALLOWED: &[(&str, &str)] = &[
    ("ui/Components.kt", "the shared TopBar itself: the one place a bar is drawn, for the screenshot previews in src/test; no app screen calls it"),
    ("ui/CallScreen.kt", "a call's own media chrome, not a page: #896 leaves the call screen's media UI alone"),
];

/// The top-level argument spans of the call whose `(` is at `open`: `(start, end)` inside each argument.
fn top_level_args(shape: &[u8], open: usize) -> Vec<(usize, usize)> {
    let end = close_paren(shape, open);
    let mut spans = Vec::new();
    let mut depth = 0i32;
    let mut start = open + 1;
    for (i, &c) in shape.iter().enumerate().take(end.saturating_sub(1)).skip(open + 1) {
        match c {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b',' if depth == 0 => {
                spans.push((start, i));
                start = i + 1;
            }
            _ => {}
        }
    }
    spans.push((start, end.saturating_sub(1)));
    spans
}

/// #896: no Android screen has a title bar. A screen opens on its content (bottom-first, #868); if it needs its name, that name is the
/// first section header inside the content (`SmallHeading`, `SettingsGroup(title, ..)`, `SettingsTitle`), never a bar across the top
/// and never words in the screen's top slot. Back is the system gesture, so the bar's navigation icon goes with it (#481). #878 did
/// this for the Settings pages; this is every screen, with [`TITLE_BAR_ALLOWED`] for the ones still to move.
#[test]
fn screens_have_no_title_bar() {
    let mut found = Vec::new();
    for (file, text) in kotlin_files() {
        if TITLE_BAR_ALLOWED.iter().any(|(f, _)| *f == file) {
            continue;
        }
        let (code, shape) = lex(&text);
        let code_s = String::from_utf8_lossy(&code).into_owned();
        for bar in TITLE_BARS {
            for at in find_all(&code, bar) {
                // A declaration (`fun TopBar(`) is the component itself, and a longer name ending the same way is another call.
                if code_s[..at].trim_end().ends_with("fun") || (at > 0 && is_ident(code[at - 1])) {
                    continue;
                }
                found.push(format!("{file}:{}: {bar} on a screen: a screen has no title bar, its first section's header names it", line_of(&code, at)));
            }
        }
        // A screen's top slot holds its controls (a search field), never words: a title hand-drawn there instead of a bar is no better.
        for at in find_all(&code, "ScreenScaffold(") {
            if code_s[..at].trim_end().ends_with("fun") {
                continue;
            }
            let open = at + "ScreenScaffold".len();
            let Some((start, end)) = top_level_args(&shape, open).into_iter().nth(1) else { continue };
            let top = String::from_utf8_lossy(&code[start..end]).into_owned();
            let words = top.contains("Text(") || top.contains("titleTag") || top.contains("-title\"") || top.contains("titleStyle");
            if words {
                found.push(format!("{file}:{}: a screen draws words in its top slot: {}", line_of(&code, at), top.trim()));
            }
        }
    }
    assert!(found.is_empty(), "Android screens have a title bar (#896):\n{}", found.join("\n"));
}

/// Settings text fields that are still inline on their page (their file, their test tag): the debt this rule stops growing. Each moves
/// into a dialog or sheet like the display name did (#878); then its line goes from here. None are left (#881).
const INLINE_TEXT_FIELDS_TODO: &[(&str, &str)] = &[];

/// The calls whose argument or trailing lambda is a dialog or a sheet: a text field inside one is not on the page.
const DIALOG_CALLS: &[&str] = &["ConfirmDialog", "AlertDialog", "Dialog", "ModalBottomSheet", "ActionSheet"];

/// The names of the calls whose `( .. )` argument list contains `at`, innermost first.
fn enclosing_calls(shape: &[u8], at: usize) -> Vec<String> {
    let mut names = Vec::new();
    let mut depth = 0i32;
    let mut i = at;
    while i > 0 {
        i -= 1;
        match shape[i] {
            b')' => depth += 1,
            b'(' => {
                if depth > 0 {
                    depth -= 1;
                } else {
                    names.push(ident_before(shape, i));
                }
            }
            _ => {}
        }
    }
    names
}

/// #878: no settings page has a text field in its rows. A value the user types (a name, a code) is a settings row (the headline, the
/// value under it) that opens a dialog or sheet with the field, the Google settings pattern: an outlined box among rounded rows
/// looks out of place and takes the page's rhythm with it. A `SettingsTextField` is allowed inside a dialog or sheet.
#[test]
fn settings_pages_have_no_inline_text_field() {
    let mut found = Vec::new();
    for file in SETTINGS_PAGE_FILES.iter().chain(SETTINGS_SUBPAGE_FILES) {
        if *file == "ui/RoomSettingsSections.kt" {
            continue;
        }
        let source = kotlin_source(file);
        let code = code_only(&source);
        let lines: Vec<&str> = source.lines().collect();
        for at in find_all(code.as_bytes(), "SettingsTextField(") {
            if code[..at].trim_end().ends_with("fun") {
                continue;
            }
            let line = line_of(code.as_bytes(), at);
            let in_dialog = enclosing_calls(code.as_bytes(), at).iter().chain(enclosing_lambdas(code.as_bytes(), at).iter()).any(|n| DIALOG_CALLS.contains(&n.as_str()));
            let text = lines.get(line - 1).copied().unwrap_or("");
            let known = INLINE_TEXT_FIELDS_TODO.iter().any(|(f, tag)| f == file && text.contains(&format!("\"{tag}\"")));
            if !in_dialog && !known {
                found.push(format!("{file}:{line}: a text field on the page itself: make it a settings row that opens a dialog with the field: {}", text.trim()));
            }
        }
    }
    assert!(found.is_empty(), "settings pages have an inline text field (#878):\n{}", found.join("\n"));
}

/// #878: there is no You page. The avatar button (MeButton) opens Settings itself, and Settings home carries what the You page had: the
/// profile row on top (a tap edits the profile), Switch account and Sign out (danger, in a group of its own). No `Tab.Profile` page, no
/// `ProfilePane`, and no separate "Set status" or "Settings" row on the home.
#[test]
fn the_avatar_button_opens_settings_and_there_is_no_you_page() {
    let bar = code_only(&kotlin_source("ui/ListBar.kt"));
    let me = composable_body(&bar, "MeButton");
    assert!(me.contains("openSettings("), "the avatar button opens Settings: {me}");
    assert!(!me.contains("Tab.Profile"), "the avatar button no longer opens a You tab");
    let signed_in = code_only(&kotlin_source("ui/SignedIn.kt"));
    assert!(!signed_in.contains("ProfilePane"), "there is no You page (#878)");
    let home = code_only(&kotlin_source("ui/SettingsScreen.kt"));
    for tag in ["profile-row", "account-switch", "sign-out"] {
        let tagged = format!("\"{tag}\"");
        // (strings are blanked in code_only: read the raw source for tags)
        assert!(kotlin_source("ui/SettingsScreen.kt").contains(&tagged), "Settings home has {tag}");
    }
    let raw = kotlin_source("ui/SettingsScreen.kt");
    assert!(!raw.contains("\"status-button\"") && !raw.contains("\"settings-button\""), "Settings home has no Set status button and no Settings row");
    assert!(raw.contains("danger = true"), "Sign out is danger");
    assert!(home.contains("fun HomeProfile"), "the profile row is on Settings home");
}

/// #878: one place for each thing. Switch account and Sign out are on Settings home only (not again on the profile page), and the profile
/// page (My Account) is reached by the profile row, so the home's list of pages does not list it a second time. The profile page keeps the
/// account and device, Scan Desktop QR Code and the Manage account link, with the picture actions together (Choose, Remove), then the
/// display name, then the status.
#[test]
fn settings_home_is_the_one_place_for_accounts_and_the_profile_page_is_not_listed_twice() {
    let account = kotlin_source("ui/AccountSettings.kt");
    for tag in ["settings-switch-account", "settings-sign-out", "askSignOut", "openAccountSwitcher"] {
        assert!(!account.contains(tag), "the profile page has no {tag}: Switch account and Sign out are on Settings home");
    }
    for tag in ["settings-account", "scan-desktop-qr", "manage-account"] {
        assert!(account.contains(&format!("\"{tag}\"")), "the profile page keeps {tag}");
    }
    let at = |tag: &str| account.find(&format!("\"{tag}\"")).unwrap_or_else(|| panic!("{tag} on the profile page"));
    assert!(at("own-picture") < at("own-picture-remove") && at("own-picture-remove") < at("own-name-row") && at("own-name-row") < at("own-status-row"), "picture, remove picture, display name, status, in that order");
    let home = kotlin_source("ui/SettingsScreen.kt");
    assert!(home.contains("it.key != \"Account\""), "Settings home does not list My Account: the profile row is the way in");
}

/// #879: a slider and a level meter on a settings page are rows of a group (the shared `SettingsSlider` and `SettingsMeter` of ui/M3.kt, on
/// the group's container colour with the group's corners), not a bare control on the page; the themes are tiles in a "Theme" group.
#[test]
fn settings_sliders_and_meters_are_grouped_rows_and_themes_are_tiles() {
    let m3 = kotlin_source("ui/M3.kt");
    let frame = composable_body(&m3, "ControlRow");
    assert!(frame.contains(".settingsRow()"), "a slider or meter row takes the group's corner shape by its place: {frame}");
    assert!(frame.contains("rowColours("), "a slider or meter row sits on the group's container colour: {frame}");
    for row in ["SettingsSlider", "SettingsMeter"] {
        assert!(composable_body(&m3, row).contains("ControlRow("), "{row} is drawn in the shared frame");
    }
    assert!(composable_body(&m3, "SettingsMeter").contains("LinearProgressIndicator"), "the meter is Material 3's progress indicator");
    for file in ["ui/VoiceSettings.kt", "ui/ThemeSettings.kt"] {
        let code = code_only(&kotlin_source(file));
        for call in ["SettingsSlider(", "SettingsMeter("] {
            let mut from = 0;
            while let Some(at) = code[from..].find(call).map(|i| i + from) {
                from = at + call.len();
                if code[..at].trim_end().ends_with("fun") {
                    continue;
                }
                let before = &code[..at];
                let open = before.rfind("SettingsGroup(").unwrap_or_else(|| panic!("{file}: {call} outside a SettingsGroup"));
                let braces = before[open..].matches('{').count() as i64 - before[open..].matches('}').count() as i64;
                assert!(braces > 0, "{file}: {call} is not inside the SettingsGroup that opened at byte {open}");
            }
        }
    }
    let voice = kotlin_source("ui/VoiceSettings.kt");
    assert!(voice.contains("\"share-size\"") && voice.contains("\"share-fps\""), "Screen share quality is two groups, Resolution and Frame rate");
    let theme = kotlin_source("ui/ThemeSettings.kt");
    assert!(theme.contains("SettingsGroup(t(\"Theme\"), \"theme\")") && theme.contains("SettingsTileGrid("), "the themes are tiles in the Theme group");
}

/// What makes a body bottom-first: the shared scaffold (`BottomFirst` for forms, `BottomFirstList` for choices), or the bottom-first
/// quick finder a picker hosts.
const BOTTOM_FIRST_MARKERS: &[&str] = &["BottomFirst(", "BottomFirstList(", "QuickFind("];

/// Pages, pickers and forms that need not use the scaffold: (file, composable, why). A modal bottom sheet and a dialog are already
/// anchored in the thumb's reach; the sign-in form comes before the app is open.
const BOTTOM_FIRST_EXEMPT: &[(&str, &str, &str)] = &[
    ("ui/SignIn.kt", "SignInScreen", "the sign-in form comes before the app is open and is centred as a login form, not a page of the app"),
    ("ui/PeopleSheet.kt", "PeopleSheet", "a Material 3 modal bottom sheet is already anchored at the bottom of the screen, in the thumb's reach (#868)"),
];

/// #868 (from #612 and #697): every Android page, picker and short form is bottom-first, on the shared scaffold. Its content rests at
/// the bottom of the screen near the thumb (the room above the first item lets it come down), lists of choices fill upward from the
/// bottom, and a page that is loading shows skeleton rows in the real rows' shape and place. `android_rules` has stopped pages and
/// pickers from drifting: PageFrame is the scaffold, every RoomPageHost kind is a page, and every whole screen names it. A new page
/// has to adopt it, or add itself to the exempt list with the reason.
#[test]
fn every_android_page_picker_and_form_is_bottom_first() {
    let m3 = kotlin_source("ui/M3.kt");
    let pages = kotlin_source("ui/RoomPages.kt");

    // The shared scaffold: a column whose content rests at the bottom (and scrolls when it does not fit), and a list that fills upward.
    let column = composable_body(&m3, "BottomFirst");
    assert!(column.contains("verticalArrangement = Arrangement.spacedBy(Space.md, Alignment.Bottom)"), "BottomFirst rests its content at the bottom (#868): {column}");
    assert!(column.contains("verticalScroll(state"), "a bottom-first body that does not fit still scrolls (#868): {column}");
    assert!(column.contains("reverseScrolling = reverse"), "a body that must rest at its end starts there (#868): {column}");
    let list = composable_body(&m3, "BottomFirstList");
    assert!(list.contains("verticalArrangement = Arrangement.spacedBy(spacing, Alignment.Bottom)"), "BottomFirstList fills upward from the bottom (#868): {list}");
    assert!(list.contains("reverseLayout = reverse"), "BottomFirstList can start a scrolling list at its last item (#868): {list}");

    // PageFrame is the scaffold, so every pushed page that uses it is bottom-first at once (and keeps its tag and top bar).
    let frame = composable_body(&pages, "PageFrame");
    assert!(frame.contains("BottomFirst(\"page-list\""), "PageFrame is the shared bottom-first scaffold (#868): {frame}");
    assert!(!frame.contains("bottomFirst"), "PageFrame has no opt-out any more: every page rests at the bottom (#868): {frame}");

    // Every kind the RoomPageHost opens is a bottom-first page: the pushed ones use PageFrame, and the few whole screens it opens
    // (mod view, channel order, select text) carry the shared scaffold themselves.
    let pushed: &[(&str, &str, bool)] = &[
        ("ui/RoomPages.kt", "InvitePage", true), ("ui/RoomPages.kt", "CreatePage", true), ("ui/RoomPages.kt", "EditPage", true), ("ui/RoomPages.kt", "PrivacyPage", true),
        ("ui/RoomPages.kt", "ReactionsPage", true), ("ui/RoomPages.kt", "PinnedPage", false), ("ui/RoomPages.kt", "FullMessagePage", true), ("ui/SelectText.kt", "SelectTextPage", false), ("ui/RoomPages.kt", "ReportPage", true),
        ("ui/RoomPages.kt", "RenameFolderPage", true), ("ui/RoomPages.kt", "UnlockPage", true), ("ui/RoomPages.kt", "LockSetPage", true), ("ui/RoomPages.kt", "LockRemovePage", true), ("ui/RoomPages.kt", "LeavePage", true),
        ("ui/RoomPages.kt", "CategoryPage", true), ("ui/RoomPages.kt", "CreateServerPage", true), ("ui/RoomPages.kt", "StatusPage", true), ("ui/RoomPages.kt", "NicknamePage", true), ("ui/RoomPages.kt", "ProfilePage", true),
        ("ui/RoomPages.kt", "FullProfilePage", true), ("ui/ModViewPage.kt", "ModViewPage", false), ("ui/ChannelOrderPage.kt", "ChannelOrderPage", false), ("ui/LinkPreviewPage.kt", "LinkPreviewPage", true), ("ui/RoomPages.kt", "ReportUserPage", true),
    ];
    let host = composable_body(&pages, "RoomPageHost");
    let mut opened: Vec<String> = Vec::new();
    for line in host.lines() {
        let line = line.trim();
        if !line.starts_with('"') {
            continue;
        }
        let Some((_, call)) = line.split_once("->") else { continue };
        let name: String = call.trim().split(['(', ' ']).next().unwrap_or_default().to_owned();
        if name.is_empty() {
            continue;
        }
        assert!(
            pushed.iter().any(|(_, p, _)| *p == name.as_str()) || name == "PageFrame",
            "RoomPageHost opens {name}, which is not in the bottom-first page list (#868): add it there and make it bottom-first"
        );
        opened.push(name);
    }
    for (file, name, frame) in pushed {
        assert!(opened.iter().any(|o| o.as_str() == *name), "the bottom-first page list names {name}, but RoomPageHost never opens it (#868)");
        let body = composable_body(&kotlin_source(*file), *name);
        if *frame {
            assert!(body.contains("PageFrame("), "{name} is a pushed page and must use PageFrame, the bottom-first scaffold (#868): {body}");
        } else {
            assert!(
                BOTTOM_FIRST_MARKERS.iter().any(|m| body.contains(*m)),
                "{name} is opened by RoomPageHost and must be bottom-first on the shared scaffold (#868): {body}"
            );
        }
    }

    // Every whole screen: its own bottom-first body, or the picker it hosts, or a reason in the exempt list.
    let screens: &[(&str, &str)] = &[
        ("ui/BridgesScreen.kt", "BridgesScreen"),
        ("ui/ChannelOrderPage.kt", "ChannelOrderPage"),
        ("ui/ModViewPage.kt", "ModViewPage"),
        ("ui/ReorderScreen.kt", "ReorderScreen"),
        ("ui/RoomInfo.kt", "RoomInfo"),
        ("ui/SecurityScreen.kt", "SecurityScreen"),
        ("ui/SelectText.kt", "SelectTextPage"),
        ("ui/SearchPanel.kt", "SearchPanel"),
        ("ui/SettingsScreen.kt", "SettingsLayer"),
        ("ui/NewScreen.kt", "NewScreen"),
        ("ui/Switcher.kt", "QuickFind"),
        ("ui/InboxScreen.kt", "InboxScreen"),
        ("ui/ShareScreen.kt", "ShareScreen"),
        ("ui/PeopleSheet.kt", "PeopleSheet"),
        ("ui/SignIn.kt", "SignInScreen"),
    ];
    for (file, name) in screens {
        let source = kotlin_source(*file);
        let body = composable_body(&source, *name);
        let exempt = BOTTOM_FIRST_EXEMPT.iter().any(|(f, n, _)| f == file && n == name);
        if exempt {
            continue;
        }
        // A screen may hand its body to a helper in the same file (the inbox's list): it is bottom-first when that helper is.
        let delegated = source.split("\n@Composable").any(|chunk| {
            let Some(at) = chunk.find("fun ") else { return false };
            let helper: String = chunk[at + 4..].chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            !helper.is_empty()
                && helper != *name
                && body.contains(&format!("{helper}("))
                && BOTTOM_FIRST_MARKERS.iter().any(|m| chunk.contains(*m))
        });
        assert!(
            delegated || BOTTOM_FIRST_MARKERS.iter().any(|m| body.contains(*m)),
            "{file}: {name} is a page, picker or form and must use the shared bottom-first scaffold (#868), or be in BOTTOM_FIRST_EXEMPT with a reason: {body}"
        );
    }

    // The exempt list cannot grow stale: every entry is a real composable and really needs its reason (nothing else uses the scaffold).
    for (file, name, why) in BOTTOM_FIRST_EXEMPT {
        assert!(!why.trim().is_empty(), "the exemption for {file}: {name} says why (#868)");
        let body = composable_body(&kotlin_source(*file), *name);
        assert!(
            !BOTTOM_FIRST_MARKERS.iter().any(|m| body.contains(*m)),
            "{file}: {name} uses the bottom-first scaffold now, so its exemption is stale (#868)"
        );
    }
    // No screen can slip past the list: every `ScreenScaffold(` call sits in a composable the lists above cover (PageFrame is the
    // pages' frame and RoomScreen is the chat). A new standalone screen has to be added here and made bottom-first.
    let mut covered: Vec<&str> = screens.iter().map(|(_, n)| *n).collect();
    covered.extend(pushed.iter().map(|(_, n, _)| *n));
    covered.extend(["PageFrame", "RoomScreen", "ScreenScaffold"]);
    for (file, text) in kotlin_files() {
        let (code, _) = lex(&text);
        let code = String::from_utf8_lossy(&code).into_owned();
        for (at, _) in code.match_indices("ScreenScaffold(") {
            let before = &code[..at];
            let anchor = before.rfind("\n@Composable").map(|i| i + 1).unwrap_or(0);
            let enclosing = &code[anchor..];
            let start = enclosing.find("fun ").map(|i| i + 4).unwrap_or(0);
            let name: String = enclosing[start..].chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            let line = before.bytes().filter(|b| *b == b'\n').count() + 1;
            assert!(
                covered.contains(&name.as_str()),
                "{file}:{line}: {name} opens a ScreenScaffold but is not in the bottom-first list (#868): add it there and make it bottom-first, or put it in BOTTOM_FIRST_EXEMPT with a reason"
            );
        }
    }
}

/// #891: the three pages the composer's chips open are one design now: Material 3 pages made of the shared blocks, with no title
/// bar (#896). Search is the shared search field at the very bottom under its results, each a list row with the sender and the match
/// marked; Pins is a group of list rows with an unpin button and the shared empty state; Info is one scrolling bottom-first list of
/// groups, Leave (danger, least used) above the members (which rest at the thumb) and the room's header the list's first content,
/// directly above Leave, so nothing is pinned above the scroll. No page draws its own heading, button or empty state.
#[test]
fn the_search_pins_and_info_pages_are_material_3_on_the_shared_blocks() {
    let bars = |body: &str, page: &str| {
        for bar in TITLE_BARS {
            assert!(!body.contains(bar), "{page} has a title bar ({bar}): a page opens on its content (#891, #896): {body}");
        }
    };
    let hand_made = |body: &str, page: &str| {
        for made in ["SmallHeading(", "SectionHeader(", "OutlinedTextField(", "Button(", "FilledTonalButton(", "TextButton("] {
            assert!(!body.contains(made), "{page} draws its own {made}: use the shared Material 3 blocks (#891): {body}");
        }
    };

    // Search: no title bar; the field rests at the bottom, under the results; a match is a list row (sender, when, the message with
    // the match marked); nothing found is the shared empty state and a search still looking is skeleton rows of a result row's size.
    let search_file = kotlin_source("ui/SearchPanel.kt");
    let search = composable_body(&search_file, "SearchPanel");
    bars(&search, "SearchPanel");
    hand_made(&search, "SearchPanel");
    let results = search.find("BottomFirstList(\"search-results\"").unwrap_or_else(|| panic!("the search results are the shared bottom-first list: {search}"));
    let field = search.find("SearchField(").unwrap_or_else(|| panic!("the search field is the shared SearchField: {search}"));
    assert!(results < field, "the search field rests at the bottom, under the results (#891): {search}");
    for needed in ["Modifier.weight(1f)", "\"search-none\"", "EmptyState("] {
        assert!(search.contains(needed), "the search page uses the shared Material 3 parts (#891): missing {needed}");
    }
    // The skeleton rows and their list items are the page's own helper, in the same file ("search-skeleton" names them).
    for needed in ["search-skeleton", "ListItem(", "SkeletonBar(", "highlight = query"] {
        assert!(search_file.contains(needed), "the search page uses the shared Material 3 parts (#891): missing {needed}");
    }
    let hit = composable_body(&search_file, "SearchHit");
    assert!(hit.contains("ListRow(") && hit.contains("leading = { Avatar("), "a match is a list row with the sender's picture (#891): {hit}");
    assert!(hit.contains("overline = hit.sender") && hit.contains("highlight = query"), "a match says who sent it and marks the match (#891): {hit}");

    // Pins: no title bar; the pins are list rows in a group (the sender, when, the message, a picture's thumbnail), an unpin button
    // on each, skeleton rows while they load, and the shared empty state when nothing is pinned.
    let pages = kotlin_source("ui/RoomPages.kt");
    let pins = composable_body(&pages, "PinnedPage");
    bars(&pins, "PinnedPage");
    hand_made(&pins, "PinnedPage");
    assert!(!pins.contains("PageFrame("), "the pins page has no title bar, so it is not PageFrame (#891): {pins}");
    for needed in ["ScreenScaffold(\"page-pinned\"", "BottomFirstList(", "\"pinned-list\"", "SettingsGroup(", "SettingsInfoRow(", "EmptyState(", "\"pinned-empty\"", "SkeletonRows(", "\"unpin-", "\"pinned-when\"", "PinnedThumb("] {
        assert!(pins.contains(needed), "the pins page uses the shared Material 3 parts (#891): missing {needed}");
    }

    // Info (#951, reversed from #891): no title bar; one scrolling list of groups, notifications as the shared choice rows; the
    // encryption line has its lock; the room's header (picture, name, topic) rests at the bottom where the page opens, then Leave
    // (danger), files, privacy, notifications and, at the very top, the people in one rounded group per kind with the role at the
    // far right of each row; nothing is pinned above the scroll.
    let info = kotlin_source("ui/RoomInfo.kt");
    let body = composable_body(&info, "RoomInfo");
    bars(&body, "RoomInfo");
    hand_made(&body, "RoomInfo");
    for needed in [
        "ScreenScaffold(\"room-info-screen\", {})",
        "BottomFirstList(", "\"room-info-list\"",
        "SettingsGroup(t(\"Members\"), \"info-members\")",
        "SettingsGroup(t(\"Notifications\"), \"info-notify\")",
        "SettingsGroup(t(\"Privacy & encryption\"), \"info-privacy\")",
        "SettingsGroup(t(\"Files\"), \"info-files\")",
        "ChoiceRow(", "ListRow(", "SettingsInfoRow(",
        "SkeletonRows(", "SettingsGroup(section.first, \"info-members-$at\")", "\"member-role-", "\"info-name\"", "\"info-lock\"", "\"leave-room\"",
    ] {
        assert!(body.contains(needed), "the info page uses the shared Material 3 parts (#891): missing {needed}");
    }
    let at = |what: &str| body.find(what).unwrap_or_else(|| panic!("the info page has {what}: {body}"));
    // A reversed list is drawn from its bottom: the first item in the source is the lowest on screen.
    assert!(at("\"info-header\"") < at("\"leave-room\"") && at("\"leave-room\"") < at("\"info-files\"") && at("\"info-files\"") < at("\"info-privacy\"") && at("\"info-privacy\"") < at("\"info-notify\"") && at("\"info-notify\"") < at("\"info-members-$at\""), "the info page, from the bottom up: header, Leave, files, privacy, notifications, then the people at the top (#951)");
    let leave = &body[at("\"leave-room\"")..];
    assert!(leave.contains("danger = true"), "Leave reads as the error action (#891): {leave}");
}
/// A settings row's press ripple follows its rounded corners (2026-12-13: a toggle's flash had square corners): in a row's modifier
/// chain the shape (`.settingsRow()`, which clips to the row's corners) comes before the click (`toggleable`, `selectable`,
/// `clickable`, `combinedClickable`), or the ripple is drawn outside the clip.
#[test]
fn settings_rows_clip_before_their_click() {
    let mut found = Vec::new();
    for (file, source) in kotlin_files() {
        let code = code_only(&source);
        for at in find_all(code.as_bytes(), ".settingsRow()") {
            // The modifier chain this call sits in: back to the start of its statement (the `modifier =`/`Modifier` it grew from).
            let start = code[..at].rfind("modifier").or_else(|| code[..at].rfind("Modifier")).unwrap_or(0);
            let chain = &code[start..at];
            for click in [".toggleable(", ".selectable(", ".clickable(", "combinedClickable("] {
                if chain.contains(click) {
                    found.push(format!("{file}:{}: {click} before .settingsRow(): the ripple isn't clipped to the row's corners", line_of(code.as_bytes(), at)));
                }
            }
        }
    }
    assert!(found.is_empty(), "settings rows click before their shape:\n{}", found.join("\n"));
}
