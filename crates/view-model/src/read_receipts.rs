//! Who has read up to a message (#609): the first few readers show as faces,
//! the rest as a "+N" count, and the line names all of them ("Seen by ...").
//! One rule for every front end.

/// Faces shown before the rest fold into a "+N" count.
pub const MAX_VISIBLE_READERS: usize = 5;

/// The readers of one message as the line under it shows them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReaderGroup<'a, T> {
    /// The readers drawn as faces, in order.
    pub visible: &'a [T],
    /// How many more there are ("+N"); 0 when all are visible.
    pub overflow: usize,
}

/// Splits `readers` into the faces and the overflow count.
pub fn group<T>(readers: &[T]) -> ReaderGroup<'_, T> {
    let shown = readers.len().min(MAX_VISIBLE_READERS);
    ReaderGroup {
        visible: &readers[..shown],
        overflow: readers.len() - shown,
    }
}

/// The "+N" label of the overflow, if there is one.
pub fn overflow_label(overflow: usize) -> Option<String> {
    (overflow > 0).then(|| format!("+{overflow}"))
}

/// The line that names every reader (all of them, not only the visible).
pub fn seen_by_line(names: &[String]) -> String {
    crate::i18n::tf("Seen by %{names}", &[("names", &names.join(", "))])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn up_to_five_readers_show_and_the_rest_are_counted() {
        let none: [u8; 0] = [];
        assert_eq!(group(&none), ReaderGroup { visible: &[], overflow: 0 });
        let five = [1, 2, 3, 4, 5];
        assert_eq!(group(&five).visible, &five);
        assert_eq!(group(&five).overflow, 0);
        let seven = [1, 2, 3, 4, 5, 6, 7];
        assert_eq!(group(&seven).visible, &[1, 2, 3, 4, 5]);
        assert_eq!(group(&seven).overflow, 2);
    }

    #[test]
    fn the_overflow_reads_as_a_plus_count() {
        assert_eq!(overflow_label(0), None);
        assert_eq!(overflow_label(2).as_deref(), Some("+2"));
    }

    #[test]
    fn the_seen_line_names_every_reader() {
        let names: Vec<String> = (1..=7).map(|n| format!("r{n}")).collect();
        let line = seen_by_line(&names);
        for name in &names {
            assert!(line.contains(name.as_str()), "{line}");
        }
    }
}
