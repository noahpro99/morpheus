//! Per-message actions that live on the room rather than the timeline:
//! pinning, reporting, forwarding, and the unread flag.

use matrix_sdk::ruma::events::room::message::{MessageType, RoomMessageEventContent};
use matrix_sdk::ruma::{OwnedEventId, OwnedUserId};
use serde_json::Value;

use crate::{CoreFuture, Error, MediaRef, OwnedRoomId, Session};

/// A pinned message, rendered from the stored event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinnedMessage {
    pub event_id: OwnedEventId,
    /// None when the event could not be fetched: its sender is not known.
    pub sender: Option<OwnedUserId>,
    /// Plain body, or a short description for non-text events.
    pub body: String,
    /// When it was sent (`origin_server_ts`), for the row's time; none when the event could not be fetched.
    pub timestamp_ms: Option<u64>,
    /// The picture of an image message, for the row's thumbnail (#891).
    pub image: Option<MediaRef>,
}

impl Session {
    pub(crate) fn room(&self, room_id: &OwnedRoomId) -> crate::Result<matrix_sdk::Room> {
        self.client
            .get_room(room_id)
            .ok_or_else(|| Error::UnknownRoom(room_id.clone()))
    }

    /// Event IDs pinned in a room, in pin order.
    pub fn pinned_event_ids(&self, room_id: OwnedRoomId) -> CoreFuture<Vec<OwnedEventId>> {
        let room = self.room(&room_id);
        self.core
            .run(async move { Ok(room?.pinned_event_ids().unwrap_or_default()) })
    }

    /// Pinned messages with their text, newest pin last.
    pub fn pinned_messages(&self, room_id: OwnedRoomId) -> CoreFuture<Vec<PinnedMessage>> {
        let room = self.room(&room_id);
        self.core.run(async move {
            let room = room?;
            let mut out = Vec::new();
            for event_id in room.pinned_event_ids().unwrap_or_default() {
                // A pin that cannot be fetched (not loaded, not visible to
                // us) still shows, so it can be unpinned and the list always
                // matches the room's pins.
                let json = match room.event(&event_id, None).await {
                    Ok(event) => event.raw().deserialize_as::<Value>().ok(),
                    Err(_) => None,
                };
                let Some(json) = json else {
                    out.push(PinnedMessage {
                        event_id,
                        sender: None,
                        body: "(message not available)".into(),
                        timestamp_ms: None,
                        image: None,
                    });
                    continue;
                };
                let sender = json
                    .get("sender")
                    .and_then(Value::as_str)
                    .and_then(|s| s.parse().ok());
                let timestamp_ms = json.get("origin_server_ts").and_then(Value::as_u64);
                let content = json.get("content").cloned().unwrap_or(Value::Null);
                let body = content
                    .get("body")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| {
                        json.get("type")
                            .and_then(Value::as_str)
                            .map(|t| format!("({t})"))
                            .unwrap_or_else(|| "(event)".into())
                    });
                // An image's own picture (plain or encrypted), for the pinned row's thumbnail.
                let image = serde_json::from_value::<RoomMessageEventContent>(content)
                    .ok()
                    .and_then(|message| match message.msgtype {
                        MessageType::Image(image) => {
                            Some(MediaRef::from_source(image.source.clone()))
                        }
                        _ => None,
                    });
                out.push(PinnedMessage {
                    event_id,
                    sender,
                    body,
                    timestamp_ms,
                    image,
                });
            }
            Ok(out)
        })
    }

    pub fn pin(
        &self,
        room_id: OwnedRoomId,
        event_id: OwnedEventId,
        pinned: bool,
    ) -> CoreFuture<()> {
        let room = self.room(&room_id);
        self.core.run(async move {
            let room = room?;
            if pinned {
                room.pin_event(&event_id).await?;
            } else {
                room.unpin_event(&event_id).await?;
            }
            // The pinned list is room state and only updates locally on the
            // next sync; wait for it so callers can refetch right away.
            let deadline = crate::rt::Instant::now() + std::time::Duration::from_secs(8);
            while crate::rt::Instant::now() < deadline {
                let now = room
                    .pinned_event_ids()
                    .unwrap_or_default()
                    .contains(&event_id);
                if now == pinned {
                    break;
                }
                crate::rt::sleep(std::time::Duration::from_millis(100)).await;
            }
            Ok(())
        })
    }

    /// Report a message to the homeserver admins.
    pub fn report(
        &self,
        room_id: OwnedRoomId,
        event_id: OwnedEventId,
        reason: String,
    ) -> CoreFuture<()> {
        let room = self.room(&room_id);
        self.core.run(async move {
            let reason = reason.trim().to_owned();
            room?
                .report_content(event_id, (!reason.is_empty()).then_some(reason))
                .await?;
            Ok(())
        })
    }

    /// Flag a room as unread (or clear the flag) via `m.marked_unread`.
    pub fn mark_unread(&self, room_id: OwnedRoomId, unread: bool) -> CoreFuture<()> {
        let room = self.room(&room_id);
        if let Ok(mut marked) = marked_at().lock() {
            if unread {
                marked.insert(room_id.clone(), crate::rt::Instant::now());
            } else {
                marked.remove(&room_id);
            }
        }
        self.core.run(async move {
            room?.set_unread_flag(unread).await?;
            Ok(())
        })
    }

    /// Opening a room reads it (#595), whether or not its timeline has come: send the read and fully-read receipts for the newest event the
    /// room list already knows, as it is now (never a later one: what comes in after is read as it is seen). Does nothing for a room with
    /// nothing unread and no flag (a receipt must not go back past a newer one) or with no known event — but a room whose newest event is
    /// the person's own is still read when messages before it are unread (#929). The flag a person set (marked unread) goes as it does for
    /// any receipt: the SDK clears it.
    pub fn read_known(&self, room_id: OwnedRoomId) -> CoreFuture<bool> {
        let room = self.room(&room_id);
        self.core.run(async move {
            use matrix_sdk::ruma::{api::client::receipt::create_receipt::v3::ReceiptType, events::receipt::ReceiptThread};
            let room = room?;
            let started = crate::rt::Instant::now();
            let latest = room.latest_event();
            // What opening the room has to read, as the list knows it: someone else's messages or mentions, or a flag
            // the person left on the room (#929).
            let unread = room.is_marked_unread() || room.num_unread_messages() > 0 || room.num_unread_mentions() > 0;
            let Some(event_id) = latest.event_id() else {
                // The SDK has not worked out a latest event for this room (it does so only for rooms it listens to): what it does know is that
                // something is unread. A timeline of its own, never shown, finds the newest event and marks it.
                if !unread {
                    return Ok(false);
                }
                // What was unread when the room was opened: a message that comes in while the timeline is made was not seen by anyone, so if the
                // count moved, nothing is marked (left unread, not read unseen); the screen's own receipt reads what it shows.
                use matrix_sdk_ui::timeline::RoomExt as _;
                let (messages, mentions) = (room.num_unread_messages(), room.num_unread_mentions());
                let timeline = room.timeline().await?;
                if room.num_unread_messages() != messages || room.num_unread_mentions() != mentions {
                    return Ok(false);
                }
                let sent = timeline.mark_as_read(ReceiptType::Read).await?;
                timeline.mark_as_read(ReceiptType::FullyRead).await.ok();
                let flagged = room.is_marked_unread();
                if flagged {
                    room.set_unread_flag(false).await?;
                }
                keep_marked_unread(&room, started).await;
                return Ok(sent || flagged);
            };
            // My own message is read by me — but a room it leads may still have someone else's messages before it
            // unread (sent from another device): opening the room reads them (#929). With nothing unread before
            // it, there is nothing to send.
            if !unread
                && let matrix_sdk::latest_events::LatestEventValue::Remote(event) = &latest
                && let Ok(Some(sender)) = event.raw().get_field::<matrix_sdk::ruma::OwnedUserId>("sender")
                && room.client().user_id() == Some(&sender)
            {
                return Ok(false);
            }
            // A receipt must not go back: nothing is sent when nothing is unread and mine is already on that event,
            // or newer than it.
            if !unread
                && let Some(me) = room.client().user_id()
                && let Ok(Some((seen, receipt))) = room.load_user_receipt(matrix_sdk::ruma::events::receipt::ReceiptType::Read, &ReceiptThread::Unthreaded, me).await
                && (seen == event_id || receipt.ts.zip(latest.timestamp()).is_some_and(|(read_at, sent_at)| read_at >= sent_at))
            {
                return Ok(false);
            }
            room.send_single_receipt(ReceiptType::Read, ReceiptThread::Unthreaded, event_id.clone()).await?;
            room.send_single_receipt(ReceiptType::FullyRead, ReceiptThread::Unthreaded, event_id).await?;
            keep_marked_unread(&room, started).await;
            Ok(true)
        })
    }

    /// Send a copy of a message to another room: the same content, minus any
    /// reply or thread relation.
    pub fn forward(
        &self,
        from: OwnedRoomId,
        event_id: OwnedEventId,
        to: OwnedRoomId,
    ) -> CoreFuture<()> {
        let source = self.room(&from);
        let target = self.room(&to);
        self.core.run(async move {
            let event = source?.event(&event_id, None).await?;
            let json = event.raw().deserialize_as::<Value>()?;
            let event_type = json
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("m.room.message")
                .to_owned();
            let mut content = json.get("content").cloned().unwrap_or(Value::Null);
            if let Some(map) = content.as_object_mut() {
                map.remove("m.relates_to");
            }
            if event_type != "m.room.message" || content.get("msgtype").is_none() {
                return Err(Error::NotForwardable);
            }
            target?.send_raw(&event_type, content).await?;
            Ok(())
        })
    }
}

/// When the user last marked each room unread (this process).
fn marked_at()
-> &'static std::sync::Mutex<std::collections::HashMap<OwnedRoomId, crate::rt::Instant>> {
    static MARKED: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<OwnedRoomId, crate::rt::Instant>>,
    > = std::sync::OnceLock::new();
    MARKED.get_or_init(Default::default)
}

/// The SDK clears a room's unread flag after any receipt it sends. One that
/// was already on its way when the user marked the room unread (say, for the
/// message they had just sent) must not undo that: put the flag back.
pub(crate) async fn keep_marked_unread(
    room: &matrix_sdk::Room,
    receipt_started: crate::rt::Instant,
) {
    let marked = marked_at()
        .lock()
        .ok()
        .and_then(|marked| marked.get(room.room_id()).copied());
    if marked.is_some_and(|at| at > receipt_started)
        && let Err(err) = room.set_unread_flag(true).await
    {
        tracing::debug!(%err, "restoring the unread flag");
    }
}
