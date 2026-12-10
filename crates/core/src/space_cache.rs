//! Per-server cache of a space's `/hierarchy` rooms ("More channels"):
//! kept in memory for instant server switches and persisted in the account
//! folder so restarts show the list at once without refetching.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

use matrix_sdk::ruma::OwnedRoomId;
use serde::{Deserialize, Serialize};

use crate::{MediaRef, SpaceRoom};

const CACHE_FILE: &str = "space-rooms-cache.json";

/// How long a cached `/hierarchy` listing stays fresh before a background
/// refresh runs on the next visit (5 minutes).
pub const SPACE_ROOMS_TTL_SECS: u64 = 300;

static HIERARCHY_REQUESTS: AtomicU64 = AtomicU64::new(0);
static HIERARCHY_DELAY_MS: AtomicU64 = AtomicU64::new(0);

/// Total `/hierarchy` requests sent by this process (used by e2e tests).
pub fn space_hierarchy_requests() -> u64 {
    HIERARCHY_REQUESTS.load(Ordering::Relaxed)
}

pub(crate) fn count_hierarchy_request() {
    HIERARCHY_REQUESTS.fetch_add(1, Ordering::Relaxed);
}

/// Hold `/hierarchy` requests back by `ms` milliseconds (test hook).
pub fn set_hierarchy_delay_ms(ms: u64) {
    HIERARCHY_DELAY_MS.store(ms, Ordering::Relaxed);
}

pub(crate) fn hierarchy_delay_ms() -> u64 {
    let explicit = HIERARCHY_DELAY_MS.load(Ordering::Relaxed);
    if explicit > 0 {
        return explicit;
    }
    if std::env::var_os("MORPHEUS_E2E_PORT").is_some()
        && let Some(ms) = std::env::var("MORPHEUS_E2E_HIERARCHY_DELAY_MS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
    {
        return ms;
    }
    0
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedRoom {
    id: OwnedRoomId,
    name: String,
    topic: Option<String>,
    avatar_mxc: Option<String>,
    member_count: u64,
    is_space: bool,
    is_voice: bool,
    via: Vec<String>,
}

impl From<&SpaceRoom> for CachedRoom {
    fn from(r: &SpaceRoom) -> Self {
        Self {
            id: r.id.clone(),
            name: r.name.clone(),
            topic: r.topic.clone(),
            avatar_mxc: r.avatar.as_ref().map(|m| m.key().to_owned()),
            member_count: r.member_count,
            is_space: r.is_space,
            is_voice: r.is_voice,
            via: r.via.clone(),
        }
    }
}

impl From<CachedRoom> for SpaceRoom {
    fn from(c: CachedRoom) -> Self {
        Self {
            id: c.id,
            name: c.name,
            topic: c.topic,
            avatar: c.avatar_mxc.as_deref().map(MediaRef::from_mxc_uri),
            member_count: c.member_count,
            is_space: c.is_space,
            is_voice: c.is_voice,
            via: c.via,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DiskEntry {
    rooms: Vec<CachedRoom>,
    #[serde(default)]
    children: Vec<OwnedRoomId>,
    fetched_at_secs: u64,
}

#[derive(Debug, Clone)]
struct CacheEntry {
    rooms: Vec<SpaceRoom>,
    children: Vec<OwnedRoomId>,
    fetched_at_secs: u64,
    dirty: bool,
}

/// Result of reading a space's cached `/hierarchy` rooms.
#[derive(Debug, Clone)]
pub struct CachedSpaceRooms {
    pub rooms: Vec<SpaceRoom>,
    /// True when the entry is stale (TTL expired, invalidated by `m.space.child`,
    /// or a room join/leave) and should be refreshed in the background.
    pub needs_refresh: bool,
}

pub(crate) struct SpaceRoomsCache {
    path: Option<PathBuf>,
    ttl_secs: u64,
    state: Mutex<HashMap<OwnedRoomId, CacheEntry>>,
    in_flight: Mutex<HashSet<OwnedRoomId>>,
}

impl SpaceRoomsCache {
    pub(crate) fn load(dir: &Path) -> Self {
        let path = dir.join(CACHE_FILE);
        let mut map = HashMap::new();
        if let Ok(bytes) = std::fs::read(&path)
            && let Ok(disk) = serde_json::from_slice::<HashMap<OwnedRoomId, DiskEntry>>(&bytes)
        {
            for (space_id, entry) in disk {
                map.insert(
                    space_id,
                    CacheEntry {
                        rooms: entry.rooms.into_iter().map(SpaceRoom::from).collect(),
                        children: entry.children,
                        fetched_at_secs: entry.fetched_at_secs,
                        dirty: false,
                    },
                );
            }
        }
        Self {
            path: Some(path),
            ttl_secs: SPACE_ROOMS_TTL_SECS,
            state: Mutex::new(map),
            in_flight: Mutex::new(HashSet::new()),
        }
    }

    #[cfg(test)]
    fn in_memory(ttl_secs: u64) -> Self {
        Self {
            path: None,
            ttl_secs,
            state: Mutex::new(HashMap::new()),
            in_flight: Mutex::new(HashSet::new()),
        }
    }

    pub(crate) fn get(
        &self,
        space_id: &OwnedRoomId,
        current_children: Option<&[OwnedRoomId]>,
    ) -> Option<CachedSpaceRooms> {
        self.get_at(space_id, current_children, now_secs())
    }

    pub(crate) fn get_at(
        &self,
        space_id: &OwnedRoomId,
        current_children: Option<&[OwnedRoomId]>,
        now: u64,
    ) -> Option<CachedSpaceRooms> {
        let guard = self.state.lock().ok()?;
        let entry = guard.get(space_id)?;
        let expired = now.saturating_sub(entry.fetched_at_secs) >= self.ttl_secs;
        let children_changed =
            current_children.is_some_and(|c| c != entry.children.as_slice());
        Some(CachedSpaceRooms {
            rooms: entry.rooms.clone(),
            needs_refresh: entry.dirty || expired || children_changed,
        })
    }

    pub(crate) fn put(
        &self,
        space_id: OwnedRoomId,
        rooms: Vec<SpaceRoom>,
        children: Vec<OwnedRoomId>,
    ) {
        self.put_at(space_id, rooms, children, now_secs());
    }

    pub(crate) fn put_at(
        &self,
        space_id: OwnedRoomId,
        rooms: Vec<SpaceRoom>,
        children: Vec<OwnedRoomId>,
        now: u64,
    ) {
        let snapshot = {
            let Ok(mut guard) = self.state.lock() else {
                return;
            };
            guard.insert(
                space_id,
                CacheEntry {
                    rooms,
                    children,
                    fetched_at_secs: now,
                    dirty: false,
                },
            );
            self.path.as_ref().map(|path| {
                let disk: HashMap<OwnedRoomId, DiskEntry> = guard
                    .iter()
                    .map(|(k, v)| {
                        (
                            k.clone(),
                            DiskEntry {
                                rooms: v.rooms.iter().map(CachedRoom::from).collect(),
                                children: v.children.clone(),
                                fetched_at_secs: v.fetched_at_secs,
                            },
                        )
                    })
                    .collect();
                (path.clone(), disk)
            })
        };
        if let Some((path, disk)) = snapshot
            && let Ok(bytes) = serde_json::to_vec(&disk)
        {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(path, bytes);
        }
    }

    pub(crate) fn invalidate(&self, space_id: &matrix_sdk::ruma::RoomId) {
        if let Ok(mut guard) = self.state.lock()
            && let Some(entry) = guard.get_mut(space_id)
        {
            entry.dirty = true;
        }
    }

    pub(crate) fn invalidate_containing(&self, room_id: &OwnedRoomId) {
        if let Ok(mut guard) = self.state.lock() {
            for entry in guard.values_mut() {
                if entry.children.iter().any(|c| c == room_id)
                    || entry.rooms.iter().any(|r| &r.id == room_id)
                {
                    entry.dirty = true;
                }
            }
        }
    }

    /// Marks `space_id` as in-flight; returns `false` if a refresh is already running.
    pub(crate) fn begin_fetch(&self, space_id: &OwnedRoomId) -> bool {
        self.in_flight
            .lock()
            .map(|mut set| set.insert(space_id.clone()))
            .unwrap_or(true)
    }

    pub(crate) fn end_fetch(&self, space_id: &OwnedRoomId) {
        if let Ok(mut set) = self.in_flight.lock() {
            set.remove(space_id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room_id(local: &str) -> OwnedRoomId {
        OwnedRoomId::try_from(format!("!{local}:localhost")).expect("valid room id")
    }

    fn sample_room(local: &str, name: &str) -> SpaceRoom {
        SpaceRoom {
            id: room_id(local),
            name: name.to_owned(),
            topic: Some("topic".to_owned()),
            avatar: Some(MediaRef::from_mxc_uri("mxc://localhost/abc")),
            member_count: 5,
            is_space: false,
            is_voice: false,
            via: vec!["localhost".to_owned()],
        }
    }

    #[test]
    fn cache_hit_returns_rooms_without_refresh_before_ttl() {
        let cache = SpaceRoomsCache::in_memory(300);
        let space = room_id("space1");
        let child = room_id("archive");
        let rooms = vec![sample_room("archive", "proj-archive")];

        assert!(cache.get_at(&space, None, 1_000).is_none());
        cache.put_at(space.clone(), rooms.clone(), vec![child.clone()], 1_000);

        let hit = cache
            .get_at(&space, Some(&[child]), 1_100)
            .expect("cache hit");
        assert_eq!(hit.rooms, rooms);
        assert!(!hit.needs_refresh, "still within TTL and children unchanged");
    }

    #[test]
    fn ttl_expiry_marks_entry_for_background_refresh() {
        let cache = SpaceRoomsCache::in_memory(300);
        let space = room_id("space1");
        let child = room_id("archive");
        let rooms = vec![sample_room("archive", "proj-archive")];

        cache.put_at(space.clone(), rooms.clone(), vec![child.clone()], 1_000);
        let stale = cache
            .get_at(&space, Some(&[child]), 1_300)
            .expect("cached list still returned");
        assert_eq!(stale.rooms, rooms);
        assert!(stale.needs_refresh, "TTL expired -> needs background refresh");
    }

    #[test]
    fn invalidation_on_space_child_change_marks_for_refresh() {
        let cache = SpaceRoomsCache::in_memory(300);
        let space = room_id("space1");
        let child_a = room_id("archive");
        let child_b = room_id("extra");
        let rooms = vec![sample_room("archive", "proj-archive")];

        cache.put_at(space.clone(), rooms.clone(), vec![child_a.clone()], 1_000);

        // 1. Direct invalidation (from m.space.child sync event).
        cache.invalidate(&space);
        let dirty = cache
            .get_at(&space, Some(&[child_a.clone()]), 1_010)
            .expect("cached list still returned");
        assert_eq!(dirty.rooms, rooms);
        assert!(dirty.needs_refresh, "dirty flag triggers refresh");

        // 2. Child list mismatch (e.g. detected from RoomSummary::space_children).
        cache.put_at(space.clone(), rooms.clone(), vec![child_a.clone()], 1_020);
        let changed = cache
            .get_at(&space, Some(&[child_a, child_b]), 1_025)
            .expect("cached list still returned");
        assert!(changed.needs_refresh, "changed children list triggers refresh");
    }

    #[test]
    fn persists_to_disk_and_survives_restart() {
        let dir = tempfile::tempdir().expect("tempdir");
        let space = room_id("space1");
        let child = room_id("archive");
        let rooms = vec![sample_room("archive", "proj-archive")];

        {
            let cache = SpaceRoomsCache::load(dir.path());
            cache.put_at(space.clone(), rooms.clone(), vec![child.clone()], 1_000);
        }

        let reloaded = SpaceRoomsCache::load(dir.path());
        let hit = reloaded
            .get_at(&space, Some(&[child]), 1_050)
            .expect("persisted cache survives restart");
        assert_eq!(hit.rooms, rooms);
        assert!(!hit.needs_refresh);
    }
}
