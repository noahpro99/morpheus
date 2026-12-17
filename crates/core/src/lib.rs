// Deeply nested SDK futures trip the default `Send` auto-trait recursion limit.
#![recursion_limit = "256"]
// A browser has one thread: shared state there is `Arc` without `Send`.
#![cfg_attr(target_arch = "wasm32", allow(clippy::arc_with_non_send_sync))]

//! Morpheus core: everything that talks to Matrix, with no UI dependencies.
//!
//! The core owns its own Tokio runtime so that UI frameworks with their own
//! executors (Dioxus on desktop and mobile) can drive it. Every async method
//! returns a future that is safe to await from *any* executor; the actual work
//! runs on the core runtime.
//!
//! Live data reaches the UI as streams of [`VectorDiff`]s that apply onto a
//! [`Vector`]. Both the room list and a room timeline use the same shape, so
//! UI code has exactly one way of consuming incremental updates.

mod accounts;
mod blur;
mod calls;
mod core;
mod directory;
mod emotes;
#[cfg(not(target_arch = "wasm32"))]
mod download;
#[cfg(not(target_arch = "wasm32"))]
pub mod qr_login;
#[cfg(not(target_arch = "wasm32"))]
pub use qr_login::{desktop_qr_check_code, DesktopQrState};
mod error;
pub mod fs;
mod links;
mod media;
mod members;
mod messages;
mod notifications;
mod people;
mod previews;
mod private_data;
mod profile;
mod push;
mod recovery;
mod report;
mod rooms;
pub mod rt;
mod search;
mod session;
mod session_store;
mod space_cache;
mod spaces;
mod timeline;
mod typing;
mod updates;
mod verification;

pub use core::Core;
pub use error::{Error, Result};

/// A future produced by the core. Boxed so the deeply nested SDK types never
/// leak into dependents, and `Send` so any executor can drive it.
pub type CoreFuture<T> = rt::BoxFuture<'static, Result<T>>;
pub use accounts::SavedAccount;
pub use blur::placeholder as blur_placeholder;
pub use blur::placeholder_png as blur_placeholder_png;
pub use calls::{
    CallCredentials, CallKey, CallKeyUpdates, CallMedia, CallMember, IncomingCall, RING_FOR_MS,
    CallMembership, RingUpdates, Ringing, Role as CallRole, foci_to_subscribe,
};
pub use directory::{PublicRoom, PublicRooms};
pub use emotes::{
    Emote, EmotePack, clean_shortcode, may_name_emote, message_content, parse_pack, shortcode_from_file_name,
};
pub use links::{LinkedRoom, MatrixLink, link_wants_chat, parse_matrix_link};
pub use media::{AVATAR_FULL_MAX, AvatarStats, Media, MediaRef, avatar_stats};
pub use members::{
    AccountDataUpdates, KnownMembers, Member, MemberPermissions, MemberRole, ModRoom, ProfileChange, ProfileUpdates,
    RoomPowers, Standing,
};
pub use messages::PinnedMessage;
pub use notifications::{Notification, NotificationUpdates};
pub use people::marks;
pub use profile::Profile;
pub use private_data::PrivateDataState;
pub use previews::{UrlPreview, parse_preview as parse_url_preview};
pub use push::{DEFAULT_PUSH_GATEWAY, PUSH_APP_ID, PushRegistration};
pub use recovery::{EncryptionStatus, RecoveryAvailability};
pub use report::{bug_report_url, bug_report_url_with, device};
pub use rooms::{Bridge, GHOST_PREFIXES, network_of_ghost, NotifyMode, RoomListUpdates, RoomSummary, SpaceRoom, bridge_of_content};
pub use search::{SearchHit, sender_matches};
pub use session::{LoginFlows, LoginRequest, NotificationPreview, Session, UrlOpener};
pub use session_store::SessionStoreKind;
#[cfg(not(target_arch = "wasm32"))]
pub use session_store::{keychain_self_test, take_keychain_notice};
pub use spaces::{History, Privacy, RoomProfile};
pub use space_cache::{CachedSpaceRooms, set_hierarchy_delay_ms, space_hierarchy_requests};
pub use timeline::{
    format_call_duration, history_requests, pair_call_events, CallPairing, CallSummary, GalleryItem,
    GalleryItemKind, Message, MessageId, MessageKind, OpenTimeline, RawCallEnd, RawCallStart,
    Reaction, ReplyPreview, Shield, StateKind, ThreadSummary,
    TimelineEntry, TimelineHandle, TimelineUpdates,
};
pub use typing::TypingUpdates;
#[cfg(not(target_arch = "wasm32"))]
pub use download::DownloadProgress;
pub use updates::{ReleaseNotes, layout as install_layout, UpdateStatus, clean_up_after_update, installs_updates};
pub use verification::{
    Device, QrImage, VerificationActions, VerificationHandle, VerificationStep, VerificationUpdates,
};

pub use eyeball_im::VectorDiff;
pub use imbl::Vector;
pub use matrix_sdk::ruma::{OwnedDeviceId, OwnedEventId, OwnedRoomId, OwnedRoomOrAliasId, OwnedUserId, RoomId, TransactionId, UserId};

// (Touched to measure the Nix dependency cache, #940: a change of code only.)
