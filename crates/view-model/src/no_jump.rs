//! Nothing on screen ever jumps (AGENTS.md section 4, issue #904): the decisions both platforms share.
//!
//! A row that is drawn never changes height or place under the reader's eyes. What would change one
//! (a link preview, a read receipt on its own line, a reaction, an edit) is held back while the row
//! is on screen and let in once it is off screen, or when it comes in at the newest end, where the
//! timeline is following and may be pushed up. The pictures and files take their size from their
//! event, so their placeholder is the size the picture will be.

use std::collections::HashMap;

use crate::rows::MessageRow;

/// What can arrive after a row was first drawn and make it taller.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Late {
    /// The card under a message with a link.
    Preview,
    /// The "seen by" faces on a line of their own under the text.
    ReceiptsBelow,
}

/// Which late content each row was drawn with, by the row's key.
#[derive(Debug, Default)]
pub struct Reserve {
    /// `true`: drawn with it (or let in); `false`: drawn without, and held back.
    shown: HashMap<(String, Late), bool>,
    /// Held back while it was wanted: ready to be let in once the row is off screen.
    wanted_held: std::collections::HashSet<(String, Late)>,
}

impl Reserve {
    /// Whether `late` is drawn in row `key` now, `wanted` being whether it is ready to be. The first
    /// call for a row decides what it is drawn with: only what is ready then. A row drawn without it
    /// stays without while `newest_end` is false (it is not the newest row of a view that follows).
    /// Drawn with it, it goes away only when no longer wanted (the reader dismissed it).
    pub fn show(&mut self, key: &str, late: Late, wanted: bool, newest_end: bool) -> bool {
        let slot = self.shown.entry((key.to_owned(), late)).or_insert(wanted);
        if !*slot && wanted && newest_end {
            *slot = true;
        }
        if !*slot && wanted {
            self.wanted_held.insert((key.to_owned(), late));
        }
        *slot && wanted
    }

    /// Whether row `key` was drawn without `late` and it is still held back.
    pub fn held(&self, key: &str, late: Late) -> bool {
        self.shown.get(&(key.to_owned(), late)) == Some(&false)
    }

    /// Lets in what was held back and is now ready, in rows that are off screen: returns their keys,
    /// to be laid out again (nothing the reader sees moves, as they are not in view).
    pub fn release(
        &mut self,
        ready: impl Fn(&str, Late) -> bool,
        on_screen: impl Fn(&str) -> bool,
    ) -> Vec<String> {
        let mut out = Vec::new();
        for ((key, late), slot) in &mut self.shown {
            if !*slot
                && (ready(key, *late) || self.wanted_held.contains(&(key.clone(), *late)))
                && !on_screen(key)
            {
                *slot = true;
                out.push(key.clone());
            }
        }
        out.sort();
        out.dedup();
        out
    }
}

/// Whether swapping row `old` for `new` could change the row's height (an edit, a first reaction,
/// another line of reactions, a thread chip): such an update is held back while the row is on screen.
pub fn height_may_change(old: &MessageRow, new: &MessageRow) -> bool {
    old.blocks != new.blocks
        || old.message.kind != new.message.kind
        || old.message.is_edited != new.message.is_edited
        || old.message.reactions.len() != new.message.reactions.len()
        || old.message.thread.is_some() != new.message.thread.is_some()
}

/// The size an image of `width` x `height` is drawn at: its own, fitted into 420 x 360, else a
/// default box. The placeholder before it loads is exactly this, so the picture arriving moves nothing.
pub fn image_size(width: Option<u32>, height: Option<u32>) -> (f32, f32) {
    match (width, height) {
        (Some(w), Some(h)) if w > 0 && h > 0 => {
            let (w, h) = (w as f32, h as f32);
            let scale = (420.0 / w).min(360.0 / h).min(1.0);
            ((w * scale).round(), (h * scale).round())
        }
        _ => (320.0, 240.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_drawn_without_a_preview_stays_without_while_scrolled_up() {
        let mut r = Reserve::default();
        assert!(!r.show("a", Late::Preview, false, false));
        assert!(!r.show("a", Late::Preview, true, false), "the card arriving must not show");
        assert!(r.held("a", Late::Preview));
    }

    #[test]
    fn a_row_drawn_with_it_keeps_it_and_loses_it_only_when_dismissed() {
        let mut r = Reserve::default();
        assert!(r.show("a", Late::Preview, true, false));
        assert!(r.show("a", Late::Preview, true, false));
        assert!(!r.show("a", Late::Preview, false, false));
    }

    #[test]
    fn the_newest_row_of_a_following_view_may_grow() {
        let mut r = Reserve::default();
        assert!(!r.show("a", Late::Preview, false, true));
        assert!(r.show("a", Late::Preview, true, true));
    }

    #[test]
    fn held_content_is_let_in_only_off_screen_and_ready() {
        let mut r = Reserve::default();
        r.show("a", Late::Preview, false, false);
        r.show("b", Late::Preview, false, false);
        let ready = |_: &str, _| true;
        assert!(r.release(ready, |_| true).is_empty(), "on screen: nothing moves");
        assert_eq!(r.release(ready, |k| k == "b"), vec!["a".to_owned()]);
        assert!(r.show("a", Late::Preview, true, false));
        assert!(!r.show("b", Late::Preview, true, false));
        let mut fresh = Reserve::default();
        fresh.show("c", Late::Preview, false, false);
        assert!(fresh.release(|_, _| false, |_| false).is_empty(), "not ready yet");
    }

    #[test]
    fn image_sizes_come_from_the_event() {
        assert_eq!(image_size(Some(1600), Some(800)), (420.0, 210.0));
        assert_eq!(image_size(Some(100), Some(50)), (100.0, 50.0));
        assert_eq!(image_size(None, None), (320.0, 240.0));
        assert_eq!(image_size(Some(0), Some(10)), (320.0, 240.0));
    }
}
