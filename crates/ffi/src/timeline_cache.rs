//! The open room's last rows, kept in the app's folder so the next launch can draw them at once,
//! before the session is back (#313). One room is kept (the one that was open); pictures, files and
//! avatars are not (a file or picture shows as its name, the letter stands in for an avatar) and the
//! live rows replace all of it as soon as they arrive.

use serde::{Deserialize, Serialize};

use crate::timeline::{
    CallItem, MessageBody, MessageItem, ReactionItem, ReplyItem, StateLook, StateTone, TextSegment,
    ThreadChip, TimelineRow,
};

const FILE: &str = "timeline-cache.json";
/// How many of the newest rows are kept: a screenful and some.
const KEEP: usize = 40;

#[derive(Serialize, Deserialize)]
struct Segment {
    text: String,
    url: Option<String>,
    #[serde(default)]
    spoiler: bool,
}

#[derive(Serialize, Deserialize)]
struct Reply {
    event_id: String,
    sender_name: Option<String>,
    #[serde(default)]
    sender_id: Option<String>,
    #[serde(default)]
    sender_avatar_key: Option<String>,
    summary: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Reaction {
    key: String,
    count: u32,
    mine: bool,
}

#[derive(Serialize, Deserialize)]
struct Chip {
    count: String,
    latest: Option<String>,
}

#[derive(Serialize, Deserialize)]
enum Body {
    Text { text: String, segments: Vec<Segment> },
    Other { summary: String },
}

#[derive(Serialize, Deserialize)]
enum Tone {
    Good,
    Bad,
    Quiet,
}

impl From<StateTone> for Tone {
    fn from(tone: StateTone) -> Self {
        match tone {
            StateTone::Good => Tone::Good,
            StateTone::Bad => Tone::Bad,
            StateTone::Quiet => Tone::Quiet,
        }
    }
}

impl From<Tone> for StateTone {
    fn from(tone: Tone) -> Self {
        match tone {
            Tone::Good => StateTone::Good,
            Tone::Bad => StateTone::Bad,
            Tone::Quiet => StateTone::Quiet,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct State {
    glyph: String,
    tone: Tone,
    kind: String,
}

#[derive(Serialize, Deserialize)]
struct CallItemSaved {
    ended: bool,
    duration: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Message {
    key: String,
    event_id: Option<String>,
    sender_id: String,
    sender_name: String,
    #[serde(default)]
    sender_avatar_key: Option<String>,
    time: String,
    timestamp_ms: u64,
    show_header: bool,
    is_own: bool,
    edited: bool,
    can_edit: bool,
    can_delete: bool,
    body: Body,
    reply_to: Option<Reply>,
    reactions: Vec<Reaction>,
    thread: Option<Chip>,
    preview_url: Option<String>,
    read_by: Vec<String>,
    #[serde(default)]
    is_event: bool,
    #[serde(default)]
    state: Option<State>,
    #[serde(default)]
    call: Option<CallItemSaved>,
}

#[derive(Serialize, Deserialize)]
enum Row {
    Message(Message),
    Date { label: String, timestamp_ms: u64 },
    Start,
    New,
}

#[derive(Serialize, Deserialize)]
struct Saved {
    room_id: String,
    rows: Vec<Row>,
}

fn row_of(row: &TimelineRow) -> Row {
    match row {
        TimelineRow::Message { message: m } => Row::Message(Message {
            key: m.key.clone(),
            event_id: m.event_id.clone(),
            sender_id: m.sender_id.clone(),
            sender_name: m.sender_name.clone(),
            sender_avatar_key: m.sender_avatar_key.clone(),
            time: m.time.clone(),
            timestamp_ms: m.timestamp_ms,
            show_header: m.show_header,
            is_own: m.is_own,
            edited: m.edited,
            can_edit: m.can_edit,
            can_delete: m.can_delete,
            body: match &m.body {
                MessageBody::Text { text, segments } => Body::Text {
                    text: text.clone(),
                    segments: segments.iter().map(|s| Segment { text: s.text.clone(), url: s.url.clone(), spoiler: s.spoiler }).collect(),
                },
                MessageBody::Notice { text, segments } => Body::Text {
                    text: text.clone(),
                    segments: segments.iter().map(|s| Segment { text: s.text.clone(), url: s.url.clone(), spoiler: s.spoiler }).collect(),
                },
                MessageBody::Emote { text, segments } => Body::Text {
                    text: text.clone(),
                    segments: segments.iter().map(|s| Segment { text: s.text.clone(), url: s.url.clone(), spoiler: s.spoiler }).collect(),
                },
                MessageBody::Image { image } => Body::Other { summary: image.caption.clone() },
                MessageBody::Gallery { gallery } => Body::Other {
                    summary: if gallery.caption.is_empty() { format!("{} pictures", gallery.items.len()) } else { gallery.caption.clone() },
                },
                MessageBody::File { file } => Body::Other { summary: file.name.clone() },
                MessageBody::Other { summary } => Body::Other { summary: summary.clone() },
            },
            reply_to: m.reply_to.as_ref().map(|r| Reply { event_id: r.event_id.clone(), sender_name: r.sender_name.clone(), sender_id: r.sender_id.clone(), sender_avatar_key: r.sender_avatar_key.clone(), summary: r.summary.clone() }),
            reactions: m.reactions.iter().map(|r| Reaction { key: r.key.clone(), count: r.count, mine: r.mine }).collect(),
            thread: m.thread.as_ref().map(|t| Chip { count: t.count.clone(), latest: t.latest.clone() }),
            preview_url: m.preview_url.clone(),
            read_by: m.read_by.clone(),
            is_event: m.is_event,
            state: m.state.as_ref().map(|s| State {
                glyph: s.glyph.clone(),
                tone: s.tone.into(),
                kind: s.kind.clone(),
            }),
            call: m.call.as_ref().map(|c| CallItemSaved {
                ended: c.ended,
                duration: c.duration.clone(),
            }),
        }),
        TimelineRow::Date { label, timestamp_ms } => Row::Date { label: label.clone(), timestamp_ms: *timestamp_ms },
        TimelineRow::Start => Row::Start,
        TimelineRow::New => Row::New,
    }
}

fn back(row: Row) -> TimelineRow {
    match row {
        Row::Message(m) => TimelineRow::Message {
            message: MessageItem {
                key: m.key,
                event_id: m.event_id,
                sender_id: m.sender_id,
                sender_name: m.sender_name,
                sender_avatar: None,
                sender_avatar_key: m.sender_avatar_key,
                time: m.time,
                timestamp_ms: m.timestamp_ms,
                show_header: m.show_header,
                is_own: m.is_own,
                sending: false,
                send_state: String::new(),
                edited: m.edited,
                can_edit: m.can_edit,
                can_delete: m.can_delete,
                body: match m.body {
                    Body::Text { text, segments } => MessageBody::Text {
                        text,
                        segments: segments.into_iter().map(|s| TextSegment { text: s.text, url: s.url, spoiler: s.spoiler }).collect(),
                    },
                    Body::Other { summary } => MessageBody::Other { summary },
                },
                reply_to: m.reply_to.map(|r| ReplyItem { event_id: r.event_id, sender_name: r.sender_name, sender_id: r.sender_id, sender_avatar_key: r.sender_avatar_key, sender_avatar: None, summary: r.summary }),
                reactions: m.reactions.into_iter().map(|r| ReactionItem { key: r.key, count: r.count, mine: r.mine, senders: Vec::new(), emoji: None }).collect(),
                thread: m.thread.map(|t| ThreadChip { count: t.count, latest: t.latest }),
                preview_url: m.preview_url,
                read_by: m.read_by,
                mentions_me: false,
                collapsed_lines: None,
                is_event: m.is_event || m.state.is_some(),
                lines: Vec::new(),
                state: m.state.map(|s| StateLook {
                    glyph: s.glyph,
                    tone: s.tone.into(),
                    kind: s.kind,
                }),
                shield: None,
                call: m.call.map(|c| CallItem {
                    ended: c.ended,
                    duration: c.duration,
                }),
            },
        },
        Row::Date { label, timestamp_ms } => TimelineRow::Date { label, timestamp_ms },
        Row::Start => TimelineRow::Start,
        Row::New => TimelineRow::New,
    }
}

/// The newest rows of a room as JSON text. Messages still sending are left out, and the cache starts at a
/// message (a day heading at the cut would be a heading over nothing).
pub(crate) fn encode(room_id: &str, rows: &[TimelineRow]) -> String {
    let from = rows.len().saturating_sub(KEEP);
    let kept: Vec<Row> = rows[from..]
        .iter()
        .filter(|row| !matches!(row, TimelineRow::Message { message } if message.sending))
        .map(row_of)
        .collect();
    serde_json::to_string(&Saved { room_id: room_id.to_owned(), rows: kept }).unwrap_or_default()
}

pub(crate) fn decode(room_id: &str, text: &str) -> Option<Vec<TimelineRow>> {
    let saved: Saved = serde_json::from_str(text).ok()?;
    (saved.room_id == room_id).then(|| saved.rows.into_iter().map(back).collect())
}

/// Keep the rows of `room_id` (nothing is written for a list with no message: the first push of a room
/// still catching up must not replace a good cache).
pub(crate) fn save(dir: &std::path::Path, room_id: &str, rows: &[TimelineRow]) {
    if rows.iter().any(|row| matches!(row, TimelineRow::Message { .. })) {
        let _ = std::fs::write(dir.join(FILE), encode(room_id, rows));
    }
}

pub(crate) fn load(dir: &std::path::Path, room_id: &str) -> Option<Vec<TimelineRow>> {
    decode(room_id, &std::fs::read_to_string(dir.join(FILE)).ok()?)
}

pub(crate) fn forget(dir: &std::path::Path) {
    let _ = std::fs::remove_file(dir.join(FILE));
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn message(n: usize, body: MessageBody) -> TimelineRow {
        TimelineRow::Message {
            message: MessageItem {
                key: format!("k{n}"), event_id: Some(format!("$e{n}")), sender_id: "@a:s".into(), sender_name: "alice".into(), sender_avatar: None, sender_avatar_key: Some("mxc://s/b".into()),
                time: "12:00".into(), timestamp_ms: n as u64, show_header: n == 0, is_own: false, sending: false, send_state: String::new(), edited: true, can_edit: false,
                can_delete: false, body, reply_to: Some(ReplyItem { event_id: "$r".into(), sender_name: Some("bob".into()), sender_id: None, sender_avatar_key: None, sender_avatar: None, summary: Some("hi".into()) }),
                reactions: vec![ReactionItem { key: "+1".into(), count: 2, mine: true, senders: Vec::new(), emoji: None }], thread: None, preview_url: None, read_by: vec!["@b:s".into()], mentions_me: false, collapsed_lines: None, is_event: false, lines: Vec::new(), state: None, shield: None, call: None,
            },
        }
    }

    fn text(s: &str) -> MessageBody {
        MessageBody::Text { text: s.into(), segments: vec![TextSegment { text: s.into(), url: None, spoiler: false }] }
    }

    #[test]
    fn the_last_rows_come_back_for_their_room_only() {
        let rows = vec![TimelineRow::Date { label: "Today".into(), timestamp_ms: 1 }, message(0, text("hello")), TimelineRow::New, message(1, MessageBody::Other { summary: "gone".into() })];
        let back = decode("!a:s", &encode("!a:s", &rows)).expect("decodes");
        assert_eq!(back.len(), 4);
        let TimelineRow::Message { message } = &back[1] else { panic!("a message") };
        assert_eq!((message.sender_name.as_str(), message.edited, message.reactions[0].count), ("alice", true, 2));
        assert_eq!(message.sender_avatar_key.as_deref(), Some("mxc://s/b"), "the picture's key is kept with the rows");
        assert!(matches!(&message.body, MessageBody::Text { text, .. } if text == "hello"));
        assert!(decode("!other:s", &encode("!a:s", &rows)).is_none(), "another room's rows are not this room's");
        assert!(decode("!a:s", "not json").is_none());
    }

    #[test]
    fn state_events_keep_their_state_icon_and_tone_across_the_cache() {
        let state_event = TimelineRow::Message {
            message: MessageItem {
                key: "k_join".into(),
                event_id: Some("$e_join".into()),
                sender_id: "@alice:server".into(),
                sender_name: "alice".into(),
                sender_avatar: None,
                sender_avatar_key: Some("mxc://s/alice".into()),
                time: "12:00".into(),
                timestamp_ms: 42,
                show_header: true,
                is_own: false,
                sending: false,
                send_state: String::new(),
                edited: false,
                can_edit: false,
                can_delete: false,
                body: MessageBody::Other { summary: "alice joined the room".into() },
                reply_to: None,
                reactions: Vec::new(),
                thread: None,
                preview_url: None,
                read_by: Vec::new(),
                mentions_me: false,
                collapsed_lines: None,
                is_event: true,
                lines: Vec::new(),
                state: Some(StateLook {
                    glyph: "log-in".into(),
                    tone: StateTone::Good,
                    kind: "join".into(),
                }),
                shield: None,
                call: None,
            },
        };
        let encoded = encode("!room:server", &[state_event]);
        let decoded = decode("!room:server", &encoded).expect("decodes");
        assert_eq!(decoded.len(), 1);
        let TimelineRow::Message { message } = &decoded[0] else { panic!("expected message") };
        assert!(message.is_event, "state event is marked as an event");
        assert!(matches!(&message.body, MessageBody::Other { summary } if summary == "alice joined the room"));
        let state = message.state.as_ref().expect("state look is preserved across cache");
        assert_eq!(state.glyph, "log-in");
        assert_eq!(state.tone, StateTone::Good);
        assert_eq!(state.kind, "join");
    }

    #[test]
    fn only_the_newest_rows_are_kept_and_a_list_without_messages_writes_nothing() {
        let rows: Vec<TimelineRow> = (0..100).map(|n| message(n, text("m"))).collect();
        assert_eq!(decode("!a:s", &encode("!a:s", &rows)).expect("decodes").len(), KEEP);
        let dir = std::env::temp_dir().join(format!("morpheus-tl-cache-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        save(&dir, "!a:s", &rows[..3]);
        save(&dir, "!a:s", &[TimelineRow::Start]);
        assert_eq!(load(&dir, "!a:s").expect("kept").len(), 3, "an empty first push did not replace it");
        forget(&dir);
        assert!(load(&dir, "!a:s").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// The rows of the last few rooms, in memory, whole (pictures and all): swiping back onto a room just left draws
/// them on the first frame, the same ones the live timeline then pushes, so nothing loads or moves (#901). The
/// disk cache above still serves the one room of the last run.
pub(crate) struct Stash {
    rooms: morpheus_view_model::lru::Lru<String, Vec<TimelineRow>>,
}

/// Rooms kept, and the rows they may hold together (a room is a few hundred rows at most).
const STASH_ROOMS: usize = 5;
const STASH_ROWS: usize = 2_000;

impl Default for Stash {
    fn default() -> Self {
        Self { rooms: morpheus_view_model::lru::Lru::new(morpheus_view_model::lru::Budget { max_items: STASH_ROOMS, max_weight: STASH_ROWS }) }
    }
}

impl Stash {
    /// The room's rows as just pushed. Messages still sending are left out (they would show as sending until the live
    /// rows came), and a list with no message does not replace a good one.
    pub(crate) fn put(&mut self, room_id: &str, rows: &[TimelineRow]) {
        let kept: Vec<TimelineRow> = rows.iter().filter(|row| !matches!(row, TimelineRow::Message { message } if message.sending)).cloned().collect();
        if kept.iter().any(|row| matches!(row, TimelineRow::Message { .. })) {
            let weight = kept.len();
            self.rooms.insert(room_id.to_owned(), kept, weight);
        }
    }

    /// The rows kept for the room, if any (it stays as recent as it was).
    pub(crate) fn get(&self, room_id: &str) -> Option<Vec<TimelineRow>> {
        self.rooms.get(room_id).cloned()
    }

    /// Low memory: everything goes.
    pub(crate) fn clear(&mut self) {
        self.rooms = Self::default().rooms;
    }
}

#[cfg(test)]
mod stash_tests {
    use super::*;
    use crate::timeline::MessageBody;

    fn rows(n: usize, sending: bool) -> Vec<TimelineRow> {
        (0..n)
            .map(|i| match super::tests::message(i, MessageBody::Other { summary: "m".into() }) {
                TimelineRow::Message { mut message } => {
                    message.sending = sending;
                    TimelineRow::Message { message }
                }
                other => other,
            })
            .collect()
    }

    #[test]
    fn a_room_just_left_comes_back_whole_and_only_the_last_few_stay() {
        let mut stash = Stash::default();
        for room in 0..7 {
            stash.put(&format!("!r{room}:s"), &rows(60, false));
        }
        assert!(stash.get("!r0:s").is_none() && stash.get("!r1:s").is_none(), "beyond five rooms the oldest go");
        assert_eq!(stash.get("!r6:s").expect("kept").len(), 60, "whole, not the disk cache's newest 40");
        stash.clear();
        assert!(stash.get("!r6:s").is_none(), "low memory drops them");
    }

    #[test]
    fn sending_echoes_and_empty_lists_are_not_kept() {
        let mut stash = Stash::default();
        let mut mixed = rows(3, false);
        mixed.extend(rows(1, true));
        stash.put("!a:s", &mixed);
        assert_eq!(stash.get("!a:s").expect("kept").len(), 3);
        stash.put("!a:s", &[TimelineRow::Start]);
        assert_eq!(stash.get("!a:s").expect("the good rows stay").len(), 3);
    }
}
