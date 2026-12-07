//! Our own Apple HIG rules for the iOS app's Swift (#521), the counterpart of android_rules.rs: a test that reads
//! apps/ios/Morpheus and fails on drift from the spec. Run: `rustc --edition 2021 --test apps/ios/rules/ios_rules.rs -o ios_rules && ./ios_rules`.
//!
//! 1. Text uses the system text styles (Dynamic Type): no `.font(.system(size:` and no fixed `.font(.custom(`.
//! 2. Colours come from the shared theme (Theme.swift): no `Color(red:`, `Color(hex`, `Color.white/black`, `.white`/`.black` foregrounds
//!    (text on a fill uses the theme's on-colours, #266).
//! 3. No back button of our own: the navigation stack's edge swipe and bar button are the system's (no `chevron.left`,
//!    no `navigationBarBackButtonHidden`).
//! 4. No bottom tab bar: a `TabView` is only the paging of the lists (`.tabViewStyle(.page`).
//! 5. Icons are SF Symbols: no emoji or symbol characters in the source's strings.
//! 6. Every `Image(systemName:` is hidden from accessibility or labelled (decorative or named, never silent).
//! 7. No exported ffi function takes a parameter named like a C keyword (`auto`, `register`, ...): the generated C header
//!    would not compile for iOS (it broke the build twice, `open` and `auto`).
//!
//! Every rule has a planted-violation test below (`every_rule_catches_its_planted_violation`): a rule that cannot fail is no
//! rule. The allow list (a file the colour rule does not scan) is `colours_come_from_the_theme`: Theme.swift is the palette.

use std::path::{Path, PathBuf};

fn swift_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("read dir").flatten() {
        let path = entry.path();
        if path.is_dir() {
            swift_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "swift") {
            out.push(path);
        }
    }
}

fn sources() -> Vec<(String, String)> {
    let dir = Path::new("apps/ios/Morpheus");
    let mut files = Vec::new();
    swift_files(dir, &mut files);
    assert!(!files.is_empty(), "no Swift files under apps/ios/Morpheus: run from the repository root");
    files
        .into_iter()
        .map(|f| (f.file_name().unwrap().to_string_lossy().into_owned(), std::fs::read_to_string(&f).unwrap()))
        .collect()
}

/// One rule: the file name, a line, and the lines that follow it (a statement may continue over them). Why it breaks the
/// rule, or None when it is fine.
type Rule = fn(&str, &str, &str) -> Option<&'static str>;

fn violations_in(name: &str, text: &str, rule: Rule) -> Vec<String> {
    let mut found = Vec::new();
    let lines: Vec<&str> = text.lines().collect();
    for (i, line) in lines.iter().enumerate() {
        if line.trim_start().starts_with("//") {
            continue;
        }
        // A statement may continue on the next lines (modifiers): give the rule the next eight.
        let next = lines[i + 1..lines.len().min(i + 9)].join("\n");
        if let Some(why) = rule(name, line, &next) {
            found.push(format!("{name}:{}: {why}: {}", i + 1, line.trim()));
        }
    }
    found
}

fn violations(rule: Rule) -> Vec<String> {
    sources().into_iter().flat_map(|(name, text)| violations_in(&name, &text, rule)).collect()
}

fn check(rule: &str, found: Vec<String>) {
    assert!(found.is_empty(), "{rule}\n{}", found.join("\n"));
}

fn text_uses_dynamic_type_styles(_: &str, line: &str, _: &str) -> Option<&'static str> {
    (line.contains(".font(.system(size") || line.contains(".font(.custom(")).then_some("fixed font size")
}

fn colours_come_from_the_theme(name: &str, line: &str, _: &str) -> Option<&'static str> {
    // The palette itself is the one file that may name colours.
    if name == "Theme.swift" {
        return None;
    }
    let bad = ["Color(red", "Color(hex", "Color.white", "Color.black", "Color.red", ".foregroundStyle(.white", ".foregroundStyle(.black", ".foregroundColor("];
    bad.iter().any(|b| line.contains(b)).then_some("hardcoded colour")
}

fn no_back_button_of_our_own(_: &str, line: &str, _: &str) -> Option<&'static str> {
    (line.contains("chevron.left") || line.contains("navigationBarBackButtonHidden") || line.contains("arrow.left")).then_some("own back button")
}

fn no_bottom_tab_bar(_: &str, line: &str, next: &str) -> Option<&'static str> {
    (line.contains("TabView(") && !next.contains(".tabViewStyle(.page")).then_some("TabView without page style")
}

fn icons_are_sf_symbols(_: &str, line: &str, _: &str) -> Option<&'static str> {
    line.chars().any(|c| ('\u{1F300}'..='\u{1FAFF}').contains(&c) || ('\u{2600}'..='\u{27BF}').contains(&c)).then_some("emoji")
}

fn symbols_are_hidden_or_labelled(_: &str, line: &str, next: &str) -> Option<&'static str> {
    (line.contains("Image(systemName:") && !(line.contains("accessibility") || next.contains("accessibilityHidden") || next.contains("accessibilityLabel")))
        .then_some("symbol without accessibility")
}

#[test]
fn text_uses_dynamic_type_styles_rule() {
    check("use a text style (.body, .headline, ...), never a fixed size", violations(text_uses_dynamic_type_styles));
}

#[test]
fn colours_come_from_the_theme_rule() {
    check("colours come from Theme.swift (the shared palette)", violations(colours_come_from_the_theme));
}

#[test]
fn no_back_button_of_our_own_rule() {
    check("the system's back (edge swipe, bar button) is the only back", violations(no_back_button_of_our_own));
}

#[test]
fn no_bottom_tab_bar_rule() {
    check("a TabView only pages the lists", violations(no_bottom_tab_bar));
}

#[test]
fn icons_are_sf_symbols_rule() {
    check("no emoji as icons", violations(icons_are_sf_symbols));
}

#[test]
fn symbols_are_hidden_or_labelled_rule() {
    check("an SF Symbol is accessibilityHidden or labelled", violations(symbols_are_hidden_or_labelled));
}

/// 7. No exported ffi function takes a parameter named like a C keyword.
const KEYWORDS: [&str; 12] = ["auto", "register", "static", "extern", "typedef", "volatile", "signed", "unsigned", "union", "inline", "restrict", "default"];

fn c_keyword_parameter(line: &str) -> bool {
    let t = line.trim_start();
    if !(t.starts_with("pub fn ") || t.starts_with("pub async fn ") || t.starts_with("fn ") || t.starts_with("async fn ")) {
        return false;
    }
    let Some(open) = t.find('(') else { return false };
    KEYWORDS.iter().any(|word| t[open..].contains(&format!("({word}: ")) || t[open..].contains(&format!(", {word}: ")))
}

#[test]
fn ffi_parameters_are_not_c_keywords() {
    let mut found = Vec::new();
    let mut files = Vec::new();
    swift_files_ext(Path::new("crates/ffi/src"), "rs", &mut files);
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        for (i, line) in text.lines().enumerate() {
            if c_keyword_parameter(line) {
                found.push(format!("{}:{}: {}", file.display(), i + 1, line.trim()));
            }
        }
    }
    assert!(found.is_empty(), "C keywords as ffi parameter names\n{}", found.join("\n"));
}

fn swift_files_ext(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("read dir").flatten() {
        let path = entry.path();
        if path.is_dir() {
            swift_files_ext(&path, ext, out);
        } else if path.extension().is_some_and(|e| e == ext) {
            out.push(path);
        }
    }
}

/// A rule that flags nothing on a line it exists to forbid is broken: each of our rules is shown catching a planted violation.
/// (The line is written in a string, so the rules scanning the app's own sources never see it.)
#[test]
fn every_rule_catches_its_planted_violation() {
    fn planted(rule: Rule, bad: &str) {
        assert!(!violations_in("Planted.swift", bad, rule).is_empty(), "the rule did not catch: {bad}");
    }
    fn allowed(rule: Rule, good: &str) {
        assert!(violations_in("Planted.swift", good, rule).is_empty(), "the rule rejected: {good}");
    }
    planted(text_uses_dynamic_type_styles, "Text(\"x\").font(.system(size: 12))");
    planted(text_uses_dynamic_type_styles, "Text(\"x\").font(.custom(\"Morpheus\", size: 12))");
    allowed(text_uses_dynamic_type_styles, "Text(\"x\").font(.body)");
    planted(colours_come_from_the_theme, "Text(\"x\").foregroundStyle(.white)");
    planted(colours_come_from_the_theme, "let accent = Color(red: 1, green: 0, blue: 0)");
    allowed(colours_come_from_the_theme, "Text(\"x\").foregroundStyle(model.theme.text)");
    planted(no_back_button_of_our_own, "Image(systemName: \"chevron.left\")");
    allowed(no_back_button_of_our_own, "NavigationStack(path: $path)");
    planted(no_bottom_tab_bar, "TabView(selection: $page) {");
    allowed(no_bottom_tab_bar, "TabView(selection: $page) {\n}\n.tabViewStyle(.page)");
    planted(icons_are_sf_symbols, "Text(\"\u{1F600}\")");
    planted(icons_are_sf_symbols, "Text(\"\u{2605}\")");
    allowed(icons_are_sf_symbols, "Image(systemName: \"star.fill\")");
    planted(symbols_are_hidden_or_labelled, "Image(systemName: \"trash\")");
    allowed(symbols_are_hidden_or_labelled, "Image(systemName: \"trash\").accessibilityHidden(true)");
    allowed(symbols_are_hidden_or_labelled, "Image(systemName: \"trash\")\n    .accessibilityLabel(\"Delete\")");
}

#[test]
fn the_ffi_keyword_rule_catches_a_planted_parameter() {
    assert!(c_keyword_parameter("pub fn set_input_sensitivity(mode: String, auto: String) -> Result<(), FfiError> {"));
    assert!(c_keyword_parameter("async fn open(register: u32) -> Result<(), FfiError> {"));
    assert!(!c_keyword_parameter("pub fn set_input_sensitivity(mode: String) -> Result<(), FfiError> {"));
    assert!(!c_keyword_parameter("let auto = 1;"));
}
