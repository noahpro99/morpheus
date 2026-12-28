use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use matrix_sdk::{
    Client, ThreadingSupport,
    ruma::api::client::{
        account::register,
        session::get_login_types::v3::LoginType,
        uiaa::{AuthData, AuthType, Dummy, EmailUserIdentifier, UserIdentifier},
    },
    store::RoomLoadSettings,
};
use matrix_sdk_ui::sync_service::SyncService;
use tracing::{info, warn};

use crate::{
    Core, CoreFuture, Error, OwnedUserId, Result,
    session_store::{self, STORE_DIR, StoredSession},
};

/// What other apps' device lists call a sign-in: the app and the system
/// it runs on.
pub(crate) fn device_name() -> &'static str {
    if cfg!(target_os = "android") {
        "Morpheus Android"
    } else if cfg!(target_os = "ios") {
        "Morpheus iOS"
    } else if cfg!(target_os = "macos") {
        "Morpheus macOS"
    } else if cfg!(target_os = "windows") {
        "Morpheus Windows"
    } else {
        "Morpheus Linux"
    }
}

/// The name devices signed in before got (now `device_name`).
const OLD_DEVICE_NAME: &str = "Morpheus";

/// Credentials for a password login.
#[derive(Debug, Clone)]
pub struct LoginRequest {
    pub homeserver: String,
    pub username: String,
    pub password: String,
}

/// A logged-in user with a running sync loop.
#[derive(Clone)]
pub struct Session {
    pub(crate) core: Core,
    pub(crate) client: Client,
    pub(crate) sync: Arc<SyncService>,
    /// Syncing is wanted: false once suspended or signed out, so the
    /// watchdog (`keep_syncing`) leaves a deliberate stop alone.
    pub(crate) syncing: Arc<AtomicBool>,
    /// The account's folder (see `accounts.rs`).
    pub dir: PathBuf,
    /// This device can scan QR codes (a camera the app can read): verification
    /// offers to scan the other device's code. See `set_can_scan_qr`.
    pub(crate) can_scan_qr: Arc<std::sync::atomic::AtomicBool>,
    /// Per-server `/hierarchy` cache ("More channels"), in memory and on disk.
    pub(crate) space_rooms_cache: Arc<crate::space_cache::SpaceRoomsCache>,
}

/// What of a signed-in account outlives its [`Session`] values: see `Core::live_parts`.
#[derive(Clone)]
pub(crate) struct LiveParts {
    client: Client,
    sync: Arc<SyncService>,
    syncing: Arc<AtomicBool>,
    can_scan_qr: Arc<std::sync::atomic::AtomicBool>,
    space_rooms_cache: Arc<crate::space_cache::SpaceRoomsCache>,
}

/// Which sign-in methods a homeserver offers.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LoginFlows {
    pub password: bool,
    pub sso: bool,
}

impl Core {
    /// Restore the previous session, if there is one. Credentials come from
    /// the session store (OS keyring, or an encrypted file); a plaintext
    /// `session.json` from older builds is migrated in on the way.
    pub fn restore_session(&self) -> CoreFuture<Option<Session>> {
        let core = self.clone();
        self.run(async move {
            let blocking = core.clone();
            let (dir, stored) =
                crate::rt::spawn_blocking(move || -> Result<(PathBuf, Option<StoredSession>)> {
                    let kind = blocking.session_store_kind();
                    // Older builds kept a plaintext session in the data dir.
                    let root = blocking.data_dir();
                    session_store::migrate_legacy_session(
                        root,
                        session_store::resolve(root, kind).as_ref(),
                    )?;
                    blocking.merge_duplicates();
                    let dir = blocking.active_account_dir();
                    let stored = session_store::resolve(&dir, kind).load()?;
                    Ok((dir, stored))
                })
                .await??;
            let Some(stored) = stored else {
                return Ok(None);
            };

            // Signed in earlier in this run: carry on with it (#339).
            if let Some(live) = core.live_parts(&dir)
                && live.client.user_id() == Some(&stored.session.meta.user_id)
            {
                live.syncing.store(true, Ordering::Relaxed);
                live.sync.start().await;
                info!("switched back to a signed-in account");
                return Ok(Some(Session {
                    core: core.clone(),
                    client: live.client,
                    sync: live.sync,
                    syncing: live.syncing,
                    dir,
                    can_scan_qr: live.can_scan_qr,
                    space_rooms_cache: live.space_rooms_cache,
                }));
            }

            let client = match restore_client(&dir, &stored).await {
                Ok(client) => client,
                Err(err) if is_store_unreadable(&err) => {
                    return Err(set_aside(&core, &dir, &stored, &err).await);
                }
                Err(err) => return Err(err),
            };
            info!(user = %client.user_id().map(ToString::to_string).unwrap_or_default(), "restored session");

            let session = Session::start(core.clone(), client.clone(), dir).await?;
            // Signed in before the app did this at sign-in: an account still
            // without a cross-signing identity gets it from this device now.
            let renamer = client.clone();
            core.spawn(async move { first_device(&client, None).await });
            core.spawn(async move { rename_old_device(&renamer).await });
            Ok(Some(session))
        })
    }

    /// Ask a homeserver which login methods it supports. Resolves the
    /// server name through `.well-known` like a login would. No local
    /// store is made for it: it is asked as you type, and a store each would
    /// leave files open (#339).
    pub fn login_flows(&self, homeserver: String) -> CoreFuture<LoginFlows> {
        self.run(async move {
            let probe = async {
                let client = tls_roots(Client::builder())
                    .server_name_or_homeserver_url(&homeserver)
                    .build()
                    .await?;
                let types = client.matrix_auth().get_login_types().await?;
                let mut flows = LoginFlows::default();
                for flow in types.flows {
                    match flow {
                        LoginType::Password(_) => flows.password = true,
                        LoginType::Sso(_) => flows.sso = true,
                        _ => {}
                    }
                }
                Ok(flows)
            };
            // The sign-in page keeps the username and password behind the answer (#812): a server that accepts the
            // connection and never answers must not leave it without a way in. Give up, and let the page fall back
            // to the password form as it does when the question fails.
            match crate::rt::timeout(std::time::Duration::from_secs(15), probe).await {
                Ok(answer) => answer,
                Err(_) => {
                    warn!(%homeserver, "the homeserver did not answer the login flows in time");
                    Err(Error::Unanswered)
                }
            }
        })
    }

    /// The picture of the homeserver's single sign-on provider (`m.login.sso` `identity_providers[].icon`, an mxc URI), when it lists
    /// one (#818). Best effort: None when there is none or it cannot be fetched without an account. Resolves the server name through
    /// `.well-known` like a login would.
    pub fn login_provider_icon(&self, homeserver: String) -> CoreFuture<Option<Vec<u8>>> {
        self.run(async move {
            let probe = async {
                let client = tls_roots(Client::builder()).server_name_or_homeserver_url(&homeserver).build().await.ok()?;
                let types = client.matrix_auth().get_login_types().await.ok()?;
                let icon = types.flows.into_iter().find_map(|flow| match flow {
                    LoginType::Sso(sso) => sso.identity_providers.into_iter().find_map(|idp| idp.icon),
                    _ => None,
                })?;
                let (server, media) = icon.parts().ok()?;
                let url = format!("{}_matrix/media/v3/download/{server}/{media}", client.homeserver().as_str().trim_end_matches('/').to_owned() + "/");
                fetch_image(client.http_client(), &url).await
            };
            Ok(crate::rt::timeout(std::time::Duration::from_secs(10), probe).await.ok().flatten())
        })
    }

    /// The picture a web server shows for itself: its `/favicon.ico` (#818). Best effort, None when there is none.
    pub fn server_favicon(&self, server: String) -> CoreFuture<Option<Vec<u8>>> {
        self.run(async move {
            let probe = async {
                let host = server.trim().trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/');
                if host.is_empty() || host.contains(['/', ' ']) {
                    return None;
                }
                let client = tls_roots(Client::builder()).server_name_or_homeserver_url(&server).build().await.ok()?;
                fetch_image(client.http_client(), &format!("https://{host}/favicon.ico")).await
            };
            Ok(crate::rt::timeout(std::time::Duration::from_secs(10), probe).await.ok().flatten())
        })
    }

    /// Log in with a password and persist the resulting session.
    ///
    /// `username` may be a localpart, a full Matrix ID, or the account's
    /// email address.
    pub fn login(&self, request: LoginRequest) -> CoreFuture<Session> {
        let core = self.clone();
        self.run(async move {
            let dir = new_account_dir(&core).await?;
            let (client, passphrase) = fresh_client(&dir, &request.homeserver).await?;
            let auth = client.matrix_auth();
            let login = if is_email(&request.username) {
                let email =
                    UserIdentifier::Email(EmailUserIdentifier::new(request.username.clone()));
                auth.login_identifier(email, &request.password)
            } else {
                auth.login_username(&request.username, &request.password)
            };
            if let Err(err) = login.initial_device_display_name(device_name()).await {
                abandon(&core, client, &dir).await;
                return Err(err.into());
            }
            info!(user = %request.username, "logged in with password");

            let session = persist_and_start(
                core.clone(),
                client.clone(),
                request.homeserver,
                passphrase,
                dir,
            )
            .await?;
            // A brand-new account: this device becomes its first verified one.
            let password = request.password;
            core.spawn(async move { first_device(&client, Some(password)).await });
            Ok(session)
        })
    }

    /// Create an account on `request.homeserver` with `request.username` and `request.password`, and sign in to it (#768). Works
    /// where registration needs nothing more than a username and password (the dummy stage); otherwise it fails with
    /// [`Error::RegistrationNeedsMore`], and with [`Error::RegistrationDisabled`] where the server has registration off.
    pub fn register(&self, request: LoginRequest) -> CoreFuture<Session> {
        let core = self.clone();
        self.run(async move {
            let dir = new_account_dir(&core).await?;
            let (client, passphrase) = fresh_client(&dir, &request.homeserver).await?;
            let make = || {
                let mut body = register::v3::Request::new();
                body.username = Some(request.username.clone());
                body.password = Some(request.password.clone());
                body.initial_device_display_name = Some(device_name().to_owned());
                body
            };
            let auth = client.matrix_auth();
            let mut outcome = auth.register(make()).await;
            if let Err(err) = &outcome
                && let Some(info) = err.as_uiaa_response()
            {
                let simple = info
                    .flows
                    .iter()
                    .any(|flow| flow.stages.iter().all(|stage| *stage == AuthType::Dummy));
                if simple {
                    let mut dummy = Dummy::new();
                    dummy.session = info.session.clone();
                    let mut body = make();
                    body.auth = Some(AuthData::Dummy(dummy));
                    outcome = auth.register(body).await;
                } else {
                    abandon(&core, client, &dir).await;
                    return Err(Error::RegistrationNeedsMore);
                }
            }
            if let Err(err) = outcome {
                abandon(&core, client, &dir).await;
                let disabled = err.client_api_error_kind().is_some_and(|kind| {
                    matches!(kind, matrix_sdk::ruma::api::error::ErrorKind::Forbidden { .. })
                });
                return Err(if disabled { Error::RegistrationDisabled } else { err.into() });
            }
            info!(user = %request.username, "created an account");
            let session =
                persist_and_start(core.clone(), client.clone(), request.homeserver, passphrase, dir).await?;
            let password = request.password;
            core.spawn(async move { first_device(&client, Some(password)).await });
            Ok(session)
        })
    }

    /// Finish a single sign-on that came back with a login token (the
    /// phones' SSO, started with [`Core::sso_url`]).
    pub fn login_with_token(&self, homeserver: String, token: String) -> CoreFuture<Session> {
        let core = self.clone();
        self.run(async move {
            let dir = new_account_dir(&core).await?;
            let (client, passphrase) = fresh_client(&dir, &homeserver).await?;
            let signed_in = client
                .matrix_auth()
                .login_token(&token)
                .initial_device_display_name(device_name())
                .await;
            if let Err(err) = signed_in {
                abandon(&core, client, &dir).await;
                return Err(err.into());
            }
            info!("logged in with a single sign-on token");
            let session =
                persist_and_start(core.clone(), client.clone(), homeserver, passphrase, dir)
                    .await?;
            core.spawn(async move { first_device(&client, None).await });
            Ok(session)
        })
    }

    /// The homeserver's single sign-on page URL for a custom `redirect_url`
    /// (e.g. `morpheus://sso` on mobile, or `http://127.0.0.1:<port>` on
    /// desktop): open it in a browser; it sends `?loginToken=` back to
    /// `redirect_url`, which finishes with [`Core::login_with_token`].
    /// Unlike [`Core::login_sso`], no loopback server is started: Android
    /// freezes a backgrounded app, which would stall a `127.0.0.1` redirect
    /// (#686), so callers pick a redirect the app itself receives.
    pub fn sso_url(&self, homeserver: String, redirect_url: String) -> CoreFuture<String> {
        self.run(async move {
            // No local store is made for the probe (see `login_flows`, #339).
            let client = tls_roots(Client::builder())
                .server_name_or_homeserver_url(&homeserver)
                .build()
                .await?;
            ensure_sso(&client).await?;
            let url = client.matrix_auth().get_sso_login_url(&redirect_url, None).await?;
            Ok(url)
        })
    }

    /// Log in through the homeserver's single sign-on page. Opens the
    /// system browser and waits for it to redirect back to a loopback port.
    ///
    /// `open_url` shows the sign-in page; `None` uses the desktop's default
    /// opener (Android has none a Rust process can use).
    pub fn login_sso(
        &self,
        homeserver: String,
        open_url: Option<UrlOpener>,
    ) -> CoreFuture<Session> {
        let core = self.clone();
        self.run(async move {
            let dir = new_account_dir(&core).await?;
            let (client, passphrase) = fresh_client(&dir, &homeserver).await?;
            // A server that no longer offers it: say so now, not after a browser tab that never finishes (#768).
            if let Err(err) = ensure_sso(&client).await {
                abandon(&core, client, &dir).await;
                return Err(err);
            }
            let signed_in = client
                .matrix_auth()
                .login_sso(|url| async move {
                    info!(%url, "opening browser for single sign-on");
                    match &open_url {
                        Some(open) => open(&url),
                        None => open::that_detached(&url),
                    }
                    .map_err(|err| matrix_sdk::Error::UnknownError(Box::new(err)))
                })
                .initial_device_display_name(device_name())
                .await;
            if let Err(err) = signed_in {
                abandon(&core, client, &dir).await;
                return Err(err.into());
            }
            info!("logged in with single sign-on");

            let session =
                persist_and_start(core.clone(), client.clone(), homeserver, passphrase, dir)
                    .await?;
            core.spawn(async move { first_device(&client, None).await });
            Ok(session)
        })
    }
}

/// Fails with [`Error::SsoUnsupported`] unless the server's login types include single sign-on.
async fn ensure_sso(client: &Client) -> Result<()> {
    let types = client.matrix_auth().get_login_types().await?;
    if types.flows.iter().any(|flow| matches!(flow, LoginType::Sso(_))) {
        Ok(())
    } else {
        Err(Error::SsoUnsupported)
    }
}

fn is_email(username: &str) -> bool {
    !username.starts_with('@') && username.contains('@') && username.contains('.')
}

/// A client for an account that is not logged in yet. Wipes any store left
/// behind by a previous account so the SDK does not refuse the new one.
async fn fresh_client(data_dir: &Path, homeserver: &str) -> Result<(Client, Option<String>)> {
    let store = data_dir.join(STORE_DIR);
    if crate::fs::nonblocking::try_exists(&store)
        .await
        .unwrap_or(false)
    {
        crate::fs::nonblocking::remove_dir_all(&store).await?;
    }
    let client = build_client(data_dir, homeserver, None).await?;
    Ok((client, None))
}

/// An account whose local store cannot be decrypted (its passphrase is not
/// the one it was made with): nothing in it can be read, and the device's
/// encryption keys are in it. Move it aside, sign that device out on the
/// server (best effort: its keys are gone), forget its credentials, and ask
/// for a fresh sign-in instead of failing at every start.
async fn set_aside(core: &Core, dir: &Path, stored: &StoredSession, err: &Error) -> Error {
    let user = stored.session.meta.user_id.to_string();
    warn!(%user, %err, "local store unreadable; setting it aside");
    let stamp = crate::rt::SystemTime::now()
        .duration_since(crate::rt::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default();
    let _ = crate::fs::nonblocking::rename(
        dir.join(STORE_DIR),
        dir.join(format!("{STORE_DIR}.unreadable-{stamp}")),
    )
    .await;
    if let Ok(client) = tls_roots(Client::builder())
        .server_name_or_homeserver_url(&stored.homeserver)
        .build()
        .await
        && client
            .matrix_auth()
            .restore_session(stored.session.clone(), RoomLoadSettings::default())
            .await
            .is_ok()
    {
        let _ = client.logout().await;
    }
    let (blocking, account_dir) = (core.clone(), dir.to_path_buf());
    let _ = crate::rt::spawn_blocking(move || -> Result<()> {
        session_store::resolve(&account_dir, blocking.session_store_kind()).clear()?;
        let next = blocking.active_account_dir();
        crate::accounts::write_active(blocking.data_dir(), &blocking.account_key(&next))
    })
    .await;
    Error::Other(format!(
        "Morpheus could not open its saved data for {user}, so it was set aside: sign in again."
    ))
}

/// A sign-in that failed: drop the fresh store it made (and its folder, if
/// it was a new one), so the folder can take the next sign-in.
async fn abandon(core: &Core, client: Client, dir: &Path) {
    drop(client);
    let _ = crate::fs::nonblocking::remove_dir_all(dir.join(STORE_DIR)).await;
    if dir != core.data_dir() {
        let _ = crate::fs::nonblocking::remove_dir_all(dir).await;
    }
}

/// Blocking-safe: the folder a new sign-in goes into (see `accounts.rs`).
pub(crate) async fn new_account_dir(core: &Core) -> Result<PathBuf> {
    let core = core.clone();
    crate::rt::spawn_blocking(move || core.free_account_dir()).await?
}

pub(crate) async fn persist_and_start(
    core: Core,
    client: Client,
    homeserver: String,
    store_passphrase: Option<String>,
    dir: PathBuf,
) -> Result<Session> {
    let session = client.matrix_auth().session().ok_or(Error::NoSession)?;
    let stored = StoredSession {
        homeserver,
        session,
        store_passphrase,
    };
    let kind = core.session_store_kind();
    let (blocking, account_dir) = (core.clone(), dir.clone());
    crate::rt::spawn_blocking(move || -> Result<()> {
        session_store::resolve(&account_dir, kind).save(&stored)?;
        // The account just signed in is the one to restore next time.
        crate::accounts::write_active(blocking.data_dir(), &blocking.account_key(&account_dir))?;
        // Signing in to an account already listed replaces it (#337).
        blocking.drop_duplicates_of(&account_dir);
        Ok(())
    })
    .await??;
    Session::start(core, client, dir).await
}

async fn build_client(
    data_dir: &Path,
    homeserver: &str,
    passphrase: Option<&str>,
) -> Result<Client> {
    Ok(with_store(
        tls_roots(Client::builder())
            .http_client(session_http_client())
            .request_config(matrix_sdk::config::RequestConfig::new().retry_limit(REQUEST_RETRIES))
            // Accepts "matrix.org" or a full URL and follows `.well-known`.
            .server_name_or_homeserver_url(homeserver),
        &data_dir.join(STORE_DIR),
        passphrase,
    )
    .with_threading_support(ThreadingSupport::Enabled {
        with_subscriptions: false,
    })
    // A message this device can't decrypt asks the key backup for its
    // key (as Element X does). The SDK's default never asks, so after
    // the recovery key, history from before the device stayed locked.
    // Backups and cross-signing are still set up by the app's prompts.
    .with_encryption_settings(matrix_sdk::encryption::EncryptionSettings {
        auto_enable_cross_signing: false,
        backup_download_strategy:
            matrix_sdk::encryption::BackupDownloadStrategy::AfterDecryptionFailure,
        auto_enable_backups: false,
    })
    .build()
    .await?)
}

/// Try opening an existing account. Tries plaintext (no passphrase) first. If
/// that fails and the account has a stored passphrase (from an encrypted legacy
/// store), falls back to opening with the stored passphrase.
async fn restore_client(dir: &Path, stored: &StoredSession) -> Result<Client> {
    match try_restore_client(dir, &stored.homeserver, None, &stored.session).await {
        Ok(client) => Ok(client),
        Err(plain_err) => {
            if let Some(passphrase) = stored.store_passphrase.as_deref().filter(|s| !s.is_empty()) {
                tracing::debug!(%plain_err, "opening with plaintext failed; falling back to stored passphrase");
                try_restore_client(dir, &stored.homeserver, Some(passphrase), &stored.session).await
            } else {
                Err(plain_err)
            }
        }
    }
}

async fn try_restore_client(
    dir: &Path,
    homeserver: &str,
    passphrase: Option<&str>,
    session: &matrix_sdk::authentication::matrix::MatrixSession,
) -> Result<Client> {
    let client = build_client(dir, homeserver, passphrase).await?;
    client
        .matrix_auth()
        .restore_session(session.clone(), RoomLoadSettings::default())
        .await?;
    Ok(client)
}

fn is_store_unreadable(err: &Error) -> bool {
    let msg = err.to_string();
    msg.contains("store cipher")
        || msg.contains("MismatchedAccount")
        || msg.contains("mismatched account")
        || msg.contains("account loaded from the crypto store does not match")
        || msg.contains("unpickl")
}

/// Longest wait between attempts to restart a failed sync.
const SYNC_RETRY_MAX: std::time::Duration = std::time::Duration::from_secs(30);

/// Syncing stops for good on an error the offline mode does not cover (and
/// before it existed, on any lost connection: a phone then showed no new
/// messages until the app was restarted). Start it again, backing off,
/// for as long as the session wants it.
async fn keep_syncing(client: Client, sync: std::sync::Weak<SyncService>, syncing: Arc<AtomicBool>) {
    use matrix_sdk_ui::sync_service::State;
    let Some(mut states) = sync.upgrade().map(|sync| sync.state()) else {
        return;
    };
    let mut wait = std::time::Duration::from_secs(1);
    while let Some(state) = states.next().await {
        match state {
            State::Running => {
                wait = std::time::Duration::from_secs(1);
                // A send that failed for want of a network switched its room's queue off after a few tries, and only the app can switch
                // it on again: the server answers, so what waits goes (and what was left unsent by a run that ended is reloaded).
                client.send_queue().set_enabled(true).await;
            }
            State::Error(_) | State::Terminated if syncing.load(Ordering::Relaxed) => {
                warn!(?state, ?wait, "sync stopped; starting it again");
                crate::rt::sleep(wait).await;
                wait = (wait * 2).min(SYNC_RETRY_MAX);
                let Some(sync) = sync.upgrade() else { return };
                if syncing.load(Ordering::Relaxed) {
                    sync.start().await;
                }
            }
            State::Offline => info!("offline; syncing resumes when the server answers"),
            _ => {}
        }
    }
}

impl Session {
    pub(crate) async fn start(core: Core, client: Client, dir: PathBuf) -> Result<Self> {
        // Offline mode: a failed sync waits for the server to answer again
        // and carries on by itself.
        let sync = Arc::new(
            SyncService::builder(client.clone())
                .with_offline_mode()
                .build()
                .await?,
        );
        sync.start().await;
        // A device that has the account key seals what is still in plaintext (#195).
        {
            let (client, dir) = (client.clone(), dir.clone());
            core.spawn(async move { crate::private_data::settle_logged(&client, &dir).await });
        }
        let syncing = Arc::new(AtomicBool::new(true));
        core.spawn(keep_syncing(client.clone(), Arc::downgrade(&sync), syncing.clone()));
        let can_scan_qr = Arc::<std::sync::atomic::AtomicBool>::default();
        let space_rooms_cache = Arc::new(crate::space_cache::SpaceRoomsCache::load(&dir));
        // Invalidate a space's cached hierarchy whenever its `m.space.child`
        // state changes so the next read or open refreshes in the background.
        {
            let cache = space_rooms_cache.clone();
            client.add_event_handler(
                move |_ev: matrix_sdk::ruma::events::SyncStateEvent<
                    matrix_sdk::ruma::events::space::child::SpaceChildEventContent,
                >,
                      room: matrix_sdk::Room| {
                    let cache = cache.clone();
                    async move {
                        cache.invalidate(room.room_id());
                    }
                },
            );
        }
        core.keep_live(
            dir.clone(),
            LiveParts {
                client: client.clone(),
                sync: sync.clone(),
                syncing: syncing.clone(),
                can_scan_qr: can_scan_qr.clone(),
                space_rooms_cache: space_rooms_cache.clone(),
            },
        );
        Ok(Self {
            core,
            client,
            sync,
            syncing,
            dir,
            can_scan_qr,
            space_rooms_cache,
        })
    }

    pub fn user_id(&self) -> Option<OwnedUserId> {
        self.client.user_id().map(ToOwned::to_owned)
    }

    /// The account's directory.
    pub fn dir(&self) -> &std::path::Path {
        &self.dir
    }

    /// This device's ID.
    pub fn device_id(&self) -> Option<String> {
        self.client.device_id().map(ToString::to_string)
    }

    /// What the sync service is doing now ("running", "offline", ...), for
    /// the diagnostics.
    pub fn sync_state(&self) -> String {
        format!("{:?}", self.sync.state().get()).to_lowercase()
    }

    pub fn homeserver(&self) -> String {
        self.client.homeserver().to_string()
    }

    /// Stop syncing but stay signed in, before switching to another account.
    pub fn suspend(&self) -> CoreFuture<()> {
        let sync = self.sync.clone();
        self.syncing.store(false, Ordering::Relaxed);
        self.core.run(async move {
            sync.stop().await;
            Ok(())
        })
    }

    /// Stop syncing, invalidate the access token and forget the stored
    /// session. Another stored account, if any, becomes the active one.
    pub fn logout(self) -> CoreFuture<()> {
        let Self {
            core,
            client,
            sync,
            syncing,
            dir,
            can_scan_qr: _,
            space_rooms_cache: _,
        } = self;
        syncing.store(false, Ordering::Relaxed);
        let runner = core.clone();
        core.forget_live(&dir);
        runner.run(async move {
            sync.stop().await;
            client.logout().await?;
            let kind = core.session_store_kind();
            let account_dir = dir.clone();
            crate::rt::spawn_blocking(move || session_store::resolve(&account_dir, kind).clear())
                .await??;
            // Drop the account's local data too, so another account can sign in cleanly.
            let _ = crate::fs::nonblocking::remove_dir_all(dir.join(STORE_DIR)).await;
            if dir != core.data_dir() {
                let _ = crate::fs::nonblocking::remove_dir_all(&dir).await;
            }
            crate::rt::spawn_blocking(move || {
                let next = core.active_account_dir();
                crate::accounts::write_active(core.data_dir(), &core.account_key(&next))
            })
            .await??;
            Ok(())
        })
    }
}

impl PartialEq for Session {
    /// Two handles are "the same session" when they are the same user on the same device.
    fn eq(&self, other: &Self) -> bool {
        self.client.session_meta() == other.client.session_meta()
    }
}

/// A `reqwest` client builder for the requests the app makes itself (the update check, the patch notes, the public room directories, file
/// downloads): on Android it checks against the Mozilla roots like the Matrix client does ([`tls_roots`]), because the default verifier panics
/// there on the first HTTPS request ("Expect rustls-platform-verifier to be initialized"). Every client of ours is built from this.
pub(crate) fn http_builder() -> matrix_sdk::reqwest::ClientBuilder {
    let builder = matrix_sdk::reqwest::Client::builder();
    #[cfg(target_os = "android")]
    {
        let roots: Vec<_> = webpki_root_certs::TLS_SERVER_ROOT_CERTS
            .iter()
            .filter_map(|der| matrix_sdk::reqwest::Certificate::from_der(der).ok())
            .collect();
        return builder.tls_certs_only(roots);
    }
    #[cfg(not(target_os = "android"))]
    builder
}

/// How long an idle connection may stay in the pool (#1005): shorter than the idle timeouts of the NATs and proxies a phone sits behind, so a request
/// never goes out on a connection the network already dropped (the "error sending request" of a typing notice after a pause or a resume).
pub(crate) const POOL_IDLE: std::time::Duration = std::time::Duration::from_secs(20);

/// TCP keep-alive probes, which find a connection a network change killed.
pub(crate) const TCP_KEEPALIVE: std::time::Duration = std::time::Duration::from_secs(30);

/// A request that fails to connect is tried again this many times, with the SDK's short backoff, then fails: a typing notice or a receipt that
/// cannot be sent is not worth minutes of retrying (the SDK's default retries a quarter of an hour).
pub(crate) const REQUEST_RETRIES: usize = 3;

/// The HTTP client of a signed-in session: the SDK's own settings, with the pool and keep-alive above.
pub(crate) fn session_http_client() -> matrix_sdk::reqwest::Client {
    http_builder()
        .user_agent("matrix-rust-sdk")
        .min_tls_version(matrix_sdk::reqwest::tls::Version::TLS_1_2)
        .pool_idle_timeout(POOL_IDLE)
        .tcp_keepalive(TCP_KEEPALIVE)
        .build()
        .unwrap_or_default()
}

/// A client with no particular timeouts (see [`http_builder`]).
pub(crate) fn http_client() -> matrix_sdk::reqwest::Client {
    http_builder().build().unwrap_or_default()
}


/// What a picture fetched before sign-in may weigh.
const MAX_PUBLIC_PICTURE: usize = 512 * 1024;

/// A picture from `url` with no account: None unless it answered with an image of a sensible size.
pub(crate) async fn fetch_image(http: &matrix_sdk::reqwest::Client, url: &str) -> Option<Vec<u8>> {
    let response = http.get(url).send().await.ok()?.error_for_status().ok()?;
    let is_image = response
        .headers()
        .get(matrix_sdk::reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("image/"));
    if !is_image || response.content_length().is_some_and(|len| len as usize > MAX_PUBLIC_PICTURE) {
        return None;
    }
    let bytes = response.bytes().await.ok()?;
    (!bytes.is_empty() && bytes.len() <= MAX_PUBLIC_PICTURE).then(|| bytes.to_vec())
}

/// How server certificates are checked. The default is the platform's own
/// verifier, which on Android needs a JNI and Kotlin setup the app does not
/// ship: every HTTPS request panicked ("expect rustls-platform-verifier to be
/// installed"). Android builds check against the Mozilla root list instead,
/// so certificates only the phone's own store trusts (a company CA) are not
/// accepted there.
fn tls_roots(builder: matrix_sdk::ClientBuilder) -> matrix_sdk::ClientBuilder {
    #[cfg(target_os = "android")]
    {
        let roots = webpki_root_certs::TLS_SERVER_ROOT_CERTS
            .iter()
            .filter_map(|der| matrix_sdk::reqwest::Certificate::from_der(der).ok())
            .collect();
        builder
            .disable_built_in_root_certificates()
            .add_root_certificates(roots)
    }
    #[cfg(not(target_os = "android"))]
    builder
}

/// Shows a URL in the user's browser. Platforms supply one where the
/// desktop opener does not work (Android, through an intent).
pub type UrlOpener = std::sync::Arc<dyn Fn(&str) -> std::io::Result<()> + Send + Sync>;

/// What a push notification can show for one message: who, where, what.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationPreview {
    pub sender: String,
    pub room: String,
    pub body: String,
    /// Just two people in the room: notified like a DM, by name.
    pub is_dm: bool,
    pub is_mention: bool,
    /// A ring: someone calling (MSC4075).
    pub is_call: bool,
    /// The event has nothing to show (call membership, other state, reactions...): no notification at all (#1063).
    pub hidden: bool,
    /// The sender's picture, for the notification's icon.
    pub sender_avatar: Option<crate::Media>,
    /// The photo, when the message is one.
    pub image: Option<crate::Media>,
    /// Server (space) name if this room belongs to one.
    pub server: Option<String>,
    /// Server (space) icon media if available.
    pub server_icon: Option<crate::Media>,
}

/// Whether a pushed event of this type is something to notify about: a message, a sticker, a poll, an undecryptable
/// message (shown as "New message"), or a ring. Call membership (someone joining or leaving a voice channel), other state
/// events, reactions and the like have no words, so they never notify (#1063).
pub fn notice_event_shows(event_type: &str) -> bool {
    crate::calls::is_ring(event_type)
        || matches!(
            event_type,
            "m.room.message" | "m.room.encrypted" | "m.sticker" | "m.poll.start" | "org.matrix.msc3381.poll.start"
        )
}

impl NotificationPreview {
    /// A push with nothing to show.
    pub fn hidden() -> Self {
        Self { sender: String::new(), room: String::new(), body: String::new(), is_dm: false, is_mention: false, is_call: false, hidden: true, sender_avatar: None, image: None, server: None, server_icon: None }
    }
}

impl Core {
    /// Decline the ring `event_id` in `room_id` with the app closed (the
    /// phone's Decline, the process started only by the ring's push): the
    /// saved session signs in for this one encrypted send. `false` when
    /// nobody is signed in or the room isn't known here.
    pub fn decline_ring(&self, room_id: String, event_id: String) -> CoreFuture<bool> {
        let core = self.clone();
        self.run(async move {
            use matrix_sdk::ruma::events::rtc::decline::RtcDeclineEventContent;
            let room_id: crate::OwnedRoomId = room_id
                .parse()
                .map_err(|_| Error::Other(format!("not a room id: {room_id}")))?;
            let event_id: matrix_sdk::ruma::OwnedEventId = event_id
                .parse()
                .map_err(|_| Error::Other(format!("not an event id: {event_id}")))?;
            let blocking = core.clone();
            let (dir, stored) =
                crate::rt::spawn_blocking(move || -> Result<(PathBuf, Option<StoredSession>)> {
                    let dir = blocking.active_account_dir();
                    let stored =
                        session_store::resolve(&dir, blocking.session_store_kind()).load()?;
                    Ok((dir, stored))
                })
                .await??;
            let Some(stored) = stored else {
                return Ok(false);
            };
            let client = restore_client(&dir, &stored).await?;
            let Some(room) = client.get_room(&room_id) else {
                return Ok(false);
            };
            room.send(RtcDeclineEventContent::new(event_id)).await?;
            Ok(true)
        })
    }

    /// Fetch and decrypt one pushed message for its notification, without
    /// starting the app's sync: for a push that arrives while the app is
    /// closed. Uses the SDK's notification client, which takes a cross-process
    /// lock on the account's stores. `None` when there is nothing to show
    /// (filtered out by push rules, redacted, not found).
    pub fn preview_notification(
        &self,
        room_id: String,
        event_id: String,
    ) -> CoreFuture<Option<NotificationPreview>> {
        let core = self.clone();
        self.run(async move {
            use matrix_sdk::ruma::events::room::message::MessageType;
            use matrix_sdk::ruma::events::{
                AnySyncMessageLikeEvent, AnySyncTimelineEvent, SyncMessageLikeEvent,
            };
            use matrix_sdk_ui::notification_client::{
                NotificationClient, NotificationEvent, NotificationProcessSetup, NotificationStatus,
            };
            let room_id: crate::OwnedRoomId = room_id
                .parse()
                .map_err(|_| Error::Other(format!("not a room id: {room_id}")))?;
            let event_id: matrix_sdk::ruma::OwnedEventId = event_id
                .parse()
                .map_err(|_| Error::Other(format!("not an event id: {event_id}")))?;

            let blocking = core.clone();
            let (dir, stored) =
                crate::rt::spawn_blocking(move || -> Result<(PathBuf, Option<StoredSession>)> {
                    let dir = blocking.active_account_dir();
                    let stored =
                        session_store::resolve(&dir, blocking.session_store_kind()).load()?;
                    Ok((dir, stored))
                })
                .await??;
            let Some(stored) = stored else {
                return Ok(None);
            };
            let client = restore_client(&dir, &stored).await?;
            let notifications = NotificationClient::new(
                client.clone(),
                NotificationProcessSetup::MultipleProcesses,
            )
            .await
            .map_err(|err| Error::Other(format!("notification client: {err}")))?;
            let status = notifications
                .get_notification(&room_id, &event_id)
                .await
                .map_err(|err| Error::Other(format!("fetching the notification: {err}")))?;
            let item = match status {
                NotificationStatus::Event(item) => item,
                // The push rules say this event does not notify (call membership among it), or it is redacted: nothing to show,
                // and not a failure, so no generic "New message" stands in for it (#1063).
                NotificationStatus::EventFilteredOut | NotificationStatus::EventRedacted => {
                    return Ok(Some(NotificationPreview::hidden()));
                }
                NotificationStatus::EventNotFound => return Ok(None),
            };;
            let is_call = match &item.event {
                NotificationEvent::Timeline(event) => {
                    crate::calls::is_ring(&event.event_type().to_string())
                }
                NotificationEvent::Invite(_) => false,
            };
            let hidden = match &item.event {
                NotificationEvent::Timeline(event) => !notice_event_shows(&event.event_type().to_string()),
                NotificationEvent::Invite(_) => false,
            };
            let mut photo = None;
            let body = match &item.event {
                _ if is_call => "Incoming call".to_owned(),
                NotificationEvent::Timeline(event) => match event.as_ref() {
                    AnySyncTimelineEvent::MessageLike(AnySyncMessageLikeEvent::RoomMessage(
                        SyncMessageLikeEvent::Original(message),
                    )) => {
                        if let MessageType::Image(image) = &message.content.msgtype {
                            photo = Some(crate::MediaRef::from_source(image.source.clone()));
                        }
                        message.content.body().to_owned()
                    }
                    _ => "New message".to_owned(),
                },
                NotificationEvent::Invite(_) => "Invited you".to_owned(),
            };
            let avatar = item
                .sender_avatar_url
                .as_deref()
                .map(|url| crate::MediaRef::from_mxc(url.into()));
            let sender_avatar = match avatar {
                Some(media) => crate::media::fetch_thumbnail(&client, media, 96, 96).await,
                None => None,
            };
            let image = match photo {
                Some(media) => crate::media::fetch_thumbnail(&client, media, 512, 512).await,
                None => None,
            };

            // Resolve server (parent space) info and server icon if available
            let mut server_name = None;
            let mut server_icon_media = None;
            if let Some(room) = client.get_room(&room_id) {
                // Check parent spaces via room.parent_spaces()
                if let Ok(stream) = room.parent_spaces().await {
                    use futures_util::StreamExt;
                    let parents: Vec<_> = stream
                        .filter_map(|result| async move {
                            match result {
                                Ok(matrix_sdk::room::ParentSpace::Reciprocal(parent) | matrix_sdk::room::ParentSpace::WithPowerlevel(parent)) => {
                                    Some(parent.room_id().to_owned())
                                }
                                Ok(matrix_sdk::room::ParentSpace::Unverifiable(id)) => Some(id),
                                _ => None,
                            }
                        })
                        .collect()
                        .await;
                    if let Some(parent_id) = parents.first() {
                        if let Some(parent_room) = client.get_room(parent_id) {
                            server_name = Some(
                                parent_room
                                    .cached_display_name()
                                    .map(|n| n.to_string())
                                    .filter(|n| !n.is_empty())
                                    .unwrap_or_else(|| parent_room.room_id().to_string()),
                            );
                            if let Some(url) = parent_room.avatar_url() {
                                server_icon_media = Some(crate::MediaRef::from_mxc(url));
                            }
                        }
                    }
                }
            }

            // Fallback: if server_name is none, check sidebar-cache.json on disk!
            if server_name.is_none() {
                if let Ok(cached_text) = std::fs::read_to_string(dir.join("sidebar-cache.json")) {
                    #[derive(serde::Deserialize)]
                    struct CachedRoom { id: String }
                    #[derive(serde::Deserialize)]
                    struct CachedSection { rooms: Vec<CachedRoom> }
                    #[derive(serde::Deserialize)]
                    struct CachedScope {
                        kind: String,
                        title: String,
                        #[serde(default)]
                        avatar_key: Option<String>,
                        sections: Vec<CachedSection>,
                    }
                    if let Ok(scopes) = serde_json::from_str::<Vec<CachedScope>>(&cached_text) {
                        'outer: for scope in scopes {
                            for section in scope.sections {
                                for r in section.rooms {
                                    if r.id == room_id.to_string() {
                                        if scope.kind == "server" {
                                            server_name = Some(scope.title);
                                            if let Some(key) = scope.avatar_key {
                                                server_icon_media = Some(crate::MediaRef::from_mxc_uri(&key));
                                            }
                                        }
                                        break 'outer;
                                    }
                                }
                            }
                        }
                    }
                }
            }

            let server_icon = match server_icon_media {
                Some(media) => crate::media::fetch_thumbnail(&client, media, 96, 96).await,
                None => None,
            };

            Ok(Some(NotificationPreview {
                sender: item.sender_display_name.clone().unwrap_or_default(),
                room: item.room_computed_display_name.clone(),
                body,
                is_dm: item.is_direct_message_room || item.joined_members_count <= 2,
                is_mention: item.has_mention.unwrap_or(false),
                is_call,
                hidden,
                sender_avatar,
                image,
                server: server_name,
                server_icon,
            }))
        })
    }

    /// Send `body` (markdown) to a room from a process with no app running (a notification's Reply): the saved session
    /// is restored, the message sent through the room (encrypted when it is), nothing synced.
    pub fn reply_from_push(&self, room_id: String, body: String) -> CoreFuture<()> {
        let core = self.clone();
        self.run(async move {
            let (client, room_id) = core.restored_for_push(&room_id).await?;
            let room = known_room(&client, &room_id).await?;
            let content =
                matrix_sdk::ruma::events::room::message::RoomMessageEventContent::from(
                    crate::emotes::message_content(&body, &[]),
                );
            room.send(content).await?;
            Ok(())
        })
    }

    /// Send a read receipt for `event_id` from a process with no app running (a notification's Mark as read), and clear
    /// the room's manual unread flag.
    pub fn read_from_push(&self, room_id: String, event_id: String) -> CoreFuture<()> {
        let core = self.clone();
        self.run(async move {
            use matrix_sdk::ruma::api::client::receipt::create_receipt::v3::ReceiptType;
            use matrix_sdk::ruma::events::receipt::ReceiptThread;
            let event_id: matrix_sdk::ruma::OwnedEventId = event_id
                .parse()
                .map_err(|_| Error::Other(format!("not an event id: {event_id}")))?;
            let (client, room_id) = core.restored_for_push(&room_id).await?;
            let room = known_room(&client, &room_id).await?;
            room.send_single_receipt(ReceiptType::Read, ReceiptThread::Unthreaded, event_id.clone())
                .await?;
            room.send_single_receipt(ReceiptType::FullyRead, ReceiptThread::Unthreaded, event_id)
                .await?;
            Ok(())
        })
    }

    /// The saved session's client, restored without syncing, and the parsed room id.
    async fn restored_for_push(&self, room_id: &str) -> Result<(Client, crate::OwnedRoomId)> {
        let room_id: crate::OwnedRoomId = room_id
            .parse()
            .map_err(|_| Error::Other(format!("not a room id: {room_id}")))?;
        let blocking = self.clone();
        let (dir, stored) =
            crate::rt::spawn_blocking(move || -> Result<(PathBuf, Option<StoredSession>)> {
                let dir = blocking.active_account_dir();
                let stored = session_store::resolve(&dir, blocking.session_store_kind()).load()?;
                Ok((dir, stored))
            })
            .await??;
        let Some(stored) = stored else {
            return Err(Error::Other("nobody is signed in".into()));
        };
        let client = restore_client(&dir, &stored).await?;
        Ok((client, room_id))
    }
}

/// A brand-new account's first device becomes its first verified one (see
/// [`crate::recovery::set_up_first_device`]). Test runs can play an app
/// from before this was done at sign-in (`MORPHEUS_E2E_SIGN_IN_UNVERIFIED`).
async fn first_device(client: &Client, password: Option<String>) {
    if password.is_some() && std::env::var_os("MORPHEUS_E2E_SIGN_IN_UNVERIFIED").is_some() {
        return;
    }
    crate::recovery::set_up_first_device(client, password).await;
}

/// A device signed in when the app named every device just "Morpheus":
/// named for its system now, as new sign-ins are.
async fn rename_old_device(client: &Client) {
    let Some(device_id) = client.device_id().map(ToOwned::to_owned) else {
        return;
    };
    let Ok(devices) = client.devices().await else {
        return;
    };
    let old = devices.devices.iter().any(|device| {
        device.device_id == device_id && device.display_name.as_deref() == Some(OLD_DEVICE_NAME)
    });
    if old && let Err(err) = client.rename_device(&device_id, device_name()).await {
        tracing::debug!(%err, "renaming this device failed");
    }
}

/// Where a client keeps its state: SQLite, and a search index beside it.
fn with_store(
    builder: matrix_sdk::ClientBuilder,
    store: &Path,
    passphrase: Option<&str>,
) -> matrix_sdk::ClientBuilder {
    builder
        // One process owns the folder. The SDK default is a lock shared with other processes (for a notification extension), which
        // renews its lease in the crypto store every 50 ms, a commit and an fsync each: 20 a second, forever (a frozen app on a slow
        // disk, battery on a phone). Nothing here shares the store, so no lock.
        .cross_process_store_config(matrix_sdk::cross_process_lock::CrossProcessLockConfig::SingleProcess)
        .sqlite_store(store, passphrase)
        // Local message search, decrypted messages included: plaintext directory on disk
        // (or encrypted if falling back to an encrypted legacy store).
        .search_index_store(match passphrase {
            Some(secret) => matrix_sdk::search_index::SearchIndexStoreKind::EncryptedDirectory(
                store.join("search"),
                secret.to_owned(),
            ),
            None => matrix_sdk::search_index::SearchIndexStoreKind::UnencryptedDirectory(
                store.join("search"),
            ),
        })
}

/// A room of a client that has not synced in this process: from its store, else after one quick sync.
async fn known_room(client: &Client, room_id: &crate::OwnedRoomId) -> Result<matrix_sdk::Room> {
    if let Some(room) = client.get_room(room_id) {
        return Ok(room);
    }
    client
        .sync_once(matrix_sdk::config::SyncSettings::default().timeout(std::time::Duration::ZERO))
        .await?;
    client
        .get_room(room_id)
        .ok_or_else(|| Error::Other(format!("room {room_id} is not known")))
}

impl Session {
    #[cfg(feature = "test-hooks")]
    /// For the tests: hold the sync back (what is sent still goes out) until [`Self::release_sync`]: the answer to a send is then seen before
    /// the echo through the sync can come.
    pub fn hold_sync(&self) -> CoreFuture<()> {
        let (sync, syncing) = (self.sync.clone(), self.syncing.clone());
        self.core.run(async move {
            syncing.store(false, Ordering::Relaxed);
            sync.stop().await;
            Ok(())
        })
    }

    #[cfg(feature = "test-hooks")]
    /// Ends [`Self::hold_sync`].
    pub fn release_sync(&self) -> CoreFuture<()> {
        let (sync, syncing) = (self.sync.clone(), self.syncing.clone());
        self.core.run(async move {
            syncing.store(true, Ordering::Relaxed);
            sync.start().await;
            Ok(())
        })
    }

    /// Whether a room is a direct message, as the room's own state says (its `m.direct` targets): the one answer every UI asks the
    /// model for, instead of guessing from a list of rooms. `None` while this session does not know the room yet (#766).
    pub fn is_direct_message(&self, room_id: &crate::OwnedRoomId) -> Option<bool> {
        self.client.get_room(room_id).map(|room| room.direct_targets_length() > 0)
    }

    /// The app came to the front: a sync that failed or stopped while it was away is started at once (not after the retry's back-off, which
    /// grows while nothing can be reached), so the lists and the bar catch up as soon as the person is looking.
    pub fn resume_sync(&self) -> CoreFuture<()> {
        use matrix_sdk_ui::sync_service::State;
        let (sync, syncing, client) = (self.sync.clone(), self.syncing.clone(), self.client.clone());
        self.core.run(async move {
            client.send_queue().set_enabled(true).await;
            if syncing.load(Ordering::Relaxed) && matches!(sync.state().get(), State::Offline | State::Error(_) | State::Terminated) {
                // A sync that failed while the app was away is waiting out its retry (offline mode polls every few seconds, a restart's back-off
                // grows to 30): stopped and started it asks the server now.
                sync.stop().await;
                sync.start().await;
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use matrix_sdk::authentication::matrix::MatrixSession;
    use matrix_sdk::ruma::{owned_device_id, owned_user_id};
    use matrix_sdk::{SessionMeta, SessionTokens};

    /// #1005: a pooled connection is dropped before a NAT or proxy forgets it, a dead one is found by keep-alive probes, and a request that cannot
    /// connect gives up after a few tries instead of the SDK's quarter of an hour.
    #[test]
    fn the_session_http_client_drops_stale_connections_and_retries_briefly() {
        assert!(POOL_IDLE <= std::time::Duration::from_secs(30), "idle connections leave the pool within 30 s");
        assert!(TCP_KEEPALIVE <= std::time::Duration::from_secs(60));
        assert!((1..=3).contains(&REQUEST_RETRIES));
        let _ = session_http_client();
    }

    /// A one-answer web server: `response` (head and body) to the first request; the address.
    async fn answer_once(response: Vec<u8>) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        tokio::spawn(async move {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            if let Ok((mut stream, _)) = listener.accept().await {
                let mut buf = [0u8; 2048];
                let _ = stream.read(&mut buf).await;
                let _ = stream.write_all(&response).await;
            }
        });
        format!("http://{addr}/favicon.ico")
    }

    fn http(content_type: &str, body: &[u8]) -> Vec<u8> {
        let mut out = format!("HTTP/1.1 200 OK\r\ncontent-type: {content_type}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", body.len()).into_bytes();
        out.extend_from_slice(body);
        out
    }

    #[tokio::test]
    async fn a_picture_before_sign_in_is_an_image_of_a_sensible_size_or_nothing() {
        let http_client = matrix_sdk::reqwest::Client::new();
        let png = [0x89, b'P', b'N', b'G', 1, 2, 3];
        assert_eq!(fetch_image(&http_client, &answer_once(http("image/png", &png)).await).await, Some(png.to_vec()), "an image comes back whole");
        assert_eq!(fetch_image(&http_client, &answer_once(http("text/html", b"<html>not found</html>")).await).await, None, "a web page is not a picture");
        assert_eq!(fetch_image(&http_client, &answer_once(http("image/png", &vec![0u8; MAX_PUBLIC_PICTURE + 1])).await).await, None, "too big");
        assert_eq!(fetch_image(&http_client, &answer_once(b"HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n".to_vec()).await).await, None, "a missing one");
    }

    async fn mock_homeserver() -> (String, tokio::sync::oneshot::Sender<()>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let (tx, mut rx) = tokio::sync::oneshot::channel();
        let base_url = format!("http://{addr}");
        let base_url_clone = base_url.clone();
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = &mut rx => break,
                    Ok((mut stream, _)) = listener.accept() => {
                        use tokio::io::{AsyncReadExt, AsyncWriteExt};
                        let mut buf = [0u8; 1024];
                        let _ = stream.read(&mut buf).await;
                        let body = format!("{{\"m.homeserver\":{{\"base_url\":\"{base_url_clone}\"}}}}");
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            body.len(),
                            body
                        );
                        let _ = stream.write_all(resp.as_bytes()).await;
                        let _ = stream.shutdown().await;
                    }
                }
            }
        });
        (base_url, tx)
    }

    #[tokio::test]
    async fn build_client_with_none_creates_plaintext_sqlite_store() {
        let (homeserver, _stop) = mock_homeserver().await;
        let dir = tempfile::tempdir().expect("temp dir");
        let client = build_client(dir.path(), &homeserver, None)
            .await
            .expect("build client");
        assert!(dir.path().join(STORE_DIR).exists());
        drop(client);
    }

    #[tokio::test]
    async fn restore_client_opens_plaintext_account() {
        let (homeserver, _stop) = mock_homeserver().await;
        let dir = tempfile::tempdir().expect("temp dir");
        let session = MatrixSession {
            meta: SessionMeta {
                user_id: owned_user_id!("@alice:example.org"),
                device_id: owned_device_id!("DEV1"),
            },
            tokens: SessionTokens {
                access_token: "token1".into(),
                refresh_token: None,
            },
        };
        let stored = StoredSession {
            homeserver,
            session,
            store_passphrase: None,
        };

        let client = restore_client(dir.path(), &stored).await.expect("restore client");
        assert_eq!(client.user_id().map(|u| u.as_str()), Some("@alice:example.org"));
        assert_eq!(client.device_id().map(|d| d.as_str()), Some("DEV1"));
    }

    #[tokio::test]
    async fn restore_client_falls_back_to_passphrase_for_encrypted_account() {
        let (homeserver, _stop) = mock_homeserver().await;
        let dir = tempfile::tempdir().expect("temp dir");
        let passphrase = "legacy-encryption-passphrase";
        let session = MatrixSession {
            meta: SessionMeta {
                user_id: owned_user_id!("@bob:example.org"),
                device_id: owned_device_id!("DEV2"),
            },
            tokens: SessionTokens {
                access_token: "token2".into(),
                refresh_token: None,
            },
        };

        // First create and initialize the store with a passphrase (simulating an existing encrypted store)
        {
            let client = build_client(dir.path(), &homeserver, Some(passphrase))
                .await
                .expect("build encrypted client");
            client
                .matrix_auth()
                .restore_session(session.clone(), RoomLoadSettings::default())
                .await
                .expect("restore encrypted session");
        }

        let stored = StoredSession {
            homeserver,
            session,
            store_passphrase: Some(passphrase.into()),
        };

        // restore_client should attempt None first, fail, and fall back to stored passphrase
        let restored = restore_client(dir.path(), &stored).await.expect("restore fallback");
        assert_eq!(restored.user_id().map(|u| u.as_str()), Some("@bob:example.org"));
        assert_eq!(restored.device_id().map(|d| d.as_str()), Some("DEV2"));
    }
}

#[cfg(test)]
mod notice_event_tests {
    use super::notice_event_shows;

    #[test]
    fn call_membership_and_other_state_never_notify_but_messages_and_rings_do() {
        for hidden in ["m.call.member", "org.matrix.msc3401.call.member", "m.room.member", "m.reaction", "m.room.topic", "m.call.notify"] {
            assert!(!notice_event_shows(hidden), "{hidden}");
        }
        for shown in ["m.room.message", "m.room.encrypted", "m.sticker", "m.rtc.notification", "org.matrix.msc4075.rtc.notification"] {
            assert!(notice_event_shows(shown), "{shown}");
        }
    }
}
