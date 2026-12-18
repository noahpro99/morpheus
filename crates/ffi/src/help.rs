//! Settings > Help & Feedback and the update notice (the desktop's Help page, `update.rs`): the version, the release notes page, the
//! diagnostics a bug report carries, and whether a newer release is out. The wording and rules are `view_model`'s.

use morpheus_view_model::{about, diagnostics, release_notes, settings, updates};

use crate::{FfiError, Morpheus};

/// What the Help page shows first.
#[derive(uniffi::Record)]
pub struct HelpInfo {
    /// "Morpheus 0.2.9".
    pub version_line: String,
    /// This version's release notes on the web.
    pub release_page: String,
    /// The Morpheus space (the "Get help" button opens it in the app).
    pub space_link: String,
}

/// A newer release, as the notice words it.
#[derive(Clone, uniffi::Record)]
pub struct UpdateOffer {
    pub version: String,
    pub headline: String,
    pub detail: String,
    /// Where to get it (the release page).
    pub link: String,
}

#[uniffi::export]
pub fn help_info() -> HelpInfo {
    HelpInfo { version_line: settings::version_line(), release_page: release_notes::release_page(about::VERSION), space_link: about::HELP_SPACE_LINK.to_owned() }
}

impl Morpheus {
    fn phone_report(&self, os: &str, device: &str, verified: Option<bool>) -> diagnostics::Report {
        let account = self.account();
        let (homeserver, device_id) = account.map(|a| (a.homeserver, a.device_id)).unwrap_or_default();
        diagnostics::phone_report(about::VERSION, if cfg!(target_os = "ios") { "iOS" } else { "Android" }, os, device, &homeserver, &device_id, verified)
    }
}

#[uniffi::export]
impl Morpheus {
    /// The diagnostics as text (what "Copy all" puts on the clipboard), for this phone (`os`, `device` as the system names them).
    pub async fn diagnostics_text(&self, os: String, device: String) -> String {
        let verified = match self.session() {
            Ok(session) => session.encryption_status().await.ok().map(|s| s.device_verified),
            Err(_) => None,
        };
        self.phone_report(&os, &device, verified).text()
    }

    /// The page that starts a bug report with the diagnostics filled in.
    pub async fn bug_report_url(&self, os: String, device: String) -> String {
        let report = self.phone_report(&os, &device, None);
        morpheus_core::bug_report_url_with(about::VERSION, &self.dir, &report.text_within(2200))
    }

    /// Whether a newer release than this one is out (the desktop's check; `None` when this is the latest or the feed is unreachable).
    pub async fn check_for_update(&self) -> Result<Option<UpdateOffer>, FfiError> {
        let status = self.session()?.check_for_update(about::VERSION).await?;
        Ok(match status {
            morpheus_core::UpdateStatus::Available { version, url, download } => {
                let offer = updates::Offer { version: version.clone(), url, download };
                // A phone is updated by what installed it: the link is the release page.
                match offer.action(false) {
                    updates::Action::Download(link) => Some(UpdateOffer {
                        version,
                        headline: morpheus_view_model::i18n::tf("Morpheus %{version} is available", &[("version", &offer.version)]),
                        detail: morpheus_view_model::i18n::t(offer.detail(false)),
                        link,
                    }),
                    _ => None,
                }
            }
            _ => None,
        })
    }
}

/// The "What's new" popup of an update (#578): the notes of the version now running, once after an update (a first install only records it).
#[derive(Clone, uniffi::Record)]
pub struct WhatsNew {
    /// "What's new in 0.2.9".
    pub title: String,
    /// The release's notes as plain text (the desktop draws them as rich blocks).
    pub text: String,
    /// The release page.
    pub link: String,
    /// Bullet point summaries for mobile sheets.
    pub bullets: Vec<String>,
}

#[uniffi::export]
impl Morpheus {
    /// Whether the popup is due, and if so its notes (fetched now). `None` when nothing is due or the notes could not be fetched (then it
    /// asks again next time). Marks the version seen only through [`Self::whats_new_seen`].
    pub async fn whats_new(&self, running: Option<String>) -> Result<Option<WhatsNew>, FfiError> {
        let version = running.unwrap_or_else(|| about::VERSION.to_owned());
        let seen = release_notes::seen(&self.dir);
        if seen.is_none() {
            let _ = release_notes::mark_seen(&self.dir, &version);
        }
        if !release_notes::popup_due(seen.as_deref(), &version) {
            return Ok(None);
        }
        let notes = self.session()?.release_notes(&version).await.map_err(|err| crate::FfiError::Failed { reason: err.to_string() })?;
        let blocks = release_notes::blocks(&notes.body);
        let bullets = release_notes::bullet_items(&blocks);
        Ok(Some(WhatsNew {
            title: release_notes::popup_title(&version),
            text: morpheus_view_model::rich::text_of(&blocks),
            link: notes.url.unwrap_or_else(|| release_notes::release_page(&version)),
            bullets,
        }))
    }

    /// The running version's notes as plain text for the Help page (#585): fetched each time it is asked, whatever was seen; an error when they cannot be.
    pub async fn patch_notes(&self, running: Option<String>) -> Result<WhatsNew, FfiError> {
        let version = running.unwrap_or_else(|| about::VERSION.to_owned());
        let notes = self.session()?.release_notes(&version).await.map_err(|err| crate::FfiError::Failed { reason: err.to_string() })?;
        let blocks = release_notes::blocks(&notes.body);
        let bullets = release_notes::bullet_items(&blocks);
        Ok(WhatsNew {
            title: release_notes::popup_title(&version),
            text: morpheus_view_model::rich::text_of(&blocks),
            link: notes.url.unwrap_or_else(|| release_notes::release_page(&version)),
            bullets,
        })
    }

    /// The popup was shown: this version's notes are not offered again.
    pub fn whats_new_seen(&self, running: Option<String>) {
        let version = running.unwrap_or_else(|| about::VERSION.to_owned());
        let _ = release_notes::mark_seen(&self.dir, &version);
    }
}

#[uniffi::export]
impl Morpheus {
    /// The status of a GET through the client the app's own requests use (a test that HTTPS works on this platform).
    pub async fn https_probe(&self, url: String) -> Result<u16, FfiError> {
        self.session()?.https_probe(url).await.map_err(|err| FfiError::Failed { reason: err.to_string() })
    }
}

/// The offline bar's words (translated): one source for the phone's bar and the desktop's.
#[uniffi::export]
pub fn offline_bar_text() -> String {
    morpheus_view_model::i18n::t(morpheus_view_model::offline::BAR).to_string()
}

/// Whether a sync state ("running", "offline", "error", ...) puts the offline bar up.
#[uniffi::export]
pub fn sync_is_offline(state: String) -> bool {
    morpheus_view_model::offline::is_offline(&state)
}

/// The offline bar's rule (#605), one per app window: fed the sync state while the app is in front, it says whether the bar is up (only after
/// the sync has failed for a few seconds in a row; coming back to the app starts that wait again).
#[derive(uniffi::Object)]
pub struct OfflineWatch(std::sync::Mutex<morpheus_view_model::offline::Watch>);

#[uniffi::export]
impl OfflineWatch {
    #[uniffi::constructor]
    pub fn new() -> std::sync::Arc<Self> {
        std::sync::Arc::new(Self(std::sync::Mutex::default()))
    }

    /// Whether the bar is up at `now_ms` (any clock) for this sync state.
    pub fn sample(&self, state: String, now_ms: u64) -> bool {
        self.0.lock().map(|mut watch| watch.sample(&state, now_ms)).unwrap_or(false)
    }

    /// The app came to the front.
    pub fn resumed(&self, now_ms: u64) {
        if let Ok(mut watch) = self.0.lock() {
            watch.resumed(now_ms);
        }
    }
}

#[uniffi::export]
impl Morpheus {
    /// The app came to the front: start the sync at once if it stopped meanwhile.
    pub async fn resume_sync(&self) -> Result<(), FfiError> {
        self.session()?.resume_sync().await.map_err(|err| FfiError::Failed { reason: err.to_string() })
    }
}

/// Whether a sync state is a failing one (the offline bar's clock only runs then).
#[uniffi::export]
pub fn sync_state_is_offline(state: String) -> bool {
    morpheus_view_model::offline::is_offline(&state)
}

/// Only in builds for the tests (the `test-hooks` feature; the debug bridge and the live tests use it, a shipped app has none of it).
#[cfg(feature = "test-hooks")]
#[uniffi::export]
impl Morpheus {
    /// Hold the sync back (what is sent still goes out) until [`Self::continue_sync`].
    pub async fn pause_sync(&self) -> Result<(), FfiError> {
        self.session()?.hold_sync().await.map_err(|err| FfiError::Failed { reason: err.to_string() })
    }

    /// Ends [`Self::pause_sync`].
    pub async fn continue_sync(&self) -> Result<(), FfiError> {
        self.session()?.release_sync().await.map_err(|err| FfiError::Failed { reason: err.to_string() })
    }
}
