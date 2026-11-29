//! What the profile card shows about another user: rooms in common, your
//! private note, their role here, and reporting.

use matrix_sdk::ruma::{
    OwnedRoomId, OwnedUserId,
    api::client::reporting::report_user,
    events::{AnyGlobalAccountDataEventContent, GlobalAccountDataEventType},
    serde::Raw,
};
use serde_json::Value;

use crate::{CoreFuture, Error, MemberRole, Session};

const NOTES_TYPE: &str = "dev.morpheus.notes";
const NICKNAMES_TYPE: &str = "dev.morpheus.nicknames";
const FRIENDS_TYPE: &str = "dev.morpheus.friends";

impl Session {
    /// Joined rooms (not spaces) that both of you are in, by name.
    pub fn mutual_rooms(&self, user_id: OwnedUserId) -> CoreFuture<Vec<(OwnedRoomId, String)>> {
        let client = self.client.clone();
        self.core.run(async move {
            let mut out = Vec::new();
            for room in client.joined_rooms() {
                if room.is_space() {
                    continue;
                }
                if let Ok(Some(member)) = room.get_member_no_sync(&user_id).await
                    && member.membership()
                        == &matrix_sdk::ruma::events::room::member::MembershipState::Join
                {
                    let name = room
                        .cached_display_name()
                        .map(|n| n.to_string())
                        .unwrap_or_else(|| room.room_id().to_string());
                    out.push((room.room_id().to_owned(), name));
                }
            }
            out.sort_by_key(|entry| entry.1.to_lowercase());
            Ok(out)
        })
    }

    /// Spaces (servers and their sub-spaces) that both of you have joined.
    pub fn mutual_spaces(&self, user_id: OwnedUserId) -> CoreFuture<Vec<OwnedRoomId>> {
        let client = self.client.clone();
        self.core.run(async move {
            let mut out = Vec::new();
            for room in client.joined_rooms() {
                if !room.is_space() {
                    continue;
                }
                // Fetched when not here yet: in a big server this device holds
                // only the members of recent events.
                if let Ok(Some(member)) = room.get_member(&user_id).await
                    && matches!(
                        member.membership(),
                        matrix_sdk::ruma::events::room::member::MembershipState::Join
                            | matrix_sdk::ruma::events::room::member::MembershipState::Invite
                    )
                {
                    out.push(room.room_id().to_owned());
                }
            }
            Ok(out)
        })
    }

    /// The user's role in a room, if they are a member.
    pub fn member_role(
        &self,
        room_id: OwnedRoomId,
        user_id: OwnedUserId,
    ) -> CoreFuture<Option<MemberRole>> {
        let room = self.room(&room_id);
        self.core.run(async move {
            let member = room?.get_member_no_sync(&user_id).await?;
            Ok(member.map(|m| MemberRole::from_sdk(m.suggested_role_for_power_level())))
        })
    }

    /// A member's picture and name as the room has them (what the message senders show), if they are a member (#600).
    pub fn member_profile(&self, room_id: OwnedRoomId, user_id: OwnedUserId) -> CoreFuture<Option<(String, Option<crate::MediaRef>)>> {
        let room = self.room(&room_id);
        self.core.run(async move {
            let member = room?.get_member(&user_id).await?;
            Ok(member.map(|m| (m.name().to_owned(), m.avatar_url().map(|u| crate::MediaRef::from_mxc(u.to_owned())))))
        })
    }

    /// Your private note about a user (account data, synced across devices).
    pub fn note(&self, user_id: OwnedUserId) -> CoreFuture<String> {
        let client = self.client.clone();
        let dir = self.dir.clone();
        self.core.run(async move {
            let notes = read_notes(&client, &dir).await?;
            Ok(notes
                .get(user_id.as_str())
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned())
        })
    }

    pub fn set_note(&self, user_id: OwnedUserId, note: String) -> CoreFuture<()> {
        let client = self.client.clone();
        let dir = self.dir.clone();
        self.core.run(async move {
            let mut notes = read_notes(&client, &dir).await?;
            let note = note.trim();
            if note.is_empty() {
                notes.remove(user_id.as_str());
            } else {
                notes.insert(user_id.to_string(), Value::String(note.to_owned()));
            }
            crate::private_data::write_private(&client, &dir, NOTES_TYPE, &Value::Object(notes)).await
        })
    }

    /// Report a user to the homeserver admins (MSC4260). The SDK takes the unstable path on a server
    /// that does not list Matrix 1.14, and a server that has the report on its stable path (Synapse
    /// 1.12 has) answers that 404 M_UNRECOGNIZED: then the stable path is tried (#457).
    pub fn report_user(&self, user_id: OwnedUserId, reason: String) -> CoreFuture<()> {
        let client = self.client.clone();
        self.core.run(async move {
            let reason = reason.trim().to_owned();
            match client
                .send(report_user::v3::Request::new(user_id.clone(), reason.clone()))
                .await
            {
                Ok(_) => Ok(()),
                Err(err)
                    if err
                        .as_client_api_error()
                        .is_some_and(|e| e.status_code.as_u16() == 404) =>
                {
                    report_user_stable(&client, &user_id, &reason).await
                }
                Err(err) => Err(err.into()),
            }
        })
    }

    /// Whether you have blocked (ignored) this user.
    pub fn is_blocked(&self, user_id: OwnedUserId) -> CoreFuture<bool> {
        let client = self.client.clone();
        self.core
            .run(async move { Ok(crate::members::is_ignored(&client, &user_id).await) })
    }
}

async fn read_notes(
    client: &matrix_sdk::Client,
    dir: &std::path::Path,
) -> crate::Result<serde_json::Map<String, Value>> {
    read_private_map(client, dir, NOTES_TYPE).await
}

/// Account data of `kind`, from the server: the local copy only catches up
/// when sync delivers a change, so right after a write (or a restart before
/// the first sync) it is stale, and a read-modify-write would drop entries.
/// Offline, the local copy.
pub(crate) async fn read_account_data(
    client: &matrix_sdk::Client,
    kind: &str,
) -> crate::Result<Option<Raw<AnyGlobalAccountDataEventContent>>> {
    read_account_data_with(client, kind, false).await
}

/// [`read_account_data`], from the local store alone when `local` (nothing waits on the network: what a menu reads while it opens).
pub(crate) async fn read_account_data_with(
    client: &matrix_sdk::Client,
    kind: &str,
    local: bool,
) -> crate::Result<Option<Raw<AnyGlobalAccountDataEventContent>>> {
    let kind = GlobalAccountDataEventType::from(kind);
    if local {
        return Ok(client.account().account_data_raw(kind).await?);
    }
    match client.account().fetch_account_data(kind.clone()).await {
        Ok(raw) => Ok(raw),
        Err(err) => {
            tracing::debug!(%err, %kind, "account data from the local store");
            Ok(client.account().account_data_raw(kind).await?)
        }
    }
}

/// [`read_map`] for what is kept sealed (see `private_data`).
async fn read_private_map(
    client: &matrix_sdk::Client,
    dir: &std::path::Path,
    kind: &str,
) -> crate::Result<serde_json::Map<String, Value>> {
    Ok(crate::private_data::read_private(client, dir, kind)
        .await?
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default())
}

impl Session {
    /// [`Self::nicknames`] from the local store alone, no request.
    pub fn nicknames_cached(&self) -> CoreFuture<std::collections::HashMap<String, String>> {
        let (client, dir) = (self.client.clone(), self.dir.clone());
        self.core.run(async move {
            let value = crate::private_data::read_private_with(&client, &dir, NICKNAMES_TYPE, true).await?;
            Ok(value
                .and_then(|v| v.as_object().cloned())
                .unwrap_or_default()
                .into_iter()
                .filter_map(|(user, name)| Some((user, name.as_str()?.to_owned())))
                .collect())
        })
    }

    /// Your nicknames for people, by user id (account data, synced across
    /// your devices, seen by nobody else).
    pub fn nicknames(&self) -> CoreFuture<std::collections::HashMap<String, String>> {
        let client = self.client.clone();
        let dir = self.dir.clone();
        self.core.run(async move {
            Ok(read_private_map(&client, &dir, NICKNAMES_TYPE)
                .await?
                .into_iter()
                .filter_map(|(user, name)| Some((user, name.as_str()?.to_owned())))
                .collect())
        })
    }

    /// Set (or, empty, clear) your nickname for a user.
    pub fn set_nickname(&self, user_id: OwnedUserId, nickname: String) -> CoreFuture<()> {
        let client = self.client.clone();
        let dir = self.dir.clone();
        self.core.run(async move {
            let mut names = read_private_map(&client, &dir, NICKNAMES_TYPE).await?;
            let nickname = nickname.trim();
            if nickname.is_empty() {
                names.remove(user_id.as_str());
            } else {
                names.insert(user_id.to_string(), Value::String(nickname.to_owned()));
            }
            crate::private_data::write_private(&client, &dir, NICKNAMES_TYPE, &Value::Object(names)).await
        })
    }
}

impl Session {
    /// Your friends (a private list in account data; Matrix has no
    /// friendship of its own), in the order you added them.
    pub fn friends(&self) -> CoreFuture<Vec<OwnedUserId>> {
        let (client, dir) = (self.client.clone(), self.dir.clone());
        self.core
            .run(async move { read_friends(&client, &dir).await })
    }

    /// Who someone typed means (New Message): a bare
    /// username is someone on this account's server; `name:server` or a full
    /// Matrix ID anyone. Errors when the server knows no such person.
    pub fn find_user(&self, typed: String) -> CoreFuture<OwnedUserId> {
        let client = self.client.clone();
        self.core.run(async move {
            let typed = typed.trim().trim_start_matches('@');
            if typed.is_empty() {
                return Err(Error::Other("Type a username or a Matrix ID.".into()));
            }
            let full = if typed.contains(':') {
                format!("@{typed}")
            } else {
                let server = client.user_id().map(|me| me.server_name().to_owned());
                match server {
                    Some(server) => format!("@{typed}:{server}"),
                    None => return Err(Error::NoSession),
                }
            };
            let not_found = || Error::Other(format!("No one is called {full}."));
            let user_id = OwnedUserId::try_from(full.to_lowercase()).map_err(|_| not_found())?;
            match client.account().fetch_user_profile_of(&user_id).await {
                Ok(_) => Ok(user_id),
                Err(err)
                    if err
                        .as_client_api_error()
                        .is_some_and(|e| e.status_code.as_u16() == 404) =>
                {
                    Err(not_found())
                }
                Err(err) => Err(err.into()),
            }
        })
    }

    /// Add (`true`) or remove a friend.
    pub fn set_friend(&self, user_id: OwnedUserId, friend: bool) -> CoreFuture<()> {
        let client = self.client.clone();
        let dir = self.dir.clone();
        self.core.run(async move {
            let mut friends = read_friends(&client, &dir).await?;
            friends.retain(|id| *id != user_id);
            if friend {
                friends.push(user_id);
            }
            let list: Vec<Value> = friends
                .iter()
                .map(|id| Value::String(id.to_string()))
                .collect();
            crate::private_data::write_private(
                &client,
                &dir,
                FRIENDS_TYPE,
                &serde_json::json!({ "users": list }),
            )
            .await
        })
    }
}

async fn read_friends(
    client: &matrix_sdk::Client,
    dir: &std::path::Path,
) -> crate::Result<Vec<OwnedUserId>> {
    let value = crate::private_data::read_private(client, dir, FRIENDS_TYPE).await?;
    Ok(value
        .and_then(|value| value.get("users")?.as_array().cloned())
        .unwrap_or_default()
        .iter()
        .filter_map(|id| id.as_str()?.parse().ok())
        .collect())
}

/// Private marks kept in account data (synced across your devices, seen by
/// nobody else), each a map from a room or user ID to a time in
/// milliseconds since the epoch.
pub mod marks {
    /// DMs pinned to the top of the list, when pinned.
    pub const PINNED: &str = "dev.morpheus.pinned";
    /// DMs closed (hidden from the list until a new message), when closed.
    pub const CLOSED: &str = "dev.morpheus.closed";
    /// People ignored: their messages folded away and silent, when ignored.
    pub const IGNORED: &str = "dev.morpheus.ignored";
    /// Rooms muted for a while: when the mute ends (0: until unmuted).
    pub const MUTED_UNTIL: &str = "dev.morpheus.muted_until";
}

impl Session {
    /// One of the [`marks`] maps.
    pub fn marks(&self, kind: &'static str) -> CoreFuture<std::collections::HashMap<String, i64>> {
        let (client, dir) = (self.client.clone(), self.dir.clone());
        self.core.run(async move {
            Ok(read_private_map(&client, &dir, kind)
                .await?
                .into_iter()
                .filter_map(|(key, at)| Some((key, at.as_i64()?)))
                .collect())
        })
    }

    /// [`Self::marks`] from what sync keeps in the local store: no request (the channel list reads it on every update).
    pub fn marks_cached(&self, kind: &'static str) -> CoreFuture<std::collections::HashMap<String, i64>> {
        let (client, dir) = (self.client.clone(), self.dir.clone());
        self.core.run(async move {
            let value = crate::private_data::read_private_with(&client, &dir, kind, true).await?;
            Ok(value
                .and_then(|v| v.as_object().cloned())
                .unwrap_or_default()
                .into_iter()
                .filter_map(|(key, at)| Some((key, at.as_i64()?)))
                .collect())
        })
    }

    /// Set (`Some`) or clear one entry of a [`marks`] map.
    pub fn set_mark(&self, kind: &'static str, key: String, at: Option<i64>) -> CoreFuture<()> {
        let (client, dir) = (self.client.clone(), self.dir.clone());
        self.core.run(async move {
            let mut map = read_private_map(&client, &dir, kind).await?;
            match at {
                Some(at) => map.insert(key, Value::from(at)),
                None => map.remove(&key),
            };
            crate::private_data::write_private(&client, &dir, kind, &Value::Object(map)).await
        })
    }

    /// Add a room to your favorites (`m.favourite`), or take it out.
    pub fn set_favorite(&self, room_id: crate::OwnedRoomId, favorite: bool) -> CoreFuture<()> {
        let client = self.client.clone();
        self.core.run(async move {
            let room = client
                .get_room(&room_id)
                .ok_or_else(|| Error::UnknownRoom(room_id.clone()))?;
            room.set_is_favourite(favorite, None).await?;
            Ok(())
        })
    }
}

/// `POST /_matrix/client/v3/users/{id}/report` with the reason, whatever versions the server lists.
async fn report_user_stable(
    client: &matrix_sdk::Client,
    user_id: &OwnedUserId,
    reason: &str,
) -> Result<(), Error> {
    let base = client.homeserver();
    let mut url = base.clone();
    url.path_segments_mut()
        .map_err(|()| Error::Other("the homeserver address cannot take a path".into()))?
        .pop_if_empty()
        .extend(["_matrix", "client", "v3", "users", user_id.as_str(), "report"]);
    let mut request = client
        .http_client()
        .post(url)
        .header("content-type", "application/json")
        .body(serde_json::json!({ "reason": reason }).to_string());
    if let Some(token) = client.access_token() {
        request = request.bearer_auth(token);
    }
    let response = request.send().await.map_err(|e| Error::Other(e.to_string()))?;
    if response.status().is_success() {
        return Ok(());
    }
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    Err(Error::Other(format!("{status}: {body}")))
}

impl Session {
    /// [`Session::friends`] from what this device already holds: nothing waits on the network (a menu that opens now needs it).
    pub fn friends_known(&self) -> CoreFuture<Vec<OwnedUserId>> {
        let (client, dir) = (self.client.clone(), self.dir.clone());
        self.core.run(async move {
            let value = crate::private_data::read_private_with(&client, &dir, FRIENDS_TYPE, true).await?;
            Ok(value
                .and_then(|value| value.get("users")?.as_array().cloned())
                .unwrap_or_default()
                .iter()
                .filter_map(|id| id.as_str()?.parse().ok())
                .collect())
        })
    }

    /// [`Session::mutual_spaces`] from this device's stores alone: a space whose member list lacks them here is left out (the full answer is
    /// [`Session::mutual_spaces`]).
    pub fn mutual_spaces_known(&self, user_id: OwnedUserId) -> CoreFuture<Vec<OwnedRoomId>> {
        let client = self.client.clone();
        self.core.run(async move {
            let mut out = Vec::new();
            for room in client.joined_rooms() {
                if !room.is_space() {
                    continue;
                }
                if let Ok(Some(member)) = room.get_member_no_sync(&user_id).await
                    && matches!(
                        member.membership(),
                        matrix_sdk::ruma::events::room::member::MembershipState::Join
                            | matrix_sdk::ruma::events::room::member::MembershipState::Invite
                    )
                {
                    out.push(room.room_id().to_owned());
                }
            }
            Ok(out)
        })
    }
}
