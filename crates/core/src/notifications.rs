//! Desktop-notification-worthy messages for the current session.
//!
//! A sync event handler sees every `m.room.message` the homeserver sends for
//! a joined room, whichever room is open, with no per-room timeline. Push
//! rules decide whether it notifies and whether it is a highlight (mention),
//! through the room's [`matrix_sdk::room::PushContext`]. Events older than
//! the subscription are dropped: the first sync replays each room's latest
//! message, which is history, not news.

use matrix_sdk::{
    Room, RoomState,
    event_handler::RawEvent,
    ruma::{
        MilliSecondsSinceUnixEpoch,
        events::room::message::{MessageType, OriginalSyncRoomMessageEvent},
        push::Action,
        serde::Raw,
    },
};
use tokio::sync::mpsc;
use tracing::debug;

use crate::{CoreFuture, MediaRef, OwnedRoomId, Session};

/// A new, notification-worthy message from someone other than the current user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    /// The message, so a push for it (which carries ids only) can be matched.
    pub event_id: String,
    pub room_id: OwnedRoomId,
    pub room_name: String,
    pub sender_name: String,
    pub body_summary: String,
    /// Whether the user's push rules flagged this as a highlight (mention).
    pub is_mention: bool,
    /// The sender's picture, for the notification's icon.
    pub sender_avatar: Option<MediaRef>,
    /// The photo, when the message is one.
    pub image: Option<MediaRef>,
    /// Just two people in the room (a DM or not): it notifies like a DM,
    /// by the sender's name alone.
    pub is_dm: bool,
}

/// A live stream of [`Notification`]s across every joined room.
pub struct NotificationUpdates {
    rx: mpsc::UnboundedReceiver<Notification>,
}

impl NotificationUpdates {
    /// Next notification, or `None` once the session is gone.
    pub async fn next(&mut self) -> Option<Notification> {
        self.rx.recv().await
    }
}

impl Session {
    /// Subscribe to notification-worthy messages across all joined rooms.
    pub fn notifications(&self) -> CoreFuture<NotificationUpdates> {
        self.notifications_since(None)
    }

    /// As [`Session::notifications`], but a message sent after `since_ms` (milliseconds since the epoch) is news even when it was sent before this
    /// call: a background refresh on a phone that was asleep reports what came in meanwhile.
    pub fn notifications_since(&self, since_ms: Option<u64>) -> CoreFuture<NotificationUpdates> {
        let client = self.client.clone();
        let own_user = self.user_id();

        self.core.run(async move {
            let (tx, rx) = mpsc::unbounded_channel();
            // Anything sent before the app started listening (while it was
            // closed, or in the first sync backlog) is history, however
            // recently: no grace period, or a message sent seconds before
            // sign-in chimed at launch.
            let cutoff = since_ms
                .map(matrix_sdk::ruma::UInt::new_saturating)
                .unwrap_or_else(|| MilliSecondsSinceUnixEpoch::now().0);

            // The handler is dropped with the client; a dropped consumer just
            // makes sends fail, which is fine.
            client.add_event_handler(
                move |event: OriginalSyncRoomMessageEvent, room: Room, raw: RawEvent| {
                    let tx = tx.clone();
                    let own_user = own_user.clone();
                    async move {
                        if room.state() != RoomState::Joined
                            || own_user.as_deref() == Some(event.sender.as_ref())
                            || event.origin_server_ts.0 < cutoff
                        {
                            return;
                        }
                        // Someone you ignore makes no sound.
                        if ignored(&room.client(), &event.sender).await {
                            return;
                        }
                        let Some(notification) = notification_for(&room, &event, &raw).await else {
                            return;
                        };
                        if tx.send(notification).is_err() {
                            debug!(room_id = %room.room_id(), "notification consumer dropped");
                        }
                    }
                },
            );

            Ok(NotificationUpdates { rx })
        })
    }
}

/// Build a [`Notification`] for a message, or `None` when push rules say it
/// should not notify.
async fn notification_for(
    room: &Room,
    event: &OriginalSyncRoomMessageEvent,
    raw: &RawEvent,
) -> Option<Notification> {
    let context = match room.push_context().await {
        Ok(Some(context)) => context,
        Ok(None) => {
            debug!(room_id = %room.room_id(), "no push context yet");
            return None;
        }
        Err(err) => {
            debug!(room_id = %room.room_id(), %err, "push context failed");
            return None;
        }
    };
    let raw: Raw<OriginalSyncRoomMessageEvent> = Raw::from_json(raw.0.clone());
    let actions = context.for_event(&raw).await;
    if !actions.iter().any(Action::should_notify) {
        return None;
    }
    let is_mention = actions.iter().any(Action::is_highlight);

    let (sender_name, sender_avatar) = match room.get_member_no_sync(&event.sender).await {
        Ok(Some(member)) => (
            member.name().to_owned(),
            member
                .avatar_url()
                .map(|uri| MediaRef::from_mxc(uri.to_owned())),
        ),
        _ => (event.sender.localpart().to_owned(), None),
    };
    let image = match &event.content.msgtype {
        MessageType::Image(image) => Some(MediaRef::from_source(image.source.clone())),
        _ => None,
    };
    let room_name = room
        .cached_display_name()
        .map(|n| n.to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| room.room_id().to_string());

    Some(Notification {
        event_id: event.event_id.to_string(),
        room_id: room.room_id().to_owned(),
        room_name,
        sender_name,
        body_summary: summarize(&event.content.msgtype),
        is_mention,
        sender_avatar,
        image,
        is_dm: room.joined_members_count() <= 2,
    })
}

/// A one-line preview of a message.
fn summarize(msgtype: &MessageType) -> String {
    match msgtype {
        MessageType::Text(text) => text.body.clone(),
        MessageType::Notice(notice) => notice.body.clone(),
        MessageType::Emote(emote) => emote.body.clone(),
        MessageType::Image(image) => format!("🖼 {}", image.body),
        MessageType::File(file) => format!("📎 {}", file.body),
        other => format!("sent a {}", other.msgtype()),
    }
}

/// Whether you ignore `sender` (the [`crate::marks::IGNORED`] map, as this
/// device last synced it).
async fn ignored(client: &matrix_sdk::Client, sender: &matrix_sdk::ruma::UserId) -> bool {
    use matrix_sdk::ruma::events::GlobalAccountDataEventType;
    let kind = GlobalAccountDataEventType::from(crate::marks::IGNORED);
    client
        .account()
        .account_data_raw(kind)
        .await
        .ok()
        .flatten()
        .and_then(|raw| raw.deserialize_as::<serde_json::Value>().ok())
        .is_some_and(|map| map.get(sender.as_str()).is_some())
}
