use matrix_sdk::{
    RoomMemberships,
    room::RoomMemberRole,
    ruma::{
        Int,
        events::{
            StateEventType,
            ignored_user_list::IgnoredUserListEventContent,
            room::{member::MembershipState, power_levels::UserPowerLevel},
        },
    },
};

use crate::{CoreFuture, Error, MediaRef, OwnedRoomId, OwnedUserId, Session};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub user_id: OwnedUserId,
    pub name: String,
    pub avatar: Option<MediaRef>,
    pub role: MemberRole,
    /// Raw power level, for "can I act on this person" checks.
    pub power_level: i64,
    /// Whether the signed-in user has blocked (ignored) this member.
    pub is_ignored: bool,
}

/// Coarse role buckets, in display order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MemberRole {
    Admin,
    Moderator,
    Member,
}

impl MemberRole {
    pub fn label(self) -> &'static str {
        match self {
            Self::Admin => "Admins",
            Self::Moderator => "Moderators",
            Self::Member => "Members",
        }
    }

    /// The power level that grants this role in a default room.
    pub fn power_level(self) -> i64 {
        match self {
            Self::Admin => 100,
            Self::Moderator => 50,
            Self::Member => 0,
        }
    }

    pub(crate) fn from_sdk(role: RoomMemberRole) -> Self {
        match role {
            RoomMemberRole::Creator | RoomMemberRole::Administrator => Self::Admin,
            RoomMemberRole::Moderator => Self::Moderator,
            _ => Self::Member,
        }
    }
}

/// What the signed-in user may do to other members of a room.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MemberPermissions {
    pub power_level: i64,
    pub can_kick: bool,
    pub can_ban: bool,
    pub can_invite: bool,
    /// May change other members' power levels.
    pub can_change_roles: bool,
}

impl MemberPermissions {
    /// Moderation only works downwards: you cannot act on someone at or
    /// above your own level, and the server rejects it anyway.
    pub fn outranks(&self, member: &Member) -> bool {
        self.power_level > member.power_level
    }
}

/// Someone's standing in one room, for the mod view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModRoom {
    pub room_id: OwnedRoomId,
    pub name: String,
    pub standing: Standing,
    /// Their raw power level there.
    pub power_level: i64,
    /// What the signed-in user may do there.
    pub mine: MemberPermissions,
}

impl ModRoom {
    /// Whether you outrank them here (moderation only works downwards).
    pub fn outranked(&self) -> bool {
        self.mine.power_level > self.power_level
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    Member(MemberRole),
    Invited,
    Banned,
    /// Left or kicked.
    Gone,
}

/// The joined members known without asking the server, and whether that is
/// all of them (see [`Session::members_known`]).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct KnownMembers {
    pub members: Vec<Member>,
    /// The room's whole member list has been fetched: these are everyone.
    pub complete: bool,
}

/// Our members from the SDK's, admins first, then alphabetical.
fn sorted(members: Vec<matrix_sdk::room::RoomMember>) -> Vec<Member> {
    let mut members: Vec<Member> = members
        .into_iter()
        .map(|member| Member {
            user_id: member.user_id().to_owned(),
            name: member.name().to_owned(),
            avatar: member
                .avatar_url()
                .map(|uri| MediaRef::from_mxc(uri.to_owned())),
            role: MemberRole::from_sdk(member.suggested_role_for_power_level()),
            power_level: power_level_of(&member),
            is_ignored: member.is_ignored(),
        })
        .collect();
    // Each name lower-cased once, not on every comparison: big public
    // rooms have tens of thousands of members.
    members.sort_by_cached_key(|m| (m.role, m.name.to_lowercase()));
    members
}

impl Session {
    /// Joined members of a room, admins first, then alphabetical. The first
    /// call for a room fetches its whole member list from the server (one
    /// request: the API has no pages), which in a room of thousands takes
    /// seconds; [`Session::members_known`] answers at once meanwhile.
    pub fn members(&self, room_id: OwnedRoomId) -> CoreFuture<Vec<Member>> {
        let client = self.client.clone();
        self.core.run(async move {
            let room = client
                .get_room(&room_id)
                .ok_or_else(|| Error::UnknownRoom(room_id.clone()))?;
            Ok(sorted(room.members(RoomMemberships::JOIN).await?))
        })
    }

    /// Joined members as far as they are known without asking the server
    /// (what sync brought: the people who spoke lately, the room's heroes,
    /// you), in [`Session::members`]' order, and whether that is everyone
    /// (the whole list was fetched before). A member list shows these at
    /// once and the whole list when [`Session::members`] has it (#115).
    pub fn members_known(&self, room_id: OwnedRoomId) -> CoreFuture<KnownMembers> {
        let client = self.client.clone();
        self.core.run(async move {
            let room = client
                .get_room(&room_id)
                .ok_or_else(|| Error::UnknownRoom(room_id.clone()))?;
            let complete = room.are_members_synced();
            let members = sorted(room.members_no_sync(RoomMemberships::JOIN).await?);
            Ok(KnownMembers { members, complete })
        })
    }

    /// Who has been invited to a room and not yet answered.
    pub fn invited_members(&self, room_id: OwnedRoomId) -> CoreFuture<Vec<OwnedUserId>> {
        let client = self.client.clone();
        self.core.run(async move {
            let room = client
                .get_room(&room_id)
                .ok_or_else(|| Error::UnknownRoom(room_id.clone()))?;
            Ok(room
                .members(RoomMemberships::INVITE)
                .await?
                .into_iter()
                .map(|member| member.user_id().to_owned())
                .collect())
        })
    }

    /// The signed-in user's moderation powers in a room.
    pub fn my_permissions(&self, room_id: OwnedRoomId) -> CoreFuture<MemberPermissions> {
        let client = self.client.clone();
        self.core.run(async move {
            let room = client
                .get_room(&room_id)
                .ok_or_else(|| Error::UnknownRoom(room_id.clone()))?;
            let me = client.user_id().ok_or(Error::NoSession)?;
            permissions_in(&room, me).await
        })
    }

    /// Mod view: where `user_id` stands in each room you share (rooms they
    /// left or were banned from too), with your powers there, by room name.
    pub fn mod_overview(&self, user_id: OwnedUserId) -> CoreFuture<Vec<ModRoom>> {
        let client = self.client.clone();
        self.core.run(async move {
            let me = client.user_id().ok_or(Error::NoSession)?.to_owned();
            let mut rooms = Vec::new();
            for room in client.joined_rooms() {
                if room.is_space() {
                    continue;
                }
                let Some(member) = room.get_member_no_sync(&user_id).await? else {
                    continue;
                };
                let standing = match member.membership() {
                    MembershipState::Join => Standing::Member(MemberRole::from_sdk(
                        member.suggested_role_for_power_level(),
                    )),
                    MembershipState::Invite => Standing::Invited,
                    MembershipState::Ban => Standing::Banned,
                    _ => Standing::Gone,
                };
                let name = room
                    .cached_display_name()
                    .map(|name| name.to_string())
                    .unwrap_or_else(|| room.room_id().to_string());
                rooms.push(ModRoom {
                    room_id: room.room_id().to_owned(),
                    name,
                    standing,
                    power_level: power_level_of(&member),
                    mine: permissions_in(&room, &me).await?,
                });
            }
            rooms.sort_by_key(|room| room.name.to_lowercase());
            Ok(rooms)
        })
    }

    pub fn kick(
        &self,
        room_id: OwnedRoomId,
        user_id: OwnedUserId,
        reason: Option<String>,
    ) -> CoreFuture<()> {
        let client = self.client.clone();
        self.core.run(async move {
            let room = client
                .get_room(&room_id)
                .ok_or_else(|| Error::UnknownRoom(room_id.clone()))?;
            room.kick_user(&user_id, reason.as_deref()).await?;
            settle_membership(&room, &user_id, MembershipState::Leave).await;
            Ok(())
        })
    }

    pub fn ban(
        &self,
        room_id: OwnedRoomId,
        user_id: OwnedUserId,
        reason: Option<String>,
    ) -> CoreFuture<()> {
        let client = self.client.clone();
        self.core.run(async move {
            let room = client
                .get_room(&room_id)
                .ok_or_else(|| Error::UnknownRoom(room_id.clone()))?;
            room.ban_user(&user_id, reason.as_deref()).await?;
            settle_membership(&room, &user_id, MembershipState::Ban).await;
            Ok(())
        })
    }

    pub fn unban(&self, room_id: OwnedRoomId, user_id: OwnedUserId) -> CoreFuture<()> {
        let client = self.client.clone();
        self.core.run(async move {
            let room = client
                .get_room(&room_id)
                .ok_or_else(|| Error::UnknownRoom(room_id.clone()))?;
            room.unban_user(&user_id, None).await?;
            settle_membership(&room, &user_id, MembershipState::Leave).await;
            Ok(())
        })
    }

    /// Invite a user to a room.
    pub fn invite(&self, room_id: OwnedRoomId, user_id: OwnedUserId) -> CoreFuture<()> {
        let client = self.client.clone();
        self.core.run(async move {
            let room = client
                .get_room(&room_id)
                .ok_or_else(|| Error::UnknownRoom(room_id.clone()))?;
            room.invite_user_by_id(&user_id).await?;
            Ok(())
        })
    }

    /// Send a (markdown) message to a room (a DM just made too), without its
    /// timeline being open: a link to a voice channel for someone to join.
    pub fn say(&self, room_id: OwnedRoomId, body: String) -> CoreFuture<()> {
        let client = self.client.clone();
        self.core.run(async move {
            let room = client
                .get_room(&room_id)
                .ok_or_else(|| Error::UnknownRoom(room_id.clone()))?;
            room.send(matrix_sdk::ruma::events::room::message::RoomMessageEventContent::text_markdown(
                body,
            ))
            .await?;
            Ok(())
        })
    }

    /// Give a member a role by setting the matching power level.
    pub fn set_role(
        &self,
        room_id: OwnedRoomId,
        user_id: OwnedUserId,
        role: MemberRole,
    ) -> CoreFuture<()> {
        let client = self.client.clone();
        self.core.run(async move {
            let room = client
                .get_room(&room_id)
                .ok_or_else(|| Error::UnknownRoom(room_id.clone()))?;
            let level = Int::new_saturating(role.power_level());
            room.update_power_levels(vec![(&user_id, level)]).await?;
            settle_power_level(&room, &user_id, role.power_level()).await;
            Ok(())
        })
    }

    /// Block (ignore) a user account-wide: their messages disappear everywhere.
    pub fn block(&self, user_id: OwnedUserId, blocked: bool) -> CoreFuture<()> {
        let client = self.client.clone();
        self.core.run(async move {
            if blocked {
                client.account().ignore_user(&user_id).await?;
            } else {
                client.account().unignore_user(&user_id).await?;
            }
            settle_ignored(&client, &user_id, blocked).await;
            Ok(())
        })
    }

    /// The direct message with a bridge bot, created if there is none yet. Not encrypted: a
    /// bridge's bot reads its management room as plain text unless the bridge was set up for
    /// encryption, and a login (its QR code, a password) is between you and your own server.
    pub fn bridge_dm_with(&self, user_id: OwnedUserId) -> CoreFuture<OwnedRoomId> {
        let client = self.client.clone();
        self.core.run(async move {
            if let Some(room) = client
                .get_dm_rooms(&user_id)
                .find(|room| !room.encryption_state().is_encrypted() && room.state() == matrix_sdk::RoomState::Joined)
            {
                return Ok(room.room_id().to_owned());
            }
            let request = {
                use matrix_sdk::ruma::api::client::room::create_room::v3::{Request, RoomPreset};
                let mut request = Request::new();
                request.invite = vec![user_id.clone()];
                request.is_direct = true;
                request.preset = Some(RoomPreset::TrustedPrivateChat);
                request
            };
            let room = client.create_room(request).await?;
            Ok(room.room_id().to_owned())
        })
    }

    /// The bridges the joined rooms are part of (from their state), for finding the bots
    /// bridges were set up with.
    pub fn room_bridges(&self) -> CoreFuture<Vec<crate::rooms::Bridge>> {
        let client = self.client.clone();
        self.core.run(async move {
            let mut out = Vec::new();
            for room in client.joined_rooms() {
                if let Some(bridge) = crate::rooms::bridge_of(&room).await {
                    out.push(bridge);
                }
            }
            Ok(out)
        })
    }

    /// The DM room with a user, created if there is none yet.
    pub fn dm_with(&self, user_id: OwnedUserId) -> CoreFuture<OwnedRoomId> {
        let client = self.client.clone();
        self.core.run(async move {
            if let Some(room) = client.get_dm_room(&user_id) {
                // From the server if need be: a device just signed in has not
                // loaded the room's members yet.
                let theirs = room
                    .get_member(&user_id)
                    .await
                    .ok()
                    .flatten()
                    .map(|member| member.membership().clone());
                match theirs {
                    // They left: ask them back, as messaging them means to.
                    Some(MembershipState::Leave) => {
                        room.invite_user_by_id(&user_id).await?;
                        return Ok(room.room_id().to_owned());
                    }
                    // Banned: a fresh conversation.
                    Some(MembershipState::Ban) => {}
                    // In it, invited, or not known yet (a DM just made).
                    _ => return Ok(room.room_id().to_owned()),
                }
            }
            let room = client.create_dm(&user_id).await?;
            Ok(room.room_id().to_owned())
        })
    }
}

/// The signed-in user's moderation powers in `room`.
async fn permissions_in(
    room: &matrix_sdk::Room,
    me: &matrix_sdk::ruma::UserId,
) -> Result<MemberPermissions, Error> {
    let Some(member) = room.get_member(me).await? else {
        return Ok(MemberPermissions::default());
    };
    Ok(MemberPermissions {
        power_level: power_level_of(&member),
        can_kick: member.can_kick(),
        can_ban: member.can_ban(),
        can_invite: member.can_invite(),
        can_change_roles: member.can_send_state(StateEventType::RoomPowerLevels),
    })
}

fn power_level_of(member: &matrix_sdk::room::RoomMember) -> i64 {
    match member.power_level() {
        // Room creators in v12+ rooms outrank everyone.
        UserPowerLevel::Infinite => i64::MAX,
        UserPowerLevel::Int(level) => i64::from(level),
        _ => 0,
    }
}

/// Requests return once the server accepts them, but the local store only
/// learns the result from the next sync. Callers refetch right after an
/// action, so wait (briefly) until the store agrees before returning.
const SETTLE_DEADLINE: std::time::Duration = std::time::Duration::from_secs(8);
const SETTLE_POLL: std::time::Duration = std::time::Duration::from_millis(100);

/// Wait until the member's local membership state is one of `wanted`.
async fn settle_membership(
    room: &matrix_sdk::Room,
    user_id: &matrix_sdk::ruma::UserId,
    wanted: MembershipState,
) {
    let deadline = crate::rt::Instant::now() + SETTLE_DEADLINE;
    while crate::rt::Instant::now() < deadline {
        let now = match room.get_member_no_sync(user_id).await {
            Ok(Some(member)) => member.membership().clone(),
            Ok(None) => MembershipState::Leave,
            Err(_) => MembershipState::Leave,
        };
        if now == wanted {
            return;
        }
        crate::rt::sleep(SETTLE_POLL).await;
    }
    tracing::debug!(%user_id, "membership change not reflected locally before the deadline");
}

/// Wait until the member's local power level equals `level`.
async fn settle_power_level(
    room: &matrix_sdk::Room,
    user_id: &matrix_sdk::ruma::UserId,
    level: i64,
) {
    let deadline = crate::rt::Instant::now() + SETTLE_DEADLINE;
    while crate::rt::Instant::now() < deadline {
        if matches!(room.get_member_no_sync(user_id).await, Ok(Some(m)) if power_level_of(&m) == level)
        {
            return;
        }
        crate::rt::sleep(SETTLE_POLL).await;
    }
    tracing::debug!(%user_id, "power level change not reflected locally before the deadline");
}

/// Wait until the ignore list locally agrees with `blocked`.
async fn settle_ignored(
    client: &matrix_sdk::Client,
    user_id: &matrix_sdk::ruma::UserId,
    blocked: bool,
) {
    let deadline = crate::rt::Instant::now() + SETTLE_DEADLINE;
    while crate::rt::Instant::now() < deadline {
        if is_ignored(client, user_id).await == blocked {
            return;
        }
        crate::rt::sleep(SETTLE_POLL).await;
    }
    tracing::debug!(%user_id, "ignore list change not reflected locally before the deadline");
}

pub(crate) async fn is_ignored(
    client: &matrix_sdk::Client,
    user_id: &matrix_sdk::ruma::UserId,
) -> bool {
    client
        .account()
        .account_data::<IgnoredUserListEventContent>()
        .await
        .ok()
        .flatten()
        .and_then(|raw| raw.deserialize().ok())
        .is_some_and(|content| content.ignored_users.contains_key(user_id))
}

/// A person who is in a room changed their display name or picture there
/// (an `m.room.member` event that keeps them joined).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileChange {
    pub room_id: OwnedRoomId,
    pub user_id: OwnedUserId,
    /// Their display name there now (none: they have none) and picture.
    pub name: Option<String>,
    pub avatar: Option<MediaRef>,
}

/// Profile changes as they sync in, across every joined room.
pub struct ProfileUpdates {
    rx: tokio::sync::mpsc::UnboundedReceiver<ProfileChange>,
    _handle: matrix_sdk::event_handler::EventHandlerDropGuard,
}

impl ProfileUpdates {
    pub async fn next(&mut self) -> Option<ProfileChange> {
        self.rx.recv().await
    }
}

impl Session {
    /// Hear when anyone's display name or picture changes in a joined room
    /// (the homeserver sends a member event into every room they share with us).
    pub fn profile_changes(&self) -> CoreFuture<ProfileUpdates> {
        let client = self.client.clone();
        self.core.run(async move {
            let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
            let handle = client.add_event_handler(
                move |event: matrix_sdk::ruma::events::room::member::OriginalSyncRoomMemberEvent,
                      room: matrix_sdk::Room| {
                    let tx = tx.clone();
                    async move {
                        if room.state() != matrix_sdk::RoomState::Joined
                            || event.content.membership != MembershipState::Join
                        {
                            return;
                        }
                        let changed = event.prev_content().is_some_and(|prev| {
                            prev.membership == MembershipState::Join
                                && (prev.displayname != event.content.displayname
                                    || prev.avatar_url != event.content.avatar_url)
                        });
                        if changed {
                            let _ = tx.send(ProfileChange {
                                room_id: room.room_id().to_owned(),
                                user_id: event.state_key.clone(),
                                name: event.content.displayname.clone(),
                                avatar: event.content.avatar_url.clone().map(MediaRef::from_mxc),
                            });
                        }
                    }
                },
            );
            Ok(ProfileUpdates {
                rx,
                _handle: client.event_handler_drop_guard(handle),
            })
        })
    }
}

/// A room's power levels as the room has them, and what the signed-in user
/// has there (#175; the rules about them are `view_model::permissions`).
#[derive(Debug, Clone, PartialEq)]
pub struct RoomPowers {
    /// The `m.room.power_levels` content.
    pub content: serde_json::Value,
    pub own: i64,
    pub can_change: bool,
}

async fn read_powers(room: &matrix_sdk::Room) -> Result<RoomPowers, Error> {
    use matrix_sdk::deserialized_responses::RawAnySyncOrStrippedState;
    let content = match room.get_state_event(StateEventType::RoomPowerLevels, "").await? {
        Some(RawAnySyncOrStrippedState::Sync(raw)) => raw
            .deserialize_as::<serde_json::Value>()
            .ok()
            .and_then(|event| event.get("content").cloned()),
        _ => None,
    }
    .unwrap_or_else(|| serde_json::json!({}));
    let mine = permissions_in(room, room.own_user_id()).await?;
    Ok(RoomPowers {
        content,
        own: mine.power_level,
        can_change: mine.can_change_roles,
    })
}

impl Session {
    /// The room's power levels (a local read) and what we have there.
    pub fn room_powers(&self, room_id: OwnedRoomId) -> CoreFuture<RoomPowers> {
        let client = self.client.clone();
        self.core.run(async move {
            let room = client
                .get_room(&room_id)
                .ok_or_else(|| Error::UnknownRoom(room_id.clone()))?;
            read_powers(&room).await
        })
    }

    /// Replace the room's power levels with `content`, once the room shows it.
    pub fn set_room_powers(&self, room_id: OwnedRoomId, content: serde_json::Value) -> CoreFuture<()> {
        let client = self.client.clone();
        self.core.run(async move {
            let room = client
                .get_room(&room_id)
                .ok_or_else(|| Error::UnknownRoom(room_id.clone()))?;
            room.send_state_event_raw("m.room.power_levels", "", content.clone())
                .await?;
            let deadline = crate::rt::Instant::now() + std::time::Duration::from_secs(8);
            while crate::rt::Instant::now() < deadline {
                if read_powers(&room).await.is_ok_and(|now| now.content == content) {
                    break;
                }
                crate::rt::sleep(std::time::Duration::from_millis(100)).await;
            }
            Ok(())
        })
    }
}

impl Session {
    /// One member of a room from this device's store alone (the sender of a message on screen is always there): `None` when it does not hold
    /// them, and then [`Session::members`] is the way. Nothing waits on the network.
    pub fn member_known(&self, room_id: OwnedRoomId, user_id: OwnedUserId) -> CoreFuture<Option<Member>> {
        let client = self.client.clone();
        self.core.run(async move {
            let room = client.get_room(&room_id).ok_or_else(|| Error::UnknownRoom(room_id.clone()))?;
            Ok(room.get_member_no_sync(&user_id).await?.map(|m| sorted(vec![m]).remove(0)))
        })
    }

    /// [`Session::my_permissions`] from this device's store (your own member event and the room's power levels are always held).
    pub fn my_permissions_known(&self, room_id: OwnedRoomId) -> CoreFuture<MemberPermissions> {
        let client = self.client.clone();
        self.core.run(async move {
            let room = client.get_room(&room_id).ok_or_else(|| Error::UnknownRoom(room_id.clone()))?;
            let me = client.user_id().ok_or(Error::NoSession)?;
            let Some(member) = room.get_member_no_sync(me).await? else { return Ok(MemberPermissions::default()) };
            Ok(MemberPermissions {
                power_level: power_level_of(&member),
                can_kick: member.can_kick(),
                can_ban: member.can_ban(),
                can_invite: member.can_invite(),
                can_change_roles: member.can_send_state(StateEventType::RoomPowerLevels),
            })
        })
    }
}

/// Account data as it syncs in (the layout, the nicknames, the marks...): a tick for each event, whatever it is.
pub struct AccountDataUpdates {
    rx: tokio::sync::mpsc::UnboundedReceiver<()>,
    _handle: matrix_sdk::event_handler::EventHandlerDropGuard,
}

impl AccountDataUpdates {
    pub async fn next(&mut self) -> Option<()> {
        self.rx.recv().await
    }
}

impl Session {
    /// Hear when any of this account's data changes (on this device or another), so what is read from it is read again then and not on a timer.
    pub fn account_data_changes(&self) -> CoreFuture<AccountDataUpdates> {
        let client = self.client.clone();
        self.core.run(async move {
            let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
            let handle = client.add_event_handler(
                move |_event: matrix_sdk::ruma::serde::Raw<matrix_sdk::ruma::events::AnyGlobalAccountDataEvent>| {
                    let tx = tx.clone();
                    async move {
                        let _ = tx.send(());
                    }
                },
            );
            Ok(AccountDataUpdates {
                rx,
                _handle: client.event_handler_drop_guard(handle),
            })
        })
    }
}
