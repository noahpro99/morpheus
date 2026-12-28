//! Morpheus for native phone apps: the shared core and view-models behind a
//! small UniFFI surface (Kotlin today, Swift later).
//!
//! The shape follows what the screens need, not the core's own API:
//!
//! - [`Morpheus`] is the one object an app makes: it signs in, restores the
//!   session, signs out.
//! - Live data (the sidebar, a room's timeline, the sync state) is pushed to a
//!   listener the app passes in; each call returns a [`TaskHandle`] that stops
//!   it. The UI never polls. Kotlin wraps a listener in a `callbackFlow`
//!   (`apps/android`, docs/ANDROID.md).
//! - Updates are whole snapshots of what the screen lists (the channel list;
//!   the timeline's rows), made by `morpheus-view-model`: the grouping,
//!   scopes and categories are decided there, the same as on the desktop. The
//!   core's incremental diffs are applied here, in Rust.
//! - Pictures are [`MediaHandle`]s the app asks for bytes when it draws them.
//!
//! Async functions are plain `suspend` functions on the Kotlin side. The core
//! runs its own runtime, so they work on any executor; the forwarding tasks
//! of the listeners run on this crate's own small runtime.

#[cfg(target_os = "android")]
mod android;
mod accounts;
mod auth;
mod bridges;
mod calls;
mod channels;
mod cards;
mod composer;
mod crop;
mod discover;
mod error;
mod game;
mod help;
mod links;
mod locks;
mod media;
mod mentions;
mod mod_view;
mod menus;
mod nicknames;
mod notices;
mod onboarding;
mod profiles;
mod qr_sign_in;
mod people;
mod push;
mod rings;
mod room_info;
mod room_pages;
mod room_settings;
mod security;
mod screens;
mod settings;
mod float;
mod shapes;
mod theme_picker;
mod theme_row;
mod share;
mod switcher;
mod sidebar;
mod sidebar_cache;
mod streamer;
mod timeline_cache;
mod transcript;
mod timeline;
mod volumes;

use std::sync::{Arc, Mutex, OnceLock};

use morpheus_core::{Core, Session};
use tokio::{runtime::Runtime, task::JoinHandle};

pub use accounts::{AccountItem, DeviceItem, OwnProfile};
pub use auth::desktop_login_check_code;
pub use bridges::{BridgeBot, BridgeHandle, BridgeListener, BridgePhase, BridgeSnapshot};
pub use calls::{CallCard, CallHandle, CallListener, CallListing, CallPerson, CallPhase, CallSnapshot, CameraDriver, CardKind, VideoFrame, call_camera_frame, call_screen_frame, call_set_camera_driver, call_set_screen_driver, ScreenDriver, call_timer, call_use_test_tone};
pub use error::FfiError;
pub use composer::{CustomEmojiItem, CustomEmojiSection, EmojiSection, SuggestionItem, SuggestionKind, emoji_sections};
pub use media::MediaHandle;
pub use onboarding::OnboardingStep;
pub use settings::{Appearance, LanguageChoice, MaterialItem, NotifyDefaults, PaletteItem, SettingHit, SettingsGroup, ThemeChoice, search_settings, settings_groups};
pub use room_info::{PreviewCard, PreviewSettings, HitItem, MemberItem, MemberRow, ProfileCard, TypingListener};
pub use people::{RailRowItem, DirectoryItem, DirectoryPage, FriendItem, InviteItem};
pub use push::{PushLine, PushNotice, preview_push, push_stack_add, push_stack_clear, push_stack_newest, read_from_push, reply_from_push};
pub use rings::{IncomingRing, RingListener};
pub use security::{
    ButtonKind, IncomingVerificationListener, PanelButton, PanelCode, PanelEmoji, PanelTone, RecoveryKind,
    SecurityStatus, VerificationAction, VerificationFlow, VerificationListener, VerificationPanel,
};
pub use sidebar::{
    MuteChoice, mute_choices, RailCallBadge, RoomItem, ScopeItem, ScopeKind, SectionItem, Sidebar, SidebarListener,
    UnjoinedChannel,
};
pub use timeline::{
    CallItem, FileBody, FileKind, GalleryBody, GalleryFile, GalleryItemBody, GalleryItemKind, GalleryLayout, GallerySize, GalleryTile, ImageBody, MessageBody, MessageItem, ReactionItem, ReplyItem, RichKind, RichLine, RichRun, ShieldItem, StateLook, StateTone, TextSegment, ThreadChip, RoomTimeline, TimelineListener, TimelineRow,
};

/// Total `/hierarchy` requests sent by this process (used by e2e tests).
#[uniffi::export]
pub fn space_hierarchy_requests() -> u64 {
    morpheus_core::space_hierarchy_requests()
}

/// Hold `/hierarchy` requests back by `ms` milliseconds (test hook).
#[uniffi::export]
pub fn set_hierarchy_delay_ms(ms: u64) {
    morpheus_core::set_hierarchy_delay_ms(ms);
}

uniffi::setup_scaffolding!();

/// The runtime the listeners' forwarding tasks run on.
pub(crate) fn runtime() -> &'static Runtime {
    static RT: OnceLock<Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("morpheus-ffi")
            .enable_all()
            .build()
            .expect("a runtime for the forwarding tasks")
    })
}

/// Stops a live feed (a listener's updates) when cancelled or dropped.
#[derive(uniffi::Object)]
pub struct TaskHandle {
    task: Mutex<Option<JoinHandle<()>>>,
}

impl TaskHandle {
    pub(crate) fn new(task: JoinHandle<()>) -> Arc<Self> {
        Arc::new(Self {
            task: Mutex::new(Some(task)),
        })
    }
}

#[uniffi::export]
impl TaskHandle {
    /// Stop the updates. Safe to call more than once.
    pub fn cancel(&self) {
        if let Some(task) = self.task.lock().ok().and_then(|mut task| task.take()) {
            task.abort();
        }
    }
}

impl Drop for TaskHandle {
    fn drop(&mut self) {
        self.cancel();
    }
}

/// Who is signed in.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Account {
    pub user_id: String,
    pub homeserver: String,
    pub device_id: String,
}

impl Account {
    fn of(session: &Session) -> Self {
        Self {
            user_id: session.user_id().map(|id| id.to_string()).unwrap_or_default(),
            homeserver: session.homeserver(),
            device_id: session.device_id().unwrap_or_default(),
        }
    }
}

/// Told when the sync state changes (`"running"`, `"offline"`, ...).
#[uniffi::export(with_foreign)]
pub trait SyncListener: Send + Sync {
    fn on_sync_state(&self, state: String);
}

/// Where the session's secrets go: an encrypted file in the app's private sandbox folder
/// on both Android and iOS, protected by OS sandbox and hardware disk encryption.
fn store_kind() -> morpheus_core::SessionStoreKind {
    morpheus_core::SessionStoreKind::File
}

#[cfg(test)]
mod store_tests {
    use super::*;

    #[test]
    fn mobile_uses_the_file_store() {
        assert!(matches!(store_kind(), morpheus_core::SessionStoreKind::File));
    }
}

/// The app's one entry point.
#[derive(uniffi::Object)]
pub struct Morpheus {
    pub(crate) core: Core,
    pub(crate) dir: std::path::PathBuf,
    session: Mutex<Option<Session>>,
    /// Mutes changed here, which the room list only learns of with the room's next change.
    pub(crate) muted_now: Arc<Mutex<std::collections::HashMap<String, bool>>>,
    /// Poked when the account's layout (marks, mutes, the rail) is changed here, so the list follows at once.
    pub(crate) layout_changed: Arc<tokio::sync::Notify>,
    /// The room list as the sidebar last saw it, for the menus of long presses.
    pub(crate) rooms_now: Arc<Mutex<Vec<morpheus_core::RoomSummary>>>,
    /// The menu the sheet shows now.
    pub(crate) menu: Mutex<Option<crate::menus::Stored>>,
    /// Password locks of this device.
    pub(crate) locks: Mutex<morpheus_view_model::locks::Locks>,
    /// Your nicknames for people.
    pub(crate) nicks: Arc<crate::nicknames::Nicknames>,
    /// The last few rooms' rows, whole, for a room swiped back onto (#901).
    pub(crate) stash: Arc<Mutex<crate::timeline_cache::Stash>>,
    /// Where the check code typed for a QR sign-in goes (#818).
    pub(crate) qr_check: Mutex<Option<tokio::sync::mpsc::UnboundedSender<u8>>>,
}

impl Morpheus {
    pub(crate) fn session(&self) -> Result<Session, FfiError> {
        self.session
            .lock()
            .ok()
            .and_then(|session| session.clone())
            .ok_or(FfiError::SignedOut)
    }

    pub(crate) fn keep(&self, session: Session) -> Account {
        let account = Account::of(&session);
        if let Ok(mut slot) = self.session.lock() {
            *slot = Some(session);
        }
        account
    }
}

#[uniffi::export]
impl Morpheus {
    /// Everything is kept under `data_dir` (the app's private folder).
    #[uniffi::constructor]
    pub fn new(data_dir: String) -> Result<Arc<Self>, FfiError> {
        let dir = std::path::PathBuf::from(&data_dir);
        let locks = morpheus_view_model::locks::Locks::load(&dir);
        Ok(Arc::new(Self {
            dir,
            core: Core::with_session_store(data_dir, store_kind())?,
            session: Mutex::new(None),
            muted_now: Arc::default(),
            layout_changed: Arc::default(),
            rooms_now: Arc::default(),
            menu: Mutex::new(None),
            locks: Mutex::new(locks),
            nicks: Arc::default(),
            stash: Arc::default(),
            qr_check: Mutex::new(None),
        }))
    }

    /// The session of the last launch, if there is one (and syncing starts).
    pub async fn restore_session(&self) -> Result<Option<Account>, FfiError> {
        Ok(self.core.restore_session().await?.map(|s| self.keep(s)))
    }

    /// Sign in with a password. `homeserver` is a server name or a URL.
    pub async fn login(
        &self,
        homeserver: String,
        username: String,
        password: String,
    ) -> Result<Account, FfiError> {
        let session = self
            .core
            .login(morpheus_core::LoginRequest {
                homeserver,
                username,
                password,
            })
            .await?;
        Ok(self.keep(session))
    }

    /// Create an account with a username and password and sign in to it (#768). Fails with a message for people where registration is
    /// disabled or needs more than a username and password.
    pub async fn register(
        &self,
        homeserver: String,
        username: String,
        password: String,
    ) -> Result<Account, FfiError> {
        let session = self
            .core
            .register(morpheus_core::LoginRequest {
                homeserver,
                username,
                password,
            })
            .await?;
        Ok(self.keep(session))
    }

    /// Sign out and forget the session and its local data.
    pub async fn logout(&self) -> Result<(), FfiError> {
        let session = self
            .session
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
            .ok_or(FfiError::SignedOut)?;
        session.logout().await?;
        let _ = std::fs::remove_file(self.dir.join("sidebar-cache.json"));
        crate::timeline_cache::forget(&self.dir);
        self.clear_stash();
        self.clear_locks();
        Ok(())
    }

    /// Who is signed in, if anyone.
    pub fn account(&self) -> Option<Account> {
        let session = self.session.lock().ok()?;
        session.as_ref().map(Account::of)
    }

    /// Tell the listener the sync state now and whenever it changes.
    pub fn watch_sync(&self, listener: Arc<dyn SyncListener>) -> Result<Arc<TaskHandle>, FfiError> {
        let session = self.session()?;
        let task = runtime().spawn(async move {
            let mut last = String::new();
            loop {
                let state = session.sync_state();
                if state != last {
                    listener.on_sync_state(state.clone());
                    last = state;
                }
                tokio::time::sleep(std::time::Duration::from_millis(250)).await;
            }
        });
        Ok(TaskHandle::new(task))
    }

    /// Stop syncing (the app goes to the background for good) but stay signed in.
    pub async fn suspend(&self) -> Result<(), FfiError> {
        self.session()?.suspend().await?;
        Ok(())
    }
}
