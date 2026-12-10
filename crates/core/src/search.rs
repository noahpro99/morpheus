//! Searching messages: a local index the SDK keeps of every message this
//! device has loaded, decrypted ones included (so it works in encrypted
//! rooms, but finds only what the device has seen).

#[cfg(not(target_arch = "wasm32"))]
use futures_util::StreamExt;
#[cfg(not(target_arch = "wasm32"))]
use matrix_sdk::ruma::events::{
    AnySyncMessageLikeEvent, AnySyncTimelineEvent, SyncMessageLikeEvent,
};

use crate::{CoreFuture, OwnedRoomId, Session};

/// One search result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    pub event_id: String,
    /// The sender's full user ID (`@bob:localhost`).
    pub sender_id: String,
    pub sender_name: String,
    pub body: String,
    pub timestamp_ms: u64,
}

/// Whether `filter` (a `from:` value: a display name, `@localpart` or a full
/// MXID, without the quotes) names the sender. Case does not matter.
pub fn sender_matches(sender_id: &str, sender_name: &str, filter: &str) -> bool {
    let wanted = filter.trim().trim_start_matches('@').to_lowercase();
    if wanted.is_empty() {
        return false;
    }
    let id = sender_id.trim_start_matches('@').to_lowercase();
    let localpart = id.split(':').next().unwrap_or_default();
    id == wanted || localpart == wanted || sender_name.trim().to_lowercase() == wanted
}

impl SearchHit {
    /// Whether this hit's sender is named by one of the `from:` filters.
    pub fn matches_senders(&self, senders: &[String]) -> bool {
        senders.is_empty()
            || senders
                .iter()
                .any(|filter| sender_matches(&self.sender_id, &self.sender_name, filter))
    }
}

impl Session {
    /// Up to `limit` messages in a room matching the free `query` text and
    /// sent by any of `senders` (raw `from:` values: display names, localparts
    /// or MXIDs; empty means anyone). With no text, the senders' recent
    /// messages are listed instead.
    pub fn search_room(
        &self,
        room_id: OwnedRoomId,
        query: String,
        senders: Vec<String>,
        limit: usize,
    ) -> CoreFuture<Vec<SearchHit>> {
        let client = self.client.clone();
        self.core.run(async move {
            let room = client
                .get_room(&room_id)
                .ok_or_else(|| crate::Error::UnknownRoom(room_id.clone()))?;
            if query.trim().is_empty() {
                if senders.is_empty() {
                    return Ok(Vec::new());
                }
                return recent_from(&room, &senders, limit).await;
            }
            #[cfg(target_arch = "wasm32")]
            return server_search(&client, &room, query, &senders, limit).await;
            #[cfg(not(target_arch = "wasm32"))]
            local_search(&room, query, &senders, limit).await
        })
    }
}

/// The sender's name, from the room's members when known.
async fn sender_name(room: &matrix_sdk::Room, sender: &crate::OwnedUserId) -> String {
    match room.get_member_no_sync(sender).await {
        Ok(Some(member)) => member.name().to_owned(),
        _ => sender.localpart().to_owned(),
    }
}

/// The SDK's index of what this device has loaded.
#[cfg(not(target_arch = "wasm32"))]
async fn local_search(
    room: &matrix_sdk::Room,
    query: String,
    senders: &[String],
    limit: usize,
) -> crate::Result<Vec<SearchHit>> {
    let mut pages = Box::pin(room.search_messages_events(query));

    let mut hits = Vec::new();
    while hits.len() < limit {
        let Some(page) = pages.next().await else {
            break;
        };
        let page = page.map_err(|err| crate::Error::Other(format!("search: {err}")))?;
        for event in page {
            let Ok(AnySyncTimelineEvent::MessageLike(AnySyncMessageLikeEvent::RoomMessage(
                SyncMessageLikeEvent::Original(message),
            ))) = event.raw().deserialize()
            else {
                continue;
            };
            let sender_id = message.sender.to_string();
            let name = sender_name(room, &message.sender).await;
            if !senders.is_empty()
                && !senders
                    .iter()
                    .any(|filter| sender_matches(&sender_id, &name, filter))
            {
                continue;
            }
            hits.push(SearchHit {
                event_id: message.event_id.to_string(),
                sender_id,
                sender_name: name,
                body: message.content.body().to_owned(),
                timestamp_ms: u64::from(message.origin_server_ts.0),
            });
            if hits.len() >= limit {
                break;
            }
        }
    }
    Ok(hits)
}

/// The senders' most recent messages (`from:` with no text). The room's
/// messages are read newest first, so a person who just posted is found.
async fn recent_from(
    room: &matrix_sdk::Room,
    senders: &[String],
    limit: usize,
) -> crate::Result<Vec<SearchHit>> {
    use matrix_sdk::ruma::UInt;
    use matrix_sdk::room::MessagesOptions;

    let mut options = MessagesOptions::backward();
    options.limit = UInt::from(((limit.max(1) * 4).min(500)) as u32);
    let messages = room
        .messages(options)
        .await
        .map_err(|err| crate::Error::Other(format!("search: {err}")))?;
    let mut hits = Vec::new();
    for event in messages.chunk {
        let Ok(AnySyncTimelineEvent::MessageLike(AnySyncMessageLikeEvent::RoomMessage(
            SyncMessageLikeEvent::Original(message),
        ))) = event.raw().deserialize()
        else {
            continue;
        };
        let sender_id = message.sender.to_string();
        let name = sender_name(room, &message.sender).await;
        if !senders
            .iter()
            .any(|filter| sender_matches(&sender_id, &name, filter))
        {
            continue;
        }
        hits.push(SearchHit {
            event_id: message.event_id.to_string(),
            sender_id,
            sender_name: name,
            body: message.content.body().to_owned(),
            timestamp_ms: u64::from(message.origin_server_ts.0),
        });
        if hits.len() >= limit {
            break;
        }
    }
    Ok(hits)
}

/// A browser keeps no local index: the server searches (rooms it can read,
/// so not encrypted ones).
#[cfg(target_arch = "wasm32")]
async fn server_search(
    client: &matrix_sdk::Client,
    room: &matrix_sdk::Room,
    query: String,
    senders: &[String],
    limit: usize,
) -> crate::Result<Vec<SearchHit>> {
    use matrix_sdk::ruma::{
        api::client::{
            filter::RoomEventFilter,
            search::search_events::v3::{Categories, Criteria, Request},
        },
        events::{AnyMessageLikeEvent, AnyTimelineEvent, MessageLikeEvent},
    };
    let mut filter = RoomEventFilter::default();
    filter.rooms = Some(vec![room.room_id().to_owned()]);
    let mut criteria = Criteria::new(query);
    criteria.filter = filter;
    let mut categories = Categories::new();
    categories.room_events = Some(criteria);
    let response = client.send(Request::new(categories)).await?;
    let mut hits = Vec::new();
    for found in response.search_categories.room_events.results {
        let Some(Ok(AnyTimelineEvent::MessageLike(AnyMessageLikeEvent::RoomMessage(
            MessageLikeEvent::Original(message),
        )))) = found.result.map(|raw| raw.deserialize())
        else {
            continue;
        };
        let sender_id = message.sender.to_string();
        let name = sender_name(room, &message.sender).await;
        if !senders.is_empty()
            && !senders
                .iter()
                .any(|filter| sender_matches(&sender_id, &name, filter))
        {
            continue;
        }
        hits.push(SearchHit {
            event_id: message.event_id.to_string(),
            sender_id,
            sender_name: name,
            body: message.content.body().to_owned(),
            timestamp_ms: u64::from(message.origin_server_ts.0),
        });
        if hits.len() >= limit {
            break;
        }
    }
    Ok(hits)
}
