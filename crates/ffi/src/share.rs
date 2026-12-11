//! The phone as a share target: where shared content can be sent. The ranking
//! is view-model's (`share::rank`, on the palette's fuzzy match), as on desktop.

use std::sync::Arc;

use morpheus_core::OwnedRoomId;
use morpheus_view_model::{
    friends::{self, PersonCandidate},
    share::{rank, summary, Candidate, Outcome},
};

use crate::{
    switcher::{SwitcherHit, SwitcherKind},
    FfiError, MediaHandle, Morpheus,
};

/// One file of a share: uploaded to each chat it goes to (#858).
#[derive(uniffi::Record)]
pub struct ShareAttachment {
    pub name: String,
    pub mime: String,
    pub bytes: Vec<u8>,
}

/// How one chat's part of a send to several went (#858): its name, and why it did not get it.
#[derive(uniffi::Record)]
pub struct ShareOutcome {
    pub name: String,
    pub error: Option<String>,
}

/// What the end of a send to several says (#858): every chat got it, or which ones did not.
#[uniffi::export]
pub fn share_summary(outcomes: Vec<ShareOutcome>) -> String {
    let outcomes: Vec<Outcome> = outcomes.into_iter().map(|o| Outcome { name: o.name, error: o.error }).collect();
    summary(&outcomes)
}

/// One place to send a share to.
#[derive(uniffi::Record)]
pub struct ShareTarget {
    pub id: String,
    pub name: String,
    /// The server a channel is in; none for a DM or a room outside any server.
    pub server: Option<String>,
    pub is_dm: bool,
    pub avatar: Option<Arc<MediaHandle>>,
    pub avatar_key: Option<String>,
}

#[uniffi::export]
impl Morpheus {
    /// The rooms, channels and DMs to offer for what is typed, best first; with nothing typed the recent
    /// conversations, the most recent first (the room list is in recency order). Servers, voice channels and invites are not places to send to.
    pub fn share_targets(&self, query: String) -> Vec<ShareTarget> {
        let Ok(session) = self.session() else { return Vec::new() };
        let rooms = self.rooms_now.lock().map(|r| r.clone()).unwrap_or_default();
        let sendable: Vec<&morpheus_core::RoomSummary> = rooms.iter().filter(|r| !r.is_space && !r.invited && !r.is_voice).collect();
        let place = |room: &morpheus_core::RoomSummary| -> Option<String> {
            room.parent_spaces
                .iter()
                .chain(rooms.iter().filter(|s| s.is_space && s.space_children.contains(&room.id)).map(|s| &s.id))
                .find_map(|id| rooms.iter().find(|s| &s.id == id && s.is_space))
                .map(|s| s.name.clone())
        };
        let candidates: Vec<Candidate> = sendable
            .iter()
            .map(|r| Candidate { name: r.name.clone(), place: place(r).unwrap_or_default() })
            .collect();
        rank(&candidates, &query)
            .into_iter()
            .map(|i| {
                let room = sendable[i];
                ShareTarget {
                    id: room.id.to_string(),
                    name: room.name.clone(),
                    server: if room.is_dm { None } else { place(room) },
                    is_dm: room.is_dm,
                    avatar: room.avatar.clone().map(|m| MediaHandle::new(m, &session)),
                    avatar_key: room.avatar.as_ref().map(|m| m.key().to_owned()),
                }
            })
            .collect()
    }

    /// Share-picker hits (#803): friends first, then DM contacts (deduplicated),
    /// ordered by recent DM activity then name, followed by matching channels.
    pub async fn share_search(&self, query: String) -> Vec<SwitcherHit> {
        let Ok(session) = self.session() else { return Vec::new() };
        let rooms = self.rooms_now.lock().map(|r| r.clone()).unwrap_or_default();
        let nicknames = self.nicks.snapshot();
        let dm_contacts = friends::dm_contacts_from_rooms(&rooms, &nicknames);

        let friend_ids = session.friends().await.unwrap_or_default();
        let mut friend_candidates = Vec::with_capacity(friend_ids.len());
        let mut friend_avatars = std::collections::HashMap::new();
        for user in friend_ids {
            let key = user.to_string();
            let dm_room = rooms
                .iter()
                .filter(|r| r.is_dm && !r.invited && r.dm_user.as_ref() == Some(&user))
                .max_by_key(|r| r.latest_ms);
            let profile = if dm_room.is_none() {
                session.profile(user.clone()).await.ok()
            } else {
                None
            };
            let name = if let Some(r) = dm_room {
                morpheus_view_model::nicknames::shown_name(&nicknames, &key, &r.name)
            } else {
                friends::friend_row(
                    &nicknames,
                    &key,
                    profile.as_ref().map(|p| (p.name.as_str(), p.status.as_deref())),
                )
                .name
            };
            if let Some(m) = profile.and_then(|p| p.avatar) {
                friend_avatars.insert(key.clone(), m);
            }
            friend_candidates.push(PersonCandidate {
                user_id: key,
                name,
                last_activity_ms: dm_room.map_or(0, |r| r.latest_ms),
            });
        }

        let ranked_people = friends::people_suggestions(&friend_candidates, &dm_contacts, &[], &query);
        let mut hits: Vec<SwitcherHit> = ranked_people
            .into_iter()
            .map(|person| {
                let dm_room = rooms
                    .iter()
                    .filter(|r| {
                        r.is_dm
                            && !r.invited
                            && r.dm_user.as_ref().map(|u| u.as_str()) == Some(person.user_id.as_str())
                    })
                    .max_by_key(|r| r.latest_ms);
                let media = dm_room
                    .and_then(|r| r.avatar.clone())
                    .or_else(|| friend_avatars.remove(&person.user_id));
                SwitcherHit {
                    kind: SwitcherKind::Dm,
                    id: dm_room.map_or_else(|| person.user_id.clone(), |r| r.id.to_string()),
                    label: person.name,
                    detail: morpheus_view_model::i18n::t("Direct message"),
                    icon: String::new(),
                    page: String::new(),
                    anchor: String::new(),
                    avatar_key: media.as_ref().map(|m| m.key().to_owned()),
                    avatar: media.map(|m| MediaHandle::new(m, &session)),
                }
            })
            .collect();

        // The channels (not the DMs: those are people above), ranked and
        // narrowed by the same place search the share picker always used.
        for target in self.share_targets(query) {
            if target.is_dm {
                continue;
            }
            hits.push(SwitcherHit {
                kind: SwitcherKind::Channel,
                id: target.id,
                label: target.name,
                detail: target.server.unwrap_or_else(|| morpheus_view_model::i18n::t("Rooms")),
                icon: String::new(),
                page: String::new(),
                anchor: String::new(),
                avatar_key: target.avatar_key,
                avatar: target.avatar,
            });
        }
        hits
    }

    /// Send what was shared to one chat (#858): the text (when it is not blank), then each file
    /// uploaded for that chat. A send to several calls this once per chat, so one chat failing
    /// leaves the others alone.
    pub async fn share_send(&self, room_id: String, text: Option<String>, files: Vec<ShareAttachment>) -> Result<(), FfiError> {
        let session = self.session()?;
        let room = OwnedRoomId::try_from(room_id.as_str()).map_err(|_| FfiError::Failed {
            reason: format!("{room_id} is not a room id"),
        })?;
        let opened = session.timeline(room).await?;
        if let Some(text) = text.filter(|t| !t.trim().is_empty()) {
            opened.handle.send_text(text).await?;
        }
        for file in files {
            opened.handle.send_attachment_bytes(file.name, file.mime, file.bytes).await?;
        }
        Ok(())
    }
}
