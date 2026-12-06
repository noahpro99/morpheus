//! Mentions typed in a message box (`@name` words): where they are, and which
//! one a Backspace deletes whole. One rule for every front end.

use std::ops::Range;

/// Detect mention ranges in a text (e.g. `@DisplayName` or `@username` or `@...` words starting with `@`).
pub fn mention_ranges(text: &str) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut at = 0;

    while let Some(rel) = text[at..].find('@') {
        let start = at + rel;
        at = start + 1;

        // Must not be preceded by alphanumeric or underscore (e.g. not user@example.com)
        if start > 0 {
            let prev = text[..start].chars().next_back();
            if prev.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                continue;
            }
        }

        let after = &text[start + 1..];
        let word_len = after
            .find(|c: char| c.is_whitespace())
            .unwrap_or(after.len());

        if word_len == 0 {
            continue;
        }

        let candidate = &after[..word_len];
        // Strip trailing punctuation that is not part of the mention name:
        // e.g. '@bob,' or '@bob!' or '(@bob)' -> '@bob'
        let mut trim_len = 0;
        for c in candidate.chars().rev() {
            if matches!(
                c,
                '.' | ',' | '!' | '?' | ':' | ';' | ')' | ']' | '}' | '>' | '"' | '\'' | '`'
            ) {
                trim_len += c.len_utf8();
            } else {
                break;
            }
        }

        let name_len = candidate.len() - trim_len;
        if name_len == 0 {
            continue;
        }

        let end = start + 1 + name_len;
        ranges.push(start..end);
        at = end;
    }

    ranges
}

/// The mention a Backspace at `caret` deletes whole: the one the caret is
/// inside of or right after (`None` when the caret is outside any).
pub fn mention_before_caret(text: &str, caret: usize) -> Option<Range<usize>> {
    mention_ranges(text)
        .into_iter()
        .find(|range| caret > range.start && caret <= range.end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mention_ranges_detection() {
        assert_eq!(mention_ranges(""), Vec::<Range<usize>>::new());
        assert_eq!(mention_ranges("@"), Vec::<Range<usize>>::new());
        assert_eq!(mention_ranges("user@example.com"), Vec::<Range<usize>>::new());
        assert_eq!(mention_ranges("@alice"), vec![0..6]);
        assert_eq!(mention_ranges("hello @bob"), vec![6..10]);
        assert_eq!(mention_ranges("hello @bob!"), vec![6..10]);
        assert_eq!(mention_ranges("hello @bob, nice"), vec![6..10]);
        assert_eq!(
            mention_ranges("@DisplayName and @user:matrix.org"),
            vec![0..12, 17..33]
        );
    }

    #[test]
    fn backspace_takes_a_mention_whole_only_when_the_caret_is_in_or_after_it() {
        let text = "hi @bob, ok";
        assert_eq!(mention_before_caret(text, 3), None);
        assert_eq!(mention_before_caret(text, 4), Some(3..7));
        assert_eq!(mention_before_caret(text, 7), Some(3..7));
        assert_eq!(mention_before_caret(text, 8), None);
        assert_eq!(mention_before_caret("plain", 3), None);
    }
}
