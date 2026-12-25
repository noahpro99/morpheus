//! Messages announced while the app runs (or is woken briefly in the background): the core's notification stream (the homeserver's push rules
//! decide what notifies: mutes, mentions, the DMs setting), worded by `view_model::notices` for this device's settings, never for the room on
//! screen. The iPhone shows each as a local notification; Android's notifications come by push (`push.rs`) with the same words.

use std::path::Path;
use std::sync::{Arc, Mutex};

use morpheus_view_model::notices;

use crate::{FfiError, Morpheus, TaskHandle, runtime};

/// One message to announce.
#[derive(Clone, uniffi::Record)]
pub struct NoticeItem {
    pub event_id: String,
    pub room_id: String,
    pub title: String,
    pub body: String,
    pub is_mention: bool,
    /// A sound goes with it (Message sounds).
    pub sound: bool,
    /// The sender's picture, as a file, when this device lets it show.
    pub icon_path: Option<String>,
    /// A photo sent, as a file, when this device lets it show.
    pub image_path: Option<String>,
}

#[uniffi::export(with_foreign)]
pub trait NoticeListener: Send + Sync {
    fn on_notice(&self, item: NoticeItem);
}

/// The room the person is looking at: nothing in it is announced.
static ON_SCREEN: Mutex<Option<String>> = Mutex::new(None);

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or_default()
}

fn through_file(dir: &Path) -> std::path::PathBuf {
    dir.join("notices-through")
}

/// When the app last knew everything that had come in (milliseconds since the epoch), kept across runs.
fn read_through(dir: &Path) -> Option<u64> {
    std::fs::read_to_string(through_file(dir)).ok()?.trim().parse().ok()
}

#[uniffi::export]
impl Morpheus {
    /// Be handed each message to announce as it arrives. With `catch_up` (a background refresh), messages that came in since the app last knew
    /// of everything (`notices_seen_now`, or the last one handed over) are announced too; otherwise only what arrives from now on.
    pub fn watch_notices(&self, listener: Arc<dyn NoticeListener>, catch_up: bool) -> Result<Arc<TaskHandle>, FfiError> {
        let session = self.session()?;
        let dir = self.dir.clone();
        let since = if catch_up { read_through(&dir) } else { None };
        let task = runtime().spawn(async move {
            let Ok(mut updates) = session.notifications_since(since).await else { return };
            while let Some(notice) = updates.next().await {
                let on_screen = ON_SCREEN.lock().ok().and_then(|room| room.clone());
                if !notices::should_show(on_screen.as_deref() == Some(notice.room_id.as_str())) {
                    continue;
                }
                let Some(text) = notices::device_notice(&dir, &notice.sender_name, &notice.room_name, &notice.body_summary, notice.is_dm, notice.is_mention) else {
                    continue;
                };
                let icon = if text.sender_picture { notices::picture_file(&session, notice.sender_avatar.clone(), notices::ICON_SIZE, &dir).await } else { None };
                let image = if text.photo { notices::picture_file(&session, notice.image.clone(), notices::IMAGE_SIZE, &dir).await } else { None };
                listener.on_notice(NoticeItem {
                    event_id: notice.event_id,
                    room_id: notice.room_id.to_string(),
                    title: text.title,
                    body: text.body,
                    is_mention: notice.is_mention,
                    sound: morpheus_view_model::settings::message_sounds_enabled(&dir),
                    icon_path: icon.map(|p| p.display().to_string()),
                    image_path: image.map(|p| p.display().to_string()),
                });
                // Handed over: a later background refresh announces only what is newer.
                let _ = std::fs::write(through_file(&dir), now_ms().to_string());
            }
        });
        Ok(TaskHandle::new(task))
    }

    /// The room open on screen now (or none): its messages are not announced.
    pub fn set_room_on_screen(&self, room_id: Option<String>) {
        if let Ok(mut slot) = ON_SCREEN.lock() {
            *slot = room_id;
        }
    }

    /// Everything that has come in until now is known (the app is going to the background): a later background refresh announces only what is newer.
    pub fn notices_seen_now(&self) {
        let _ = std::fs::write(through_file(&self.dir), now_ms().to_string());
    }

    /// The number for the app icon: unread messages of the rooms that are not muted.
    pub fn badge_count(&self) -> u64 {
        let rooms = self.rooms_now.lock().map(|rooms| rooms.clone()).unwrap_or_default();
        let muted = self.muted_now.lock().map(|m| m.clone()).unwrap_or_default();
        let ids: Vec<String> = rooms.iter().map(|r| r.id.to_string()).collect();
        notices::badge_count(rooms.iter().zip(&ids).map(|(r, id)| (id.as_str(), r.unread_messages, muted.get(id).copied().unwrap_or(r.muted))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_known_time_is_kept_in_a_file() {
        let dir = tempfile::tempdir().expect("dir");
        assert_eq!(read_through(dir.path()), None);
        std::fs::write(through_file(dir.path()), "1234").expect("write");
        assert_eq!(read_through(dir.path()), Some(1234));
    }
}
