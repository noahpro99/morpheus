//! A room's notifications stack (#594, as the phone's does): the next message of a room replaces its notification with the room's recent
//! messages, up to [`MAX`], and Mark as read (or reading the room) clears them. The stack keeps the lines; the notification's id is the room's.

use std::collections::HashMap;

/// How many messages a room's notification holds.
pub const MAX: usize = 8;

/// The action every message notification offers.
pub const MARK_READ: &str = "Mark as read";

#[derive(Debug, Default)]
pub struct Stacks {
    rooms: HashMap<String, Vec<String>>,
    ids: HashMap<String, u32>,
    next_id: u32,
}

impl Stacks {
    /// Add `line` ("Sender: text") to the room's stack: the notification's id (the room's, made on first use) and its body, the room's lines
    /// oldest first (a lone message is just itself).
    pub fn push(&mut self, room: &str, line: &str) -> (u32, String) {
        let id = *self.ids.entry(room.to_owned()).or_insert_with(|| {
            self.next_id += 1;
            self.next_id
        });
        let lines = self.rooms.entry(room.to_owned()).or_default();
        lines.push(line.to_owned());
        if lines.len() > MAX {
            lines.remove(0);
        }
        (id, lines.join("\n"))
    }

    /// The notification id of the room (made on first use), without adding a line.
    pub fn id_for(&mut self, room: &str) -> u32 {
        *self.ids.entry(room.to_owned()).or_insert_with(|| {
            self.next_id += 1;
            self.next_id
        })
    }

    /// The room was read: its stack starts again.
    pub fn clear(&mut self, room: &str) {
        self.rooms.remove(room);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rooms_messages_stack_under_one_id_and_start_again_when_read() {
        let mut stacks = Stacks::default();
        let (id, body) = stacks.push("!a", "bob: one");
        assert_eq!(body, "bob: one");
        let (again, body) = stacks.push("!a", "bob: two");
        assert_eq!(again, id);
        assert_eq!(body, "bob: one\nbob: two");
        let (other, _) = stacks.push("!b", "carol: x");
        assert_ne!(other, id, "another room has its own notification");
        stacks.clear("!a");
        let (same, body) = stacks.push("!a", "bob: three");
        assert_eq!(same, id, "the room keeps its id");
        assert_eq!(body, "bob: three");
    }

    #[test]
    fn only_the_last_few_stay() {
        let mut stacks = Stacks::default();
        let mut body = String::new();
        for n in 0..(MAX + 3) {
            body = stacks.push("!a", &format!("m{n}")).1;
        }
        assert_eq!(body.lines().count(), MAX);
        assert!(body.starts_with("m3") && body.ends_with(&format!("m{}", MAX + 2)));
    }
}
