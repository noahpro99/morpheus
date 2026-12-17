//! The accounts of this device: who is signed in (name and picture), the others stored beside, and switching
//! between them (the core keeps them; this does not touch how it stores sessions).

use std::sync::Arc;

use morpheus_view_model::menu::account_menu;

use crate::{Account, FfiError, MediaHandle, Morpheus, menus::MenuRow};

/// The signed-in person as they show: name and picture.
#[derive(uniffi::Record)]
pub struct OwnProfile {
    pub user_id: String,
    pub name: String,
    pub avatar: Option<Arc<MediaHandle>>,
    /// The picture's key, for the disk cache (it can be drawn before there is a session).
    pub avatar_key: Option<String>,
}

/// An account stored on this device.
#[derive(Clone, uniffi::Record)]
pub struct AccountItem {
    pub key: String,
    pub user_id: String,
    pub homeserver: String,
    /// The one signed in now.
    pub active: bool,
}

#[uniffi::export]
impl Morpheus {
    pub async fn own_profile(&self) -> Result<OwnProfile, FfiError> {
        let session = self.session()?;
        let me = session.user_id().ok_or(FfiError::SignedOut)?;
        let profile = session.profile(me.clone()).await?;
        Ok(OwnProfile {
            user_id: me.to_string(),
            name: profile.name,
            avatar_key: profile.avatar.as_ref().map(|m| m.key().to_owned()),
            avatar: profile.avatar.map(|m| MediaHandle::new(m, &session)),
        })
    }

    /// My status message (empty for none).
    pub async fn own_status(&self) -> Result<String, FfiError> {
        Ok(self.session()?.own_status().await?.unwrap_or_default())
    }

    /// Set my status message; empty clears it.
    pub async fn set_status(&self, text: String) -> Result<(), FfiError> {
        Ok(self.session()?.set_status(morpheus_view_model::room_dialogs::status_to_save(&text)).await?)
    }

    /// Every account with a session on this device.
    pub async fn saved_accounts(&self) -> Result<Vec<AccountItem>, FfiError> {
        Ok(self
            .core
            .accounts()
            .await?
            .into_iter()
            .map(|a| AccountItem { key: a.key, user_id: a.user_id.to_string(), homeserver: a.homeserver, active: a.active })
            .collect())
    }

    /// Make another stored account the signed-in one.
    pub async fn switch_account(&self, key: String) -> Result<Account, FfiError> {
        if let Ok(current) = self.session() {
            let _ = current.suspend().await;
        }
        let session = self
            .core
            .switch_account(key)
            .await?
            .ok_or_else(|| FfiError::Failed { reason: "that account has no session to open".into() })?;
        // What was kept of the last account's lists is not this one's.
        let _ = std::fs::remove_file(self.dir.join("sidebar-cache.json"));
        crate::timeline_cache::forget(&self.dir);
        self.clear_stash();
        if let Ok(mut rooms) = self.rooms_now.lock() {
            rooms.clear();
        }
        Ok(self.keep(session))
    }

    /// The menu of the You button's long press: the desktop's account menu (the accounts to switch to, adding one, signing out).
    pub async fn account_menu_rows(&self) -> Result<Vec<MenuRow>, FfiError> {
        let session = self.session()?;
        let me = session.user_id().ok_or(FfiError::SignedOut)?;
        let accounts = self.core.accounts().await?;
        let items = account_menu(&me, &accounts);
        Ok(self.store_menu(&items))
    }
}

/// One of this account's devices, for the Security page.
#[derive(Clone, uniffi::Record)]
pub struct DeviceItem {
    pub id: String,
    pub name: String,
    pub verified: bool,
    pub is_current: bool,
}

#[uniffi::export]
impl Morpheus {
    /// Change my display name (empty clears it).
    pub async fn set_own_name(&self, name: String) -> Result<(), FfiError> {
        Ok(self.session()?.set_display_name(name).await?)
    }

    /// Make a picture (the bytes of an image file, named for its type) my picture.
    pub async fn set_own_picture(&self, file_name: String, bytes: Vec<u8>) -> Result<(), FfiError> {
        if morpheus_view_model::room_dialogs::picture_mime(&file_name).is_none() {
            return Err(FfiError::Failed { reason: morpheus_view_model::i18n::t(morpheus_view_model::room_dialogs::NOT_A_PICTURE) });
        }
        let path = self.dir.join(format!("own-picture-{}", file_name.replace('/', "_")));
        std::fs::write(&path, bytes).map_err(|e| FfiError::Failed { reason: e.to_string() })?;
        let done = self.session()?.set_avatar(path.clone()).await;
        let _ = std::fs::remove_file(&path);
        Ok(done?)
    }

    /// Take my picture off.
    pub async fn remove_own_picture(&self) -> Result<(), FfiError> {
        Ok(self.session()?.remove_avatar().await?)
    }

    /// Where the homeserver lets this account be managed (its sign-in provider's account page), when it has one.
    pub async fn own_manage_url(&self) -> Result<Option<String>, FfiError> {
        Ok(self.session()?.account_management_url().await?)
    }

    /// This account's devices, this one first.
    pub async fn own_device_list(&self) -> Result<Vec<DeviceItem>, FfiError> {
        Ok(self
            .session()?
            .own_devices()
            .await?
            .into_iter()
            .map(|d| DeviceItem { id: d.id.to_string(), name: d.name, verified: d.verified, is_current: d.is_current })
            .collect())
    }

    /// Replace the recovery key (this device holds the account's secrets); the new key, shown once.
    pub async fn change_recovery_key(&self) -> Result<String, FfiError> {
        Ok(self.session()?.change_recovery_key().await?)
    }

    /// "Identity reset" (#837 round 3): throw the account's encryption identity away and make a new one
    /// with a new recovery key; the account password when the server asks, or approval in the browser
    /// (`opener`) on a single-sign-on server.
    pub async fn reset_identity(&self, password: String, opener: std::sync::Arc<dyn UrlLauncher>) -> Result<String, FfiError> {
        let open: morpheus_core::UrlOpener = std::sync::Arc::new(move |url: &str| {
            if opener.open_url(url.to_owned()) { Ok(()) } else { Err(std::io::Error::other("no browser")) }
        });
        Ok(self.session()?.reset_identity((!password.is_empty()).then_some(password), Some(open)).await?)
    }
}

/// What a homeserver lets you sign in with.
#[derive(Clone, uniffi::Record)]
pub struct SignInFlows {
    pub password: bool,
    /// Single sign-on (the provider's own page, in the browser).
    pub sso: bool,
}

/// Shows a web page (the phone's browser).
#[uniffi::export(with_foreign)]
pub trait UrlLauncher: Send + Sync {
    /// Open `url` (named so: a C struct member called `open` does not compile against the Apple SDK); false when nothing could.
    fn open_url(&self, url: String) -> bool;
}

#[uniffi::export]
impl Morpheus {
    /// How `homeserver` (a name or an address) can be signed in to.
    pub async fn login_flows(&self, homeserver: String) -> Result<SignInFlows, FfiError> {
        let flows = self.core.login_flows(homeserver).await?;
        Ok(SignInFlows { password: flows.password, sso: flows.sso })
    }

    /// The picture of the homeserver's single sign-on provider, when it lists one (#818): the bytes of an image, or none.
    pub async fn sign_in_provider_icon(&self, homeserver: String) -> Result<Option<Vec<u8>>, FfiError> {
        Ok(self.core.login_provider_icon(homeserver).await?)
    }

    /// The picture a server shows for itself (its favicon), for the server pills of the sign-in screen (#818); none when it has none.
    pub async fn server_favicon(&self, server: String) -> Result<Option<Vec<u8>>, FfiError> {
        Ok(self.core.server_favicon(server).await?)
    }

    /// The homeserver's single sign-on page URL for a custom `redirect_url` (e.g. `morpheus://sso` on mobile; `http://127.0.0.1:<port>` on
    /// desktop), to open in a browser; it sends `loginToken` back to `redirect_url`, which finishes with `login_token`. No loopback server is
    /// started, so a backgrounded app (Android freezes it) is not left holding a stalled `127.0.0.1` redirect (#686).
    pub async fn sso_url(&self, homeserver: String, redirect_url: String) -> Result<String, FfiError> {
        Ok(self.core.sso_url(homeserver, redirect_url).await?)
    }

    /// Finish a single sign-on started with `sso_url`: `token` is the `loginToken` that came back to `redirect_url`;
    /// `homeserver` is the one the sign-on started at. Signs in and keeps the session.
    pub async fn login_token(&self, homeserver: String, token: String) -> Result<Account, FfiError> {
        let session = self.core.login_with_token(homeserver, token).await?;
        Ok(self.keep(session))
    }

    /// Sign in through the homeserver's single sign-on page: `opener` shows it in the browser, which sends the phone's own loopback address
    /// the login token; this returns once that came.
    pub async fn login_sso(&self, homeserver: String, opener: std::sync::Arc<dyn UrlLauncher>) -> Result<Account, FfiError> {
        let open: morpheus_core::UrlOpener = std::sync::Arc::new(move |url: &str| {
            if opener.open_url(url.to_owned()) { Ok(()) } else { Err(std::io::Error::other("no browser")) }
        });
        let session = self.core.login_sso(homeserver, Some(open)).await?;
        Ok(self.keep(session))
    }
}

/// Which sign-in controls show for a homeserver (#768); the rules live in the view-model.
#[derive(Clone, uniffi::Record)]
pub struct SignInLayout {
    pub sso_button: bool,
    /// The flows are not known yet: the button shows disabled and nothing else does.
    pub sso_loading: bool,
    pub password_toggle: bool,
    pub password_fields: bool,
}

/// The server pills under the homeserver input.
#[uniffi::export]
pub fn sign_in_servers() -> Vec<String> {
    morpheus_view_model::sign_in::servers()
}

/// The server the sign-in screen starts on.
#[uniffi::export]
pub fn sign_in_default_server() -> String {
    morpheus_view_model::sign_in::DEFAULT_SERVER.to_owned()
}

/// The pill's index for what the homeserver input holds, if any.
#[uniffi::export]
pub fn sign_in_selected_server(input: String) -> Option<u32> {
    morpheus_view_model::sign_in::selected_server(&input).map(|i| i as u32)
}

/// What shows for the typed `server` when its flows are `flows` (None while they are not known yet), with the password row `expanded` or not.
#[uniffi::export]
pub fn sign_in_layout(server: String, flows: Option<SignInFlows>, expanded: bool) -> SignInLayout {
    let layout = morpheus_view_model::sign_in::flows_layout(&server, flows.map(|f| (f.password, f.sso)), expanded);
    SignInLayout { sso_button: layout.sso_button, sso_loading: layout.sso_loading, password_toggle: layout.password_toggle, password_fields: layout.password_fields }
}

/// The homeserver input after the pill for `picked` is clicked: that server, or empty when it was already the selected one (#812).
#[uniffi::export]
pub fn sign_in_pill_clicked(input: String, picked: String) -> String {
    morpheus_view_model::sign_in::pill_clicked(&input, &picked)
}

/// Whether a sign-in error message says the server does not support single sign-on (#768).
#[uniffi::export]
pub fn sign_in_is_sso_unsupported(message: String) -> bool {
    morpheus_view_model::sign_in::is_sso_unsupported(&message)
}
