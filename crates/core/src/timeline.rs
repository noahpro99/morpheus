use std::{path::PathBuf, sync::Arc, time::Duration};

use futures_util::{StreamExt, pin_mut};
use matrix_sdk::ruma::{
    OwnedEventId, OwnedTransactionId,
    api::client::receipt::create_receipt::v3::ReceiptType,
    events::{
        StateEventType,
        room::message::{
            FormattedBody, GalleryItemType, GalleryMessageEventContent, MessageFormat, MessageType,
            RoomMessageEventContent,
        },
    },
};
use matrix_sdk_ui::timeline::{
    AttachmentConfig, AttachmentSource, EventTimelineItem, MembershipChange, MsgLikeKind, RoomExt,
    Timeline, TimelineDetails, TimelineEventItemId, TimelineFocus, TimelineItem,
    TimelineItemContent, TimelineItemKind, VirtualTimelineItem,
};
use std::collections::{HashMap, HashSet};

use crate::rt::JoinHandle;
use matrix_sdk::{
    room::edit::EditedContent,
};
use tokio::sync::mpsc;
use tracing::{debug, warn};

use crate::{
    Core, CoreFuture, Error, MediaRef, OwnedRoomId, OwnedUserId, Session, VectorDiff,
    typing::TypingNotice,
};

/// Calls' event types (Element Call's): device memberships and media keys.
const CALL_MEMBER_EVENT: &str = "org.matrix.msc3401.call.member";
const CALL_KEYS_EVENT: &str = "io.element.call.encryption_keys";
/// Message-like events calls send that get no row: media keys, declined rings.
const CALL_PLUMBING_EVENTS: [&str; 3] = [
    CALL_KEYS_EVENT,
    "m.rtc.decline",
    "org.matrix.msc4310.rtc.decline",
];

/// Messages fetched when a room is opened for the first time.
const INITIAL_BACKFILL: u16 = 40;
/// How long a room's first fill of history is waited for before it is shown.
const FIRST_FILL_WAIT: Duration = Duration::from_millis(250);
/// How long the timeline must say nothing for the first fill to be over.
const FIRST_FILL_QUIET: Duration = Duration::from_millis(8);

/// How many times older history was asked for (a page back, or a room's
/// first fill), since the app started: tests read it to see that returning to
/// a room asks for nothing.
static HISTORY_REQUESTS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// See [`HISTORY_REQUESTS`].
pub fn history_requests() -> usize {
    HISTORY_REQUESTS.load(std::sync::atomic::Ordering::Relaxed)
}

/// One row of a room timeline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimelineEntry {
    /// Boxed: messages are large and the timeline is a persistent vector of entries.
    Message(Box<Message>),
    DateDivider {
        timestamp_ms: u64,
    },
    ReadMarker,
    TimelineStart,
}

/// Addressable identity of a message: remote events by event id, unsent
/// local echoes by transaction id.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum MessageId {
    Event(OwnedEventId),
    Transaction(OwnedTransactionId),
}

impl From<&MessageId> for TimelineEventItemId {
    fn from(id: &MessageId) -> Self {
        match id {
            MessageId::Event(event_id) => Self::EventId(event_id.clone()),
            MessageId::Transaction(txn_id) => Self::TransactionId(txn_id.clone()),
        }
    }
}

/// What kind of state line a [`MessageKind::State`] is, so a client can
/// draw an icon by it (Discord's green arrow in for a join, red out for a
/// leave, a phone for a call).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateKind {
    /// A call was started (rung) in the room.
    CallStarted,
    /// A call ended: the last device left it, or a hangup (see [`CallEnds`]).
    CallEnded,
    /// Someone joined (or accepted an invite).
    Joined,
    /// Someone left (or declined an invite).
    Left,
    /// Someone was kicked or banned.
    Removed,
    /// Any other state change (a name, topic, permissions, an invite…).
    Other,
}

/// A render-ready event. Owned and cheap to compare so UIs can diff it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    /// Stable render key across local echo → remote echo transitions.
    pub unique_id: String,
    pub id: MessageId,
    pub sender: OwnedUserId,
    pub sender_name: String,
    pub sender_avatar: Option<MediaRef>,
    pub timestamp_ms: u64,
    pub is_own: bool,
    pub is_local_echo: bool,
    pub is_edited: bool,
    /// It mentions you (your ID in `m.mentions` or a pill, or @room), from
    /// someone else: the row is lit.
    pub mentions_me: bool,
    /// Own, already-sent text messages can be edited.
    pub can_edit: bool,
    pub reactions: Vec<Reaction>,
    pub in_reply_to: Option<ReplyPreview>,
    /// Set when this message is a reply within a thread (not the root).
    pub thread_root: Option<OwnedEventId>,
    /// Set on a thread's root message, summarising its replies.
    pub thread: Option<ThreadSummary>,
    pub kind: MessageKind,
    /// For a [`MessageKind::State`]: which kind of line it is.
    pub state_kind: Option<StateKind>,
    /// For a [`MessageKind::State`]: the name its text starts with (the
    /// sender, or whoever a membership change is about), so a screen that
    /// hides names can swap it.
    pub state_who: Option<String>,
    /// A warning about who really sent this (encrypted rooms only).
    pub shield: Option<Shield>,
    /// Others whose read receipt is on this event (the newest they have read; possibly their own
    /// event, see `view_model::rows::read_receipts`), not you.
    pub read_by: Vec<OwnedUserId>,
    /// Call details if this message represents a call start or standalone ended call (#665).
    pub call: Option<CallSummary>,
}

/// Summary of a thread, attached to its root message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreadSummary {
    pub root_event_id: OwnedEventId,
    pub reply_count: u32,
    /// `None` until the latest reply's sender has been resolved locally.
    pub latest_sender_name: Option<String>,
    /// `None` until the latest reply's content has been resolved locally.
    pub latest_summary: Option<String>,
}

/// The message this one replies to, as far as the SDK has loaded it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplyPreview {
    pub event_id: OwnedEventId,
    /// `None` until the replied-to event has been fetched.
    pub sender_name: Option<String>,
    /// Who wrote it (known with the name).
    pub sender: Option<OwnedUserId>,
    /// Their picture, once their profile has loaded.
    pub sender_avatar: Option<MediaRef>,
    pub summary: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reaction {
    pub key: String,
    pub count: usize,
    /// Whether the current user reacted with this key.
    pub mine: bool,
    /// Who reacted, for the "view reactions" dialog.
    pub senders: Vec<OwnedUserId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessageKind {
    /// `html` is sanitised and safe to inject; `body` is the plain fallback.
    Text {
        body: String,
        html: Option<String>,
    },
    Notice {
        body: String,
        html: Option<String>,
    },
    Emote {
        body: String,
        html: Option<String>,
    },
    Image {
        body: String,
        media: MediaRef,
        width: Option<u32>,
        height: Option<u32>,
        /// Its BlurHash, for a blurred placeholder while it loads.
        blurhash: Option<String>,
    },
    File {
        body: String,
        media: MediaRef,
        size: Option<u64>,
        mime: Option<String>,
    },
    Video {
        body: String,
        media: MediaRef,
        thumbnail: Option<MediaRef>,
        width: Option<u32>,
        height: Option<u32>,
        duration: Option<Duration>,
    },
    Audio {
        body: String,
        media: MediaRef,
        size: Option<u64>,
        mime: Option<String>,
        duration: Option<Duration>,
    },
    /// MSC4274: one message of many images/videos/files, with an optional caption (#905).
    Gallery {
        caption: String,
        /// The caption with its formatting, when it has any.
        html: Option<String>,
        items: Vec<GalleryItem>,
    },
    Redacted,
    UnableToDecrypt,
    /// A membership or state change, already phrased as a sentence.
    State(String),
    /// A member changed their display name or avatar. Clients hide these by
    /// default (Discord never shows them, Element hides them).
    ProfileChange,
    /// Calls' plumbing: a device joining or leaving a call (membership
    /// state), sharing its media key, declining a ring. No row of its own (the sidebar shows
    /// who is in a call), but kept so read markers can still land on it.
    CallPlumbing,
    Unsupported(String),
}

/// One media item of an MSC4274 gallery (#905): an image, video, audio clip
/// or file, with the size its tile reserves from its event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GalleryItem {
    pub body: String,
    pub kind: GalleryItemKind,
    pub media: MediaRef,
    pub thumbnail: Option<MediaRef>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub blurhash: Option<String>,
    pub duration: Option<Duration>,
    pub size: Option<u64>,
    pub mime: Option<String>,
}

/// What a gallery item is, for the tile it is drawn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GalleryItemKind {
    Image,
    Video,
    Audio,
    File,
}

/// Summary of a call event in the timeline (#665).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CallSummary {
    /// Whether the call has ended (true) or is active/started (false).
    pub ended: bool,
    /// Duration of the call in milliseconds, if ended and timestamps were known.
    pub duration_ms: Option<u64>,
    /// Formatted duration (e.g. "42s", "4m 12s", "1h 5m").
    pub duration: Option<String>,
}

impl CallSummary {
    pub fn active() -> Self {
        Self {
            ended: false,
            duration_ms: None,
            duration: None,
        }
    }

    pub fn ended(duration_ms: Option<u64>) -> Self {
        Self {
            ended: true,
            duration_ms,
            duration: duration_ms.map(|ms| format_call_duration(Duration::from_millis(ms))),
        }
    }
}

/// Formats a call duration for display (#665):
/// - Under a minute: seconds, e.g. "45s"
/// - Under an hour: minutes and seconds, e.g. "4m 12s" or "1m 0s"
/// - An hour or more: hours, minutes and seconds, e.g. "1h 23m 45s"
pub fn format_call_duration(duration: Duration) -> String {
    let total_secs = duration.as_secs();
    let hours = total_secs / 3600;
    let minutes = (total_secs % 3600) / 60;
    let seconds = total_secs % 60;
    if hours > 0 {
        format!("{hours}h {minutes}m {seconds}s")
    } else if minutes > 0 {
        format!("{minutes}m {seconds}s")
    } else {
        format!("{seconds}s")
    }
}

/// Raw representation of a call start event for pairing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawCallStart {
    pub unique_id: String,
    pub timestamp_ms: u64,
    pub call_id: Option<String>,
}

/// Raw representation of a call end event for pairing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawCallEnd {
    pub unique_id: String,
    pub timestamp_ms: u64,
    pub call_id: Option<String>,
}

/// Paired and collapsed call events across a timeline.
#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct CallPairing {
    /// Active calls or collapsed/standalone ended calls: unique_id -> CallSummary
    pub calls: HashMap<String, CallSummary>,
    /// Paired end events that are suppressed/hidden: set of unique_ids
    pub suppressed: HashSet<String>,
}

/// Pair call-start events with their corresponding call-end events (#665).
///
/// Matching pairs by call_id if available, or chronological start->end pairing when
/// no call_id is present. Handles edge cases:
/// - Unmatched start: active/started call.
/// - Unmatched end: standalone ended call.
/// - Multiple sequential calls: pairs each start with its respective end.
/// - Paired end events are suppressed; paired starts show duration.
pub fn pair_call_events(
    starts: Vec<RawCallStart>,
    ends: Vec<RawCallEnd>,
) -> CallPairing {
    let mut matched_starts: HashSet<usize> = HashSet::new();
    let mut matched_ends: HashSet<usize> = HashSet::new();
    let mut calls: HashMap<String, CallSummary> = HashMap::new();
    let mut suppressed: HashSet<String> = HashSet::new();

    // Pass 1: match by call_id where both start and end have a call_id
    for (e_idx, end) in ends.iter().enumerate() {
        if let Some(call_id) = &end.call_id {
            if let Some((s_idx, start)) = starts.iter().enumerate().find(|(s_idx, s)| {
                !matched_starts.contains(s_idx) && s.call_id.as_deref() == Some(call_id)
            }) {
                matched_starts.insert(s_idx);
                matched_ends.insert(e_idx);
                let duration_ms = end.timestamp_ms.saturating_sub(start.timestamp_ms);
                calls.insert(start.unique_id.clone(), CallSummary::ended(Some(duration_ms)));
                suppressed.insert(end.unique_id.clone());
            }
        }
    }

    // Pass 2: chronological matching for remaining unmatched ends
    for (e_idx, end) in ends.iter().enumerate() {
        if matched_ends.contains(&e_idx) {
            continue;
        }
        // Find closest preceding unmatched start
        if let Some((s_idx, start)) = starts.iter().enumerate().rfind(|(s_idx, s)| {
            !matched_starts.contains(s_idx) && s.timestamp_ms <= end.timestamp_ms
        }) {
            matched_starts.insert(s_idx);
            matched_ends.insert(e_idx);
            let duration_ms = end.timestamp_ms.saturating_sub(start.timestamp_ms);
            calls.insert(start.unique_id.clone(), CallSummary::ended(Some(duration_ms)));
            suppressed.insert(end.unique_id.clone());
        } else {
            // Unmatched end: standalone ended call
            calls.insert(end.unique_id.clone(), CallSummary::ended(None));
        }
    }

    // Remaining unmatched starts: active/ongoing calls
    for (s_idx, start) in starts.iter().enumerate() {
        if !matched_starts.contains(&s_idx) {
            calls.insert(start.unique_id.clone(), CallSummary::active());
        }
    }

    CallPairing { calls, suppressed }
}

impl TimelineEntry {
    fn from_item(
        item: &TimelineItem,
        own_user: Option<&OwnedUserId>,
        pairing: &CallPairing,
    ) -> Self {
        match item.kind() {
            TimelineItemKind::Virtual(VirtualTimelineItem::DateDivider(ts)) => Self::DateDivider {
                timestamp_ms: ts.0.into(),
            },
            TimelineItemKind::Virtual(VirtualTimelineItem::ReadMarker) => Self::ReadMarker,
            TimelineItemKind::Virtual(VirtualTimelineItem::TimelineStart) => Self::TimelineStart,
            TimelineItemKind::Event(event) => {
                let uid = &item.unique_id().0;
                let suppressed = pairing.suppressed.contains(uid);
                let call = pairing.calls.get(uid).cloned();
                Self::Message(Box::new(Message::from_event(
                    uid.clone(),
                    event,
                    own_user,
                    call,
                    suppressed,
                )))
            }
        }
    }
}

/// Whether an event is a call start (ring notification or VoIP call invite).
fn is_call_start(event: &EventTimelineItem) -> bool {
    matches!(
        event.content(),
        TimelineItemContent::CallInvite | TimelineItemContent::RtcNotification { .. }
    )
}

/// Call id of a start event, if present in its content.
fn call_start_id(event: &EventTimelineItem) -> Option<String> {
    let json: serde_json::Value = serde_json::from_str(event.latest_json()?.json().get()).ok()?;
    json["content"]["call_id"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// Call id of a call membership event, if present.
fn call_membership_call_id(event: &EventTimelineItem) -> Option<String> {
    let json: serde_json::Value = serde_json::from_str(event.latest_json()?.json().get()).ok()?;
    let content = &json["content"];
    if let Some(cid) = content["call_id"].as_str().filter(|s| !s.is_empty()) {
        return Some(cid.to_owned());
    }
    if let Some(calls) = content["m.calls"].as_array() {
        for c in calls {
            if let Some(cid) = c["call_id"].as_str().filter(|s| !s.is_empty()) {
                return Some(cid.to_owned());
            }
        }
    }
    None
}

/// Whether a call membership event (one device's `call.member` state) says
/// the device is in the call, with the state key it is for. A device that
/// leaves sends empty content; one in the call has an `application` (the
/// MatrixRTC form) or a non-empty `m.calls` (the older form).
fn call_membership(event: &EventTimelineItem) -> Option<(String, bool)> {
    let TimelineItemContent::OtherState(state) = event.content() else {
        return None;
    };
    if state.content().event_type().to_string() != CALL_MEMBER_EVENT {
        return None;
    }
    let json: serde_json::Value = serde_json::from_str(event.latest_json()?.json().get()).ok()?;
    let content = &json["content"];
    let active = content["application"].is_string()
        || content["m.calls"].as_array().is_some_and(|calls| !calls.is_empty());
    Some((state.state_key().to_owned(), active))
}

/// The call a legacy hangup (`m.call.hangup`) ends, when this is one.
fn hangup_call_id(event: &EventTimelineItem) -> Option<String> {
    let TimelineItemContent::MsgLike(msg) = event.content() else {
        return None;
    };
    let MsgLikeKind::Other(other) = &msg.kind else {
        return None;
    };
    if other.event_type().to_string() != "m.call.hangup" {
        return None;
    }
    let json: serde_json::Value = serde_json::from_str(event.latest_json()?.json().get()).ok()?;
    Some(json["content"]["call_id"].as_str().unwrap_or_default().to_owned())
}

/// Which events of a timeline start and end a call, pairing them and collapsing
/// them into a single call card at the start event's position (#665).
#[derive(Default)]
pub struct CallEnds {
    items: imbl::Vector<Arc<TimelineItem>>,
    pairing: CallPairing,
}

impl CallEnds {
    fn pairing_of(items: &imbl::Vector<Arc<TimelineItem>>) -> CallPairing {
        let mut in_call: HashSet<String> = HashSet::new();
        let mut hung_up: HashSet<String> = HashSet::new();
        let mut starts = Vec::new();
        let mut ends = Vec::new();
        for item in items {
            let Some(event) = item.as_event() else {
                continue;
            };
            let uid = item.unique_id().0.clone();
            let ts: u64 = event.timestamp().0.into();
            if is_call_start(event) {
                let call_id = call_start_id(event);
                starts.push(RawCallStart {
                    unique_id: uid,
                    timestamp_ms: ts,
                    call_id,
                });
            } else if let Some((device, active)) = call_membership(event) {
                let was = !in_call.is_empty();
                if active {
                    in_call.insert(device);
                } else {
                    in_call.remove(&device);
                }
                if was && in_call.is_empty() {
                    let call_id = call_membership_call_id(event);
                    ends.push(RawCallEnd {
                        unique_id: uid,
                        timestamp_ms: ts,
                        call_id,
                    });
                }
            } else if let Some(call_id) = hangup_call_id(event)
                && hung_up.insert(call_id.clone())
            {
                ends.push(RawCallEnd {
                    unique_id: uid,
                    timestamp_ms: ts,
                    call_id: Some(call_id),
                });
            }
        }
        pair_call_events(starts, ends)
    }

    /// Starts from `items`; the entries of them.
    pub fn reset(&mut self, items: impl IntoIterator<Item = Arc<TimelineItem>>, own_user: Option<&OwnedUserId>) -> Vec<TimelineEntry> {
        self.items = items.into_iter().collect();
        self.pairing = Self::pairing_of(&self.items);
        self.items
            .iter()
            .map(|item| TimelineEntry::from_item(item, own_user, &self.pairing))
            .collect()
    }

    /// Applies a batch of changes: the same changes as entries, then a
    /// `Set` for each event whose line changed because of the others (the
    /// last one leaving a call, a start now paired with duration, a hangup now seen before another).
    pub fn apply(
        &mut self,
        diffs: Vec<VectorDiff<Arc<TimelineItem>>>,
        own_user: Option<&OwnedUserId>,
    ) -> Vec<VectorDiff<TimelineEntry>> {
        for diff in &diffs {
            diff.clone().apply(&mut self.items);
        }
        let before_pairing = std::mem::take(&mut self.pairing);
        self.pairing = Self::pairing_of(&self.items);
        let pairing = &self.pairing;
        let mut out: Vec<VectorDiff<TimelineEntry>> = diffs
            .into_iter()
            .map(|diff| diff.map(|item| TimelineEntry::from_item(&item, own_user, pairing)))
            .collect();
        let mut changed_ids = HashSet::new();
        for (id, before_call) in &before_pairing.calls {
            if self.pairing.calls.get(id) != Some(before_call) {
                changed_ids.insert(id.clone());
            }
        }
        for id in self.pairing.calls.keys() {
            if !before_pairing.calls.contains_key(id) {
                changed_ids.insert(id.clone());
            }
        }
        for id in before_pairing.suppressed.symmetric_difference(&self.pairing.suppressed) {
            changed_ids.insert(id.clone());
        }
        for id in changed_ids {
            if let Some((index, item)) = self
                .items
                .iter()
                .enumerate()
                .find(|(_, item)| &item.unique_id().0 == &id)
            {
                out.push(VectorDiff::Set {
                    index,
                    value: TimelineEntry::from_item(item, own_user, &self.pairing),
                });
            }
        }
        out
    }
}

impl Message {
    /// Whether the message can be edited now (#648). Ours, and either the
    /// SDK says so or the send was answered (it has its event id) before the
    /// sync echo came back, which would leave Edit greyed out for a text,
    /// notice or emote we just sent.
    pub fn can_edit_now(&self) -> bool {
        edit_allowed(
            self.is_own,
            self.can_edit,
            matches!(self.id, MessageId::Event(_)),
            matches!(
                self.kind,
                MessageKind::Text { .. } | MessageKind::Notice { .. } | MessageKind::Emote { .. }
            ),
        )
    }

    /// The send is still in flight (#397: greyed out until the server has it): a local echo that has only its transaction id. When the
    /// send was answered the item has its event id and is no longer sending, although it stays a local item until the sync echoes it back.
    pub fn is_sending(&self) -> bool {
        self.is_local_echo && matches!(self.id, MessageId::Transaction(_))
    }

    /// For the diagnostics: `remote`, `sent` (a local echo the server has taken, waiting for its echo) or `sending`.
    pub fn send_state(&self) -> &'static str {
        match (self.is_local_echo, &self.id) {
            (false, _) => "remote",
            (true, MessageId::Event(_)) => "sent",
            (true, MessageId::Transaction(_)) => "sending",
        }
    }

    /// The event id to pass to `fetch_details_for_event`, for remote events.
    fn event_id_for_fetch(&self) -> Option<OwnedEventId> {
        match &self.id {
            MessageId::Event(event_id) => Some(event_id.clone()),
            MessageId::Transaction(_) => None,
        }
    }

    fn from_event(
        unique_id: String,
        event: &EventTimelineItem,
        own_user: Option<&OwnedUserId>,
        call: Option<CallSummary>,
        suppressed: bool,
    ) -> Self {
        let profile = match event.sender_profile() {
            TimelineDetails::Ready(profile) => Some(profile),
            _ => None,
        };
        let sender_name = profile
            .and_then(|p| p.display_name.clone())
            .unwrap_or_else(|| event.sender().localpart().to_owned());
        let sender_avatar = profile
            .and_then(|p| p.avatar_url.clone())
            .map(MediaRef::from_mxc);

        let id = match event.identifier() {
            TimelineEventItemId::EventId(event_id) => MessageId::Event(event_id),
            TimelineEventItemId::TransactionId(txn_id) => MessageId::Transaction(txn_id),
        };

        if suppressed {
            return Self {
                unique_id,
                id,
                sender: event.sender().to_owned(),
                sender_name,
                sender_avatar,
                timestamp_ms: event.timestamp().0.into(),
                is_own: event.is_own(),
                is_local_echo: event.is_local_echo(),
                is_edited: false,
                mentions_me: false,
                can_edit: false,
                reactions: Vec::new(),
                in_reply_to: None,
                thread_root: None,
                thread: None,
                kind: MessageKind::CallPlumbing,
                shield: None,
                read_by: Vec::new(),
                state_kind: None,
                state_who: None,
                call: None,
            };
        }

        let reactions = event
            .content()
            .reactions()
            .map(|by_key| {
                by_key
                    .iter()
                    .map(|(key, senders)| Reaction {
                        key: key.clone(),
                        count: senders.len(),
                        mine: own_user.is_some_and(|me| senders.contains_key(me)),
                        senders: senders.keys().cloned().collect(),
                    })
                    .collect()
            })
            .unwrap_or_default();

        let in_reply_to = event.content().in_reply_to().map(|details| {
            let embedded = match &details.event {
                TimelineDetails::Ready(embedded) => Some(embedded),
                _ => None,
            };
            ReplyPreview {
                event_id: details.event_id.clone(),
                sender_name: embedded.map(|e| {
                    match &e.sender_profile {
                        TimelineDetails::Ready(profile) => profile.display_name.clone(),
                        _ => None,
                    }
                    .unwrap_or_else(|| e.sender.localpart().to_owned())
                }),
                sender: embedded.map(|e| e.sender.clone()),
                sender_avatar: embedded.and_then(|e| match &e.sender_profile {
                    TimelineDetails::Ready(profile) => profile.avatar_url.clone().map(MediaRef::from_mxc),
                    _ => None,
                }),
                summary: embedded
                    .map(|e| MessageKind::from_content(&e.content, e.sender.localpart()).summary()),
            }
        });

        let thread_root = event.content().thread_root();

        let thread = event.content().thread_summary().and_then(|summary| {
            let root_event_id = event.event_id()?.to_owned();
            let latest = match &summary.latest_event {
                TimelineDetails::Ready(embedded) => Some(embedded.as_ref()),
                _ => None,
            };
            let latest_sender_name = latest.map(|e| {
                match &e.sender_profile {
                    TimelineDetails::Ready(profile) => profile.display_name.clone(),
                    _ => None,
                }
                .unwrap_or_else(|| e.sender.localpart().to_owned())
            });
            let latest_summary = latest
                .map(|e| MessageKind::from_content(&e.content, e.sender.localpart()).summary());
            Some(ThreadSummary {
                root_event_id,
                reply_count: summary.num_replies,
                latest_sender_name,
                latest_summary,
            })
        });

        let (kind, state_kind, state_who) = if let Some(call_summary) = &call {
            let state_who = Some(sender_name.clone());
            if call_summary.ended {
                let text = if let Some(dur) = &call_summary.duration {
                    format!("Call ended · lasted {dur}")
                } else {
                    format!("{sender_name} ended a call")
                };
                (MessageKind::State(text), Some(StateKind::CallEnded), state_who)
            } else {
                (
                    MessageKind::State(format!("{sender_name} started a call")),
                    Some(StateKind::CallStarted),
                    state_who,
                )
            }
        } else if call_membership(event).is_none() && hangup_call_id(event).is_some() {
            // A second hangup of a call already ended: no line of its own.
            (MessageKind::CallPlumbing, None, None)
        } else {
            let kind = MessageKind::from_content(event.content(), &sender_name);
            let state_kind = StateKind::of(event.content());
            let state_who = matches!(kind, MessageKind::State(_)).then(|| match event.content() {
                TimelineItemContent::MembershipChange(change) => change
                    .display_name()
                    .unwrap_or_else(|| change.user_id().to_string()),
                _ => sender_name.clone(),
            });
            (kind, state_kind, state_who)
        };

        Self {
            unique_id,
            id,
            sender: event.sender().to_owned(),
            sender_name,
            sender_avatar,
            timestamp_ms: event.timestamp().0.into(),
            is_own: event.is_own(),
            is_local_echo: event.is_local_echo(),
            is_edited: event.content().as_message().is_some_and(|m| m.is_edited()),
            mentions_me: !event.is_own() && mentions_user(event.content(), own_user),
            can_edit: event.is_editable() && event.content().as_message().is_some(),
            reactions,
            in_reply_to,
            thread_root,
            thread,
            kind,
            shield: Shield::of(event),
            read_by: event
                .read_receipts()
                .keys()
                .filter(|user| own_user != Some(*user))
                .cloned()
                .collect(),
            state_kind,
            state_who,
            call,
        }
    }
}

/// Whether a message mentions `me`: in `m.mentions` (their ID, or the room),
/// or as a pill in the formatted body, or `@room` written out.
fn mentions_user(content: &TimelineItemContent, me: Option<&OwnedUserId>) -> bool {
    use matrix_sdk::ruma::events::room::message::MessageType;
    let Some(message) = content.as_message() else {
        return false;
    };
    if let Some(mentions) = message.mentions()
        && (mentions.room || me.is_some_and(|me| mentions.user_ids.contains(me)))
    {
        return true;
    }
    let html = match message.msgtype() {
        MessageType::Text(t) => t.formatted.as_ref().map(|f| f.body.as_str()),
        MessageType::Notice(t) => t.formatted.as_ref().map(|f| f.body.as_str()),
        MessageType::Emote(t) => t.formatted.as_ref().map(|f| f.body.as_str()),
        _ => None,
    };
    if let (Some(me), Some(html)) = (me, html) {
        let id = me.as_str();
        if html.contains(&format!("matrix.to/#/{id}"))
            || html.contains(&format!("matrix.to/#/{}", id.replace('@', "%40")))
        {
            return true;
        }
    }
    message.body().split_whitespace().any(|word| word == "@room")
}

impl StateKind {
    /// The kind of state line this content makes, if it makes one.
    fn of(content: &TimelineItemContent) -> Option<Self> {
        match content {
            TimelineItemContent::MembershipChange(change) => Some(match change.change() {
                Some(MembershipChange::Joined | MembershipChange::InvitationAccepted) => Self::Joined,
                Some(MembershipChange::Left | MembershipChange::InvitationRejected) => Self::Left,
                Some(
                    MembershipChange::Kicked
                    | MembershipChange::Banned
                    | MembershipChange::KickedAndBanned,
                ) => Self::Removed,
                _ => Self::Other,
            }),
            TimelineItemContent::CallInvite | TimelineItemContent::RtcNotification { .. } => {
                Some(Self::CallStarted)
            }
            TimelineItemContent::OtherState(state)
                if state.content().event_type().to_string() != CALL_MEMBER_EVENT =>
            {
                Some(Self::Other)
            }
            _ => None,
        }
    }
}

impl MessageKind {
    /// Kept in the timeline but never drawn as a row.
    pub fn is_hidden(&self) -> bool {
        matches!(self, Self::ProfileChange | Self::CallPlumbing)
    }

    /// One-line plain-text rendering, for reply quotes and room previews.
    pub fn summary(&self) -> String {
        match self {
            Self::Text { body, .. } | Self::Notice { body, .. } | Self::Emote { body, .. } => {
                body.clone()
            }
            Self::Image { body, .. } => format!("🖼 {body}"),
            Self::File { body, .. } => format!("📎 {body}"),
            Self::Video { body, .. } => format!("🎞 {body}"),
            Self::Audio { body, .. } => format!("🎵 {body}"),
            Self::Gallery { caption, items, .. } => {
                if caption.is_empty() {
                    format!("🖼 {} images", items.len())
                } else {
                    format!("🖼 {caption}")
                }
            }
            Self::Redacted => "Message deleted".into(),
            Self::UnableToDecrypt => "Unable to decrypt".into(),
            Self::State(text) => text.clone(),
            Self::ProfileChange => "updated their profile".into(),
            Self::CallPlumbing => "call".into(),
            Self::Unsupported(what) => format!("Unsupported: {what}"),
        }
    }

    /// The editable source text, if this is a text-like message.
    pub fn plain_body(&self) -> Option<&str> {
        match self {
            Self::Text { body, .. } | Self::Notice { body, .. } | Self::Emote { body, .. } => {
                Some(body)
            }
            _ => None,
        }
    }

    /// An MSC4274 gallery: its caption and every item, each with the size its
    /// tile reserves (#905).
    fn from_gallery(gallery: &GalleryMessageEventContent) -> Self {
        let items = gallery
            .itemtypes
            .iter()
            .filter_map(|item| match item {
                GalleryItemType::Image(image) => Some(GalleryItem {
                    body: image.body.clone(),
                    kind: GalleryItemKind::Image,
                    media: MediaRef::from_source(image.source.clone()),
                    thumbnail: None,
                    width: image
                        .info
                        .as_ref()
                        .and_then(|i| i.width)
                        .and_then(uint_to_u32),
                    height: image
                        .info
                        .as_ref()
                        .and_then(|i| i.height)
                        .and_then(uint_to_u32),
                    blurhash: image.info.as_ref().and_then(|i| i.blurhash.clone()),
                    duration: None,
                    size: image.info.as_ref().and_then(|i| i.size).map(u64::from),
                    mime: image.info.as_ref().and_then(|i| i.mimetype.clone()),
                }),
                GalleryItemType::Video(video) => Some(GalleryItem {
                    body: video.body.clone(),
                    kind: GalleryItemKind::Video,
                    media: MediaRef::from_source(video.source.clone()),
                    thumbnail: video
                        .info
                        .as_ref()
                        .and_then(|i| i.thumbnail_source.clone())
                        .map(MediaRef::from_source),
                    width: video
                        .info
                        .as_ref()
                        .and_then(|i| i.width)
                        .and_then(uint_to_u32),
                    height: video
                        .info
                        .as_ref()
                        .and_then(|i| i.height)
                        .and_then(uint_to_u32),
                    blurhash: video.info.as_ref().and_then(|i| i.blurhash.clone()),
                    duration: video.info.as_ref().and_then(|i| i.duration),
                    size: video.info.as_ref().and_then(|i| i.size).map(u64::from),
                    mime: video.info.as_ref().and_then(|i| i.mimetype.clone()),
                }),
                GalleryItemType::Audio(audio) => Some(GalleryItem {
                    body: audio.body.clone(),
                    kind: GalleryItemKind::Audio,
                    media: MediaRef::from_source(audio.source.clone()),
                    thumbnail: None,
                    width: None,
                    height: None,
                    blurhash: None,
                    duration: audio.info.as_ref().and_then(|i| i.duration),
                    size: audio.info.as_ref().and_then(|i| i.size).map(u64::from),
                    mime: audio.info.as_ref().and_then(|i| i.mimetype.clone()),
                }),
                GalleryItemType::File(file) => Some(GalleryItem {
                    body: file.body.clone(),
                    kind: GalleryItemKind::File,
                    media: MediaRef::from_source(file.source.clone()),
                    thumbnail: None,
                    width: None,
                    height: None,
                    blurhash: None,
                    duration: None,
                    size: file.info.as_ref().and_then(|i| i.size).map(u64::from),
                    mime: file.info.as_ref().and_then(|i| i.mimetype.clone()),
                }),
                // A gallery item type this client does not know: no tile.
                _ => None,
            })
            .collect();
        Self::Gallery {
            caption: gallery.body.clone(),
            html: sanitized_html(gallery.formatted.as_ref()),
            items,
        }
    }

    /// `sender_name` is the subject for state changes made by the sender.
    fn from_content(content: &TimelineItemContent, sender_name: &str) -> Self {
        match content {
            TimelineItemContent::MsgLike(msg_like) => match &msg_like.kind {
                MsgLikeKind::Message(message) => match message.msgtype() {
                    MessageType::Text(text) => Self::Text {
                        body: text.body.clone(),
                        html: sanitized_html(text.formatted.as_ref()),
                    },
                    MessageType::Notice(notice) => Self::Notice {
                        body: notice.body.clone(),
                        html: sanitized_html(notice.formatted.as_ref()),
                    },
                    MessageType::Emote(emote) => Self::Emote {
                        body: emote.body.clone(),
                        html: sanitized_html(emote.formatted.as_ref()),
                    },
                    MessageType::Image(image) => Self::Image {
                        body: image.body.clone(),
                        media: MediaRef::from_source(image.source.clone()),
                        width: image
                            .info
                            .as_ref()
                            .and_then(|i| i.width)
                            .and_then(uint_to_u32),
                        height: image
                            .info
                            .as_ref()
                            .and_then(|i| i.height)
                            .and_then(uint_to_u32),
                        blurhash: image.info.as_ref().and_then(|i| i.blurhash.clone()),
                    },
                    MessageType::File(file) => Self::File {
                        body: file.body.clone(),
                        media: MediaRef::from_source(file.source.clone()),
                        size: file.info.as_ref().and_then(|i| i.size).map(u64::from),
                        mime: file.info.as_ref().and_then(|i| i.mimetype.clone()),
                    },
                    MessageType::Video(video) => Self::Video {
                        body: video.body.clone(),
                        media: MediaRef::from_source(video.source.clone()),
                        thumbnail: video
                            .info
                            .as_ref()
                            .and_then(|i| i.thumbnail_source.clone())
                            .map(MediaRef::from_source),
                        width: video
                            .info
                            .as_ref()
                            .and_then(|i| i.width)
                            .and_then(uint_to_u32),
                        height: video
                            .info
                            .as_ref()
                            .and_then(|i| i.height)
                            .and_then(uint_to_u32),
                        duration: video.info.as_ref().and_then(|i| i.duration),
                    },
                    MessageType::Audio(audio) => Self::Audio {
                        body: audio.body.clone(),
                        media: MediaRef::from_source(audio.source.clone()),
                        size: audio.info.as_ref().and_then(|i| i.size).map(u64::from),
                        mime: audio.info.as_ref().and_then(|i| i.mimetype.clone()),
                        duration: audio.info.as_ref().and_then(|i| i.duration),
                    },
                    MessageType::Gallery(gallery) => Self::from_gallery(gallery),
                    other => Self::Unsupported(other.msgtype().to_owned()),
                },
                MsgLikeKind::Redacted => Self::Redacted,
                MsgLikeKind::UnableToDecrypt(_) => Self::UnableToDecrypt,
                MsgLikeKind::Sticker(_) => Self::Unsupported("sticker".into()),
                MsgLikeKind::Poll(_) => Self::Unsupported("poll".into()),
                MsgLikeKind::LiveLocation(_) => Self::Unsupported("live location".into()),
                MsgLikeKind::Other(other)
                    if CALL_PLUMBING_EVENTS.contains(&other.event_type().to_string().as_str()) =>
                {
                    Self::CallPlumbing
                }
                MsgLikeKind::Other(_) => Self::Unsupported("message".into()),
            },
            TimelineItemContent::MembershipChange(change) => {
                let who = change
                    .display_name()
                    .unwrap_or_else(|| change.user_id().to_string());
                Self::State(format!("{who} {}", describe_membership(change.change())))
            }
            TimelineItemContent::ProfileChange(_) => Self::ProfileChange,
            TimelineItemContent::OtherState(state)
                if state.content().event_type().to_string() == CALL_MEMBER_EVENT =>
            {
                Self::CallPlumbing
            }
            TimelineItemContent::OtherState(state) => Self::State(format!(
                "{sender_name} {}",
                describe_state(&state.content().event_type())
            )),
            TimelineItemContent::FailedToParseMessageLike { event_type, .. } => {
                Self::Unsupported(event_type.to_string())
            }
            TimelineItemContent::FailedToParseState { event_type, .. } => {
                Self::Unsupported(event_type.to_string())
            }
            // A ring, as Discord puts it.
            TimelineItemContent::CallInvite | TimelineItemContent::RtcNotification { .. } => {
                Self::State(format!("{sender_name} started a call"))
            }
        }
    }
}

/// Strip everything the Matrix spec does not allow in formatted bodies.
fn sanitized_html(formatted: Option<&FormattedBody>) -> Option<String> {
    let formatted = formatted.filter(|f| f.format == MessageFormat::Html)?;
    let html = ruma_html::Html::parse(&formatted.body);
    html.sanitize();
    Some(html.to_string())
}

fn describe_membership(change: Option<MembershipChange>) -> &'static str {
    match change {
        Some(MembershipChange::Joined) => "joined the room",
        Some(MembershipChange::Left) => "left the room",
        Some(MembershipChange::Invited) => "was invited",
        Some(MembershipChange::InvitationAccepted) => "accepted the invite",
        Some(MembershipChange::InvitationRejected) => "declined the invite",
        Some(MembershipChange::InvitationRevoked) => "had their invite revoked",
        Some(MembershipChange::Banned) => "was banned",
        Some(MembershipChange::Unbanned) => "was unbanned",
        Some(MembershipChange::Kicked) => "was kicked",
        Some(MembershipChange::KickedAndBanned) => "was kicked and banned",
        Some(MembershipChange::Knocked) => "knocked",
        Some(MembershipChange::KnockAccepted) => "had their knock accepted",
        Some(MembershipChange::KnockRetracted) => "retracted their knock",
        Some(MembershipChange::KnockDenied) => "had their knock denied",
        _ => "changed their membership",
    }
}

fn describe_state(event_type: &StateEventType) -> String {
    match event_type {
        StateEventType::RoomCreate => "created the room".into(),
        StateEventType::RoomName => "changed the room name".into(),
        StateEventType::RoomTopic => "changed the topic".into(),
        StateEventType::RoomAvatar => "changed the room icon".into(),
        StateEventType::RoomCanonicalAlias => "changed the room address".into(),
        StateEventType::RoomJoinRules => "changed who can join".into(),
        StateEventType::RoomHistoryVisibility => "changed history visibility".into(),
        StateEventType::RoomPowerLevels => "changed permissions".into(),
        StateEventType::RoomEncryption => "enabled encryption".into(),
        StateEventType::RoomPinnedEvents => "changed pinned messages".into(),
        other => format!("changed {other}"),
    }
}

/// Actions on an open timeline. Clone freely; all clones share the timeline.
#[derive(Clone)]
pub struct TimelineHandle {
    pub(crate) core: Core,
    pub(crate) timeline: Arc<Timeline>,
    pub(crate) typing: TypingNotice,
    /// Aborts the diff-forwarding task when the last handle is dropped.
    _forwarder: Arc<AbortOnDrop>,
}

/// Incremental updates for one timeline. The first batch is always a
/// [`VectorDiff::Reset`] with the items known at open time.
pub struct TimelineUpdates {
    rx: mpsc::UnboundedReceiver<Vec<VectorDiff<TimelineEntry>>>,
}

/// Result of opening a room: the action handle and the update stream.
pub struct OpenTimeline {
    pub handle: TimelineHandle,
    pub updates: TimelineUpdates,
}

struct AbortOnDrop(JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl TimelineUpdates {
    pub async fn next(&mut self) -> Option<Vec<VectorDiff<TimelineEntry>>> {
        self.rx.recv().await
    }
}

impl TimelineHandle {
    /// The room this timeline is of.
    pub fn room_id(&self) -> matrix_sdk::ruma::OwnedRoomId {
        self.timeline.room().room_id().to_owned()
    }

    /// Send a message. Markdown is rendered to HTML when it contains any
    /// formatting; plain text otherwise. Shows up as a local echo first.
    pub fn send_text(&self, body: String) -> CoreFuture<()> {
        self.send_text_with(body, Vec::new())
    }

    /// [`Self::send_text`], with each `:code:` of `emotes` (code, `mxc://`
    /// URI: custom emoji) in it sent as a picture.
    pub fn send_text_with(&self, body: String, emotes: Vec<(String, String)>) -> CoreFuture<()> {
        let timeline = self.timeline.clone();
        let content = RoomMessageEventContent::from(crate::emotes::message_content(&body, &emotes));
        self.core.run(async move {
            timeline.send(content.into()).await?;
            Ok(())
        })
    }

    /// Reply to `in_reply_to` with markdown `body`.
    pub fn send_reply(&self, body: String, in_reply_to: OwnedEventId) -> CoreFuture<()> {
        self.send_reply_with(body, in_reply_to, Vec::new())
    }

    /// [`Self::send_reply`] with custom emoji (see [`Self::send_text_with`]).
    pub fn send_reply_with(
        &self,
        body: String,
        in_reply_to: OwnedEventId,
        emotes: Vec<(String, String)>,
    ) -> CoreFuture<()> {
        let timeline = self.timeline.clone();
        let content = crate::emotes::message_content(&body, &emotes);
        self.core.run(async move {
            timeline.send_reply(content, in_reply_to).await?;
            Ok(())
        })
    }

    /// Replace the text of one of the user's own messages.
    pub fn edit(&self, message: MessageId, body: String) -> CoreFuture<()> {
        self.edit_with(message, body, Vec::new())
    }

    /// [`Self::edit`] with custom emoji (see [`Self::send_text_with`]).
    pub fn edit_with(
        &self,
        message: MessageId,
        body: String,
        emotes: Vec<(String, String)>,
    ) -> CoreFuture<()> {
        let timeline = self.timeline.clone();
        let content = EditedContent::RoomMessage(crate::emotes::message_content(&body, &emotes));
        self.core.run(async move {
            timeline
                .edit(&TimelineEventItemId::from(&message), content)
                .await?;
            Ok(())
        })
    }

    /// Delete (redact) a message.
    pub fn redact(&self, message: MessageId) -> CoreFuture<()> {
        let timeline = self.timeline.clone();
        self.core.run(async move {
            timeline
                .redact(&TimelineEventItemId::from(&message), None)
                .await?;
            Ok(())
        })
    }

    /// Upload `path` and send it as an attachment, picking the message type
    /// (file/image/video/audio) from its guessed MIME type.
    pub fn send_attachment(&self, path: PathBuf) -> CoreFuture<()> {
        let timeline = self.timeline.clone();
        self.core.run(async move {
            let mime = mime_guess::from_path(&path).first_or_octet_stream();
            // Pictures go with their size and a blurred preview.
            let info = if mime.type_() == mime_guess::mime::IMAGE {
                std::fs::read(&path)
                    .ok()
                    .and_then(|bytes| crate::blur::image_info(&bytes, mime.essence_str()))
            } else {
                None
            };
            let config = AttachmentConfig {
                info,
                ..AttachmentConfig::default()
            };
            timeline.send_attachment(path, mime, config).await?;
            Ok(())
        })
    }

    /// Upload in-memory bytes (a dropped or pasted file) as an attachment.
    /// The message type follows `mime`, falling back to the file name's
    /// extension and then to a generic file.
    pub fn send_attachment_bytes(
        &self,
        filename: String,
        mime: String,
        bytes: Vec<u8>,
    ) -> CoreFuture<()> {
        let timeline = self.timeline.clone();
        self.core.run(async move {
            let mime = mime
                .parse::<mime_guess::Mime>()
                .ok()
                .filter(|m| m.type_() != mime_guess::mime::STAR)
                .unwrap_or_else(|| mime_guess::from_path(&filename).first_or_octet_stream());
            let config = AttachmentConfig {
                info: crate::blur::image_info(&bytes, mime.essence_str()).or_else(|| {
                    // Other files say how big they are.
                    Some(matrix_sdk::attachment::AttachmentInfo::File(
                        matrix_sdk::attachment::BaseFileInfo {
                            size: matrix_sdk::ruma::UInt::new(bytes.len() as u64),
                        },
                    ))
                }),
                ..AttachmentConfig::default()
            };
            timeline
                .send_attachment(AttachmentSource::Data { bytes, filename }, mime, config)
                .await?;
            Ok(())
        })
    }

    /// Upload several pictures/clips and send them as one MSC4274 gallery
    /// (#905), with `caption` as the message's text. Each item keeps its file
    /// name, MIME type and size, so a client can reserve its tile at once.
    pub fn send_gallery(
        &self,
        caption: String,
        files: Vec<(String, String, Vec<u8>)>,
        in_reply_to: Option<OwnedEventId>,
    ) -> CoreFuture<()> {
        let timeline = self.timeline.clone();
        self.core.run(async move {
            use matrix_sdk::attachment::{AttachmentInfo, BaseFileInfo, BaseImageInfo, BaseVideoInfo};
            use matrix_sdk::ruma::events::room::message::TextMessageEventContent;
            use matrix_sdk_ui::timeline::GalleryConfig;
            let body = caption.trim().to_owned();
            let mut gallery = GalleryConfig::new();
            for (filename, mime, bytes) in files {
                let mime = mime
                    .parse::<mime_guess::Mime>()
                    .ok()
                    .filter(|m| m.type_() != mime_guess::mime::STAR)
                    .unwrap_or_else(|| mime_guess::from_path(&filename).first_or_octet_stream());
                let size = matrix_sdk::ruma::UInt::new(bytes.len() as u64);
                let info = if mime.type_() == mime_guess::mime::IMAGE {
                    crate::blur::image_info(&bytes, mime.essence_str()).unwrap_or_else(|| {
                        AttachmentInfo::Image(BaseImageInfo {
                            size,
                            ..BaseImageInfo::default()
                        })
                    })
                } else if mime.type_() == mime_guess::mime::VIDEO {
                    AttachmentInfo::Video(BaseVideoInfo {
                        size,
                        ..BaseVideoInfo::default()
                    })
                } else if mime.type_() == mime_guess::mime::AUDIO {
                    AttachmentInfo::Audio(matrix_sdk::attachment::BaseAudioInfo {
                        size,
                        ..Default::default()
                    })
                } else {
                    AttachmentInfo::File(BaseFileInfo { size })
                };
                gallery = gallery.add_item(matrix_sdk_ui::timeline::GalleryItemInfo {
                    source: AttachmentSource::Data { bytes, filename },
                    content_type: mime,
                    attachment_info: info,
                    caption: None,
                    thumbnail: None,
                });
            }
            gallery = gallery
                .caption(Some(TextMessageEventContent::plain(body)))
                .in_reply_to(in_reply_to);
            timeline.send_gallery(gallery).await?;
            Ok(())
        })
    }

    /// Add or remove the current user's reaction with `key` on a message.
    pub fn toggle_reaction(&self, message: MessageId, key: String) -> CoreFuture<()> {
        let timeline = self.timeline.clone();
        self.core.run(async move {
            timeline
                .toggle_reaction(&TimelineEventItemId::from(&message), &key)
                .await?;
            Ok(())
        })
    }

    /// Load older history. Resolves to `true` once the start of the room is reached.
    pub fn paginate_backwards(&self, count: u16) -> CoreFuture<bool> {
        let timeline = self.timeline.clone();
        HISTORY_REQUESTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.core
            .run(async move { Ok(timeline.paginate_backwards(count).await?) })
    }

    /// Send a public read receipt for the latest event, if it moved forward.
    ///
    /// This only drives the "seen" indicator other users see; it has no
    /// effect on the fully-read marker or the "new messages" divider.
    pub fn send_read_receipt(&self) -> CoreFuture<bool> {
        let timeline = self.timeline.clone();
        self.core.run(async move {
            let started = crate::rt::Instant::now();
            let sent = timeline.mark_as_read(ReceiptType::Read).await?;
            crate::messages::keep_marked_unread(timeline.room(), started).await;
            Ok(sent)
        })
    }

    /// Advance the fully-read marker to the latest event.
    ///
    /// This is what positions the SDK's read-marker virtual item (rendered as
    /// the "new messages" divider): the divider sits just above the first
    /// event that was still unread *before* this call. Callers should send
    /// this once a room has actually been caught up with — e.g. when leaving
    /// it or sending a message — not on every incoming message, otherwise the
    /// marker would advance out from under the user before they can see it.
    pub fn mark_as_fully_read(&self) -> CoreFuture<bool> {
        let timeline = self.timeline.clone();
        self.core.run(async move {
            let started = crate::rt::Instant::now();
            let sent = timeline.mark_as_read(ReceiptType::FullyRead).await?;
            crate::messages::keep_marked_unread(timeline.room(), started).await;
            Ok(sent)
        })
    }
}

impl Session {
    /// Open a room's live timeline. Subscribes the room in sliding sync and
    /// kicks off an initial back-fill so it is not empty on first render.
    pub fn timeline(&self, room_id: OwnedRoomId) -> CoreFuture<OpenTimeline> {
        self.open_timeline(room_id, None)
    }

    /// Open a thread's timeline: the replies to `root_event_id`, focused and
    /// filtered the same way a permalink would be. Sending through the
    /// returned handle posts into the thread.
    pub fn thread(
        &self,
        room_id: OwnedRoomId,
        root_event_id: OwnedEventId,
    ) -> CoreFuture<OpenTimeline> {
        self.open_timeline(room_id, Some(root_event_id))
    }

    fn open_timeline(
        &self,
        room_id: OwnedRoomId,
        thread_root: Option<OwnedEventId>,
    ) -> CoreFuture<OpenTimeline> {
        let core = self.core.clone();
        let client = self.client.clone();
        let sync = self.sync.clone();
        let own_user = self.user_id();

        self.core.run(async move {
            let room = client
                .get_room(&room_id)
                .ok_or_else(|| Error::UnknownRoom(room_id.clone()))?;
            // The subscription goes out beside the build, not before it (#312). It names the
            // rooms opened lately together: a room opened in the background (a neighbour
            // kept warm) must not replace the one in view, which would stop its pins and
            // other subscribed state (#364).
            let _subscribing = {
                let sync = sync.clone();
                let rooms = subscribed_with(&sync, &room_id);
                core.spawn(async move {
                    let rooms: Vec<&matrix_sdk::ruma::RoomId> = rooms.iter().map(|r| &**r).collect();
                    sync.room_list_service().set_room_subscriptions(&rooms).await;
                })
            };

            let timeline = Arc::new(match thread_root {
                Some(root_event_id) => {
                    room.timeline_builder()
                        .with_focus(TimelineFocus::Thread { root_event_id })
                        .build()
                        .await?
                }
                None => room.timeline().await?,
            });
            let (initial, stream) = timeline.subscribe().await;
            let mut call_ends = CallEnds::default();
            let initial_entries: Vec<TimelineEntry> = call_ends.reset(initial.iter().cloned(), own_user.as_ref());

            let (tx, rx) = mpsc::unbounded_channel();
            let reset = VectorDiff::Reset { values: initial_entries.iter().cloned().collect() };

            // The first fill of history starts at once; the room is handed over
            // when it is in (what is on disk comes in a few ms) or after
            // `FIRST_FILL_WAIT`, so a screen's worth shows together rather than
            // the newest few rows with the rest popping in above.
            let backfill = timeline.clone();
            HISTORY_REQUESTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let first_fill = core.spawn(async move {
                if let Err(err) = backfill.paginate_backwards(INITIAL_BACKFILL).await {
                    warn!(%err, "initial back-pagination failed");
                }
            });

            let forwarder = core.spawn({
                let timeline = timeline.clone();
                async move {
                    pin_mut!(stream);
                    // Replied-to events the SDK has not loaded yet; fetched once each.
                    let mut requested_replies = ReplyFetches::default();
                    let request = |requested: &mut ReplyFetches, entry: &TimelineEntry| {
                        if let TimelineEntry::Message(message) = entry
                            && let Some(reply) = &message.in_reply_to
                            && let Some(event_id) = message.event_id_for_fetch()
                            && requested.want(&event_id, reply.summary.is_none())
                        {
                            let timeline = timeline.clone();
                            crate::rt::spawn(fetch_reply_details(timeline, event_id));
                        }
                    };
                    let _ = crate::rt::timeout(FIRST_FILL_WAIT, first_fill).await;
                    let mut first = vec![reset];
                    // The timeline hears of what the fill added a moment after it
                    // ends: take in what follows until it goes quiet.
                    for _ in 0..20 {
                        match crate::rt::timeout(FIRST_FILL_QUIET, stream.next()).await {
                            Ok(Some(diffs)) => first.extend(call_ends.apply(diffs, own_user.as_ref())),
                            _ => break,
                        }
                    }
                    for entry in &initial_entries {
                        request(&mut requested_replies, entry);
                    }
                    for diff in &first[1..] {
                        match diff {
                            VectorDiff::Append { values } | VectorDiff::Reset { values } => {
                                values.iter().for_each(|e| request(&mut requested_replies, e));
                            }
                            VectorDiff::Insert { value, .. }
                            | VectorDiff::PushBack { value }
                            | VectorDiff::PushFront { value }
                            | VectorDiff::Set { value, .. } => request(&mut requested_replies, value),
                            _ => {}
                        }
                    }
                    if tx.send(first).is_err() {
                        return;
                    }
                    while let Some(diffs) = stream.next().await {
                        let diffs = call_ends.apply(diffs, own_user.as_ref());
                        for diff in &diffs {
                            match diff {
                                VectorDiff::Append { values } => {
                                    values.iter().for_each(|e| request(&mut requested_replies, e));
                                }
                                VectorDiff::Insert { value, .. }
                                | VectorDiff::PushBack { value }
                                | VectorDiff::PushFront { value }
                                | VectorDiff::Set { value, .. } => request(&mut requested_replies, value),
                                VectorDiff::Reset { values } => {
                                    values.iter().for_each(|e| request(&mut requested_replies, e));
                                }
                                _ => {}
                            }
                        }
                        if tx.send(diffs).is_err() {
                            debug!(%room_id, "timeline consumer dropped, stopping");
                            break;
                        }
                    }
                }
            });

            Ok(OpenTimeline {
                handle: TimelineHandle {
                    core,
                    timeline,
                    typing: TypingNotice::default(),
                    _forwarder: Arc::new(AbortOnDrop(forwarder)),
                },
                updates: TimelineUpdates { rx },
            })
        })
    }
}

fn uint_to_u32(value: matrix_sdk::ruma::UInt) -> Option<u32> {
    u32::try_from(u64::from(value)).ok()
}

/// Why a message in an encrypted room may not be what it seems: a red
/// shield for real problems, grey for weaker ones. `None` on a message means
/// nothing to flag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shield {
    pub red: bool,
    pub reason: String,
    /// The session (device) that encrypted the message, when the crypto layer
    /// knows it; the UIs' shield sheet names it (#866).
    pub device: Option<String>,
}

impl Shield {
    fn of(event: &EventTimelineItem) -> Option<Self> {
        use matrix_sdk_ui::timeline::{
            TimelineEventShieldState, TimelineEventShieldStateCode as Code,
        };
        let (red, code) = match event.get_shield(false) {
            TimelineEventShieldState::Red { code } => (true, code),
            TimelineEventShieldState::Grey { code } => (false, code),
            TimelineEventShieldState::None => return None,
        };
        let reason = match code {
            Code::AuthenticityNotGuaranteed => {
                "The authenticity of this encrypted message can't be guaranteed on this device."
            }
            Code::UnknownDevice => "Encrypted by an unknown or deleted device.",
            Code::UnsignedDevice => "Encrypted by a device not verified by its owner.",
            Code::UnverifiedIdentity => "Encrypted by a user you haven't verified.",
            Code::VerificationViolation => {
                "The sender's identity has changed since you verified them."
            }
            Code::MismatchedSender => {
                "The sender doesn't match the device that encrypted this message."
            }
            Code::SentInClear => "Not encrypted.",
        };
        Some(Self {
            red,
            reason: reason.to_owned(),
            device: event
                .encryption_info()
                .and_then(|info| info.sender_device.as_ref())
                .map(|device| device.to_string()),
        })
    }
}

impl Session {
    /// When the user last read `room_id` up to (their fully-read marker's
    /// event time, ms). The timeline's own marker only shows when that event
    /// has a row; a removed reaction or a deletion does not, so the UI places
    /// the "new messages" divider from this instead.
    pub fn fully_read_at(&self, room_id: OwnedRoomId) -> CoreFuture<Option<u64>> {
        let session = self.clone();
        self.core.run(async move {
            use matrix_sdk::ruma::events::fully_read::FullyReadEventContent;
            let room = session.room(&room_id)?;
            let Some(raw) = room.account_data_static::<FullyReadEventContent>().await? else {
                return Ok(None);
            };
            let event_id = raw.deserialize()?.content.event_id;
            let event = room.load_or_fetch_event(&event_id, None).await?;
            Ok(event
                .raw()
                .get_field::<u64>("origin_server_ts")
                .ok()
                .flatten())
        })
    }
}

/// Which replies have had their replied-to event requested: a reply whose
/// quote is still a placeholder is asked for once.
#[derive(Debug, Default)]
pub(crate) struct ReplyFetches {
    requested: HashSet<OwnedEventId>,
}

impl ReplyFetches {
    /// Whether to start fetching the quote of the reply `event_id` now.
    pub(crate) fn want(&mut self, event_id: &OwnedEventId, unresolved: bool) -> bool {
        unresolved && self.requested.insert(event_id.clone())
    }
}

/// Delays before each retry of a failed quote fetch: the SDK says
/// "not in the timeline" when the reply's own echo is still being swapped in.
const REPLY_FETCH_RETRIES: [Duration; 5] = [
    Duration::from_millis(150),
    Duration::from_millis(400),
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(4),
];

/// Ask the SDK for the replied-to event of the reply `event_id`, trying again
/// after a failure so a quote never stays a placeholder for a transient error.
async fn fetch_reply_details(timeline: Arc<Timeline>, event_id: OwnedEventId) {
    for delay in std::iter::once(Duration::ZERO).chain(REPLY_FETCH_RETRIES) {
        tokio::time::sleep(delay).await;
        match timeline.fetch_details_for_event(&event_id).await {
            Ok(()) => return,
            Err(err) => debug!(%err, "could not fetch reply details"),
        }
    }
}

#[cfg(test)]
mod reply_fetch_tests {
    use super::*;

    #[test]
    fn a_placeholder_quote_is_requested_once() {
        let id = OwnedEventId::try_from("$reply:example.org").expect("id");
        let mut fetches = ReplyFetches::default();
        assert!(!fetches.want(&id, false), "a resolved quote needs nothing");
        assert!(fetches.want(&id, true), "a placeholder is requested");
        assert!(!fetches.want(&id, true), "but only once");
    }
}

#[cfg(test)]
mod call_pairing_tests {
    use super::*;

    #[test]
    fn duration_formatting_seconds_minutes_hours() {
        assert_eq!(format_call_duration(Duration::from_secs(0)), "0s");
        assert_eq!(format_call_duration(Duration::from_secs(42)), "42s");
        assert_eq!(format_call_duration(Duration::from_secs(59)), "59s");
        assert_eq!(format_call_duration(Duration::from_secs(60)), "1m 0s");
        assert_eq!(format_call_duration(Duration::from_secs(72)), "1m 12s");
        assert_eq!(format_call_duration(Duration::from_secs(252)), "4m 12s");
        assert_eq!(format_call_duration(Duration::from_secs(3600)), "1h 0m 0s");
        assert_eq!(format_call_duration(Duration::from_secs(5025)), "1h 23m 45s");
    }

    #[test]
    fn start_and_end_pairing_collapses_at_start_position_with_duration_hiding_end() {
        let starts = vec![RawCallStart {
            unique_id: "start_1".into(),
            timestamp_ms: 10_000,
            call_id: Some("call_abc".into()),
        }];
        let ends = vec![RawCallEnd {
            unique_id: "end_1".into(),
            timestamp_ms: 52_000,
            call_id: Some("call_abc".into()),
        }];

        let pairing = pair_call_events(starts, ends);

        assert_eq!(
            pairing.calls.get("start_1"),
            Some(&CallSummary {
                ended: true,
                duration_ms: Some(42_000),
                duration: Some("42s".into()),
            })
        );
        assert!(pairing.suppressed.contains("end_1"));
        assert!(!pairing.calls.contains_key("end_1"));
    }

    #[test]
    fn unmatched_start_ongoing_call_stays_visible() {
        let starts = vec![RawCallStart {
            unique_id: "start_active".into(),
            timestamp_ms: 10_000,
            call_id: Some("call_live".into()),
        }];
        let ends = vec![];

        let pairing = pair_call_events(starts, ends);

        assert_eq!(
            pairing.calls.get("start_active"),
            Some(&CallSummary {
                ended: false,
                duration_ms: None,
                duration: None,
            })
        );
        assert!(pairing.suppressed.is_empty());
    }

    #[test]
    fn unmatched_end_standalone_ended_call_stays_visible() {
        let starts = vec![];
        let ends = vec![RawCallEnd {
            unique_id: "end_orphan".into(),
            timestamp_ms: 20_000,
            call_id: Some("call_unknown".into()),
        }];

        let pairing = pair_call_events(starts, ends);

        assert_eq!(
            pairing.calls.get("end_orphan"),
            Some(&CallSummary {
                ended: true,
                duration_ms: None,
                duration: None,
            })
        );
        assert!(!pairing.suppressed.contains("end_orphan"));
    }

    #[test]
    fn multiple_sequential_calls_pair_properly() {
        let starts = vec![
            RawCallStart {
                unique_id: "start_1".into(),
                timestamp_ms: 0,
                call_id: None,
            },
            RawCallStart {
                unique_id: "start_2".into(),
                timestamp_ms: 100_000,
                call_id: None,
            },
        ];
        let ends = vec![
            RawCallEnd {
                unique_id: "end_1".into(),
                timestamp_ms: 60_000,
                call_id: None,
            },
            RawCallEnd {
                unique_id: "end_2".into(),
                timestamp_ms: 352_000,
                call_id: None,
            },
        ];

        let pairing = pair_call_events(starts, ends);

        assert_eq!(
            pairing.calls.get("start_1"),
            Some(&CallSummary {
                ended: true,
                duration_ms: Some(60_000),
                duration: Some("1m 0s".into()),
            })
        );
        assert_eq!(
            pairing.calls.get("start_2"),
            Some(&CallSummary {
                ended: true,
                duration_ms: Some(252_000),
                duration: Some("4m 12s".into()),
            })
        );
        assert!(pairing.suppressed.contains("end_1"));
        assert!(pairing.suppressed.contains("end_2"));
    }

    #[test]
    fn pairing_by_call_id_takes_precedence_over_chronological_order() {
        let starts = vec![
            RawCallStart {
                unique_id: "start_A".into(),
                timestamp_ms: 10_000,
                call_id: Some("call_A".into()),
            },
            RawCallStart {
                unique_id: "start_B".into(),
                timestamp_ms: 20_000,
                call_id: Some("call_B".into()),
            },
        ];
        let ends = vec![
            RawCallEnd {
                unique_id: "end_B".into(),
                timestamp_ms: 80_000,
                call_id: Some("call_B".into()),
            },
            RawCallEnd {
                unique_id: "end_A".into(),
                timestamp_ms: 120_000,
                call_id: Some("call_A".into()),
            },
        ];

        let pairing = pair_call_events(starts, ends);

        assert_eq!(
            pairing.calls.get("start_A"),
            Some(&CallSummary {
                ended: true,
                duration_ms: Some(110_000),
                duration: Some("1m 50s".into()),
            })
        );
        assert_eq!(
            pairing.calls.get("start_B"),
            Some(&CallSummary {
                ended: true,
                duration_ms: Some(60_000),
                duration: Some("1m 0s".into()),
            })
        );
        assert!(pairing.suppressed.contains("end_A"));
        assert!(pairing.suppressed.contains("end_B"));
    }
}

/// How many rooms stay subscribed in sliding sync (the one in view and those opened just before).
const SUBSCRIBED_ROOMS: usize = 16;

/// The rooms to subscribe now that `room` is opened: it first, then the ones opened before it.
fn subscribed_with(sync: &Arc<matrix_sdk_ui::sync_service::SyncService>, room: &OwnedRoomId) -> Vec<OwnedRoomId> {
    static OPENED: std::sync::Mutex<Vec<(usize, OwnedRoomId)>> = std::sync::Mutex::new(Vec::new());
    let account = Arc::as_ptr(sync) as usize;
    let mut opened = OPENED.lock().unwrap_or_else(|e| e.into_inner());
    opened.retain(|(who, id)| !(*who == account && id == room));
    opened.push((account, room.clone()));
    let mut mine: Vec<usize> = opened
        .iter()
        .enumerate()
        .filter(|(_, (who, _))| *who == account)
        .map(|(i, _)| i)
        .collect();
    while mine.len() > SUBSCRIBED_ROOMS {
        opened.remove(mine.remove(0));
        for i in &mut mine {
            *i -= 1;
        }
    }
    opened.iter().rev().filter(|(who, _)| *who == account).map(|(_, id)| id.clone()).collect()
}

/// The edit rule, apart from the message: ours, and the SDK allows it or the
/// send is acknowledged and is a text-like kind.
fn edit_allowed(is_own: bool, sdk_can_edit: bool, has_event_id: bool, text_like: bool) -> bool {
    is_own && (sdk_can_edit || (has_event_id && text_like))
}

#[cfg(test)]
mod edit_rule_tests {
    use super::edit_allowed;

    #[test]
    fn only_our_own_messages_can_be_edited() {
        assert!(!edit_allowed(false, true, true, true));
        assert!(edit_allowed(true, true, false, false));
    }

    #[test]
    fn an_acknowledged_text_can_be_edited_before_the_sync_echo() {
        // The SDK has not caught up (#648): an event id and a text-like kind are enough.
        assert!(edit_allowed(true, false, true, true));
        // Still sending (a transaction id), or not text-like (an image): not yet.
        assert!(!edit_allowed(true, false, false, true));
        assert!(!edit_allowed(true, false, true, false));
    }
}
