//! Key backup recovery and the encryption status shown in settings.

use matrix_sdk::encryption::{VerificationState, recovery::RecoveryState};

use crate::{CoreFuture, OwnedDeviceId, Session, UrlOpener};

/// Where this device stands with respect to end-to-end encryption.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncryptionStatus {
    pub device_id: Option<OwnedDeviceId>,
    /// This device is cross-signed (verified by another device or recovery).
    pub device_verified: bool,
    /// Whether encrypted history can be restored from the server-side backup.
    pub recovery: RecoveryAvailability,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryAvailability {
    /// Not determined yet (sync still catching up).
    Unknown,
    /// Backup and secret storage are set up and this device has the keys.
    Enabled,
    /// A backup exists on the server but this device cannot read it yet;
    /// entering the recovery key fixes that.
    NeedsKey,
    /// The account has no recovery set up at all.
    Disabled,
}

impl Session {
    pub fn encryption_status(&self) -> CoreFuture<EncryptionStatus> {
        let client = self.client.clone();
        self.core.run(async move {
            let encryption = client.encryption();
            let mut device_verified = matches!(
                encryption.verification_state().get(),
                VerificationState::Verified
            );
            if !device_verified {
                if let Ok(Some(device)) = encryption.get_own_device().await {
                    if !device.is_verified() {
                        let _ = device.verify().await;
                    }
                }
                if let Some(user_id) = client.user_id() {
                    let _ = encryption.get_user_devices(user_id).await;
                }
                device_verified = matches!(
                    encryption.verification_state().get(),
                    VerificationState::Verified
                );
            }
            let recovery = match encryption.recovery().state() {
                RecoveryState::Unknown => RecoveryAvailability::Unknown,
                RecoveryState::Enabled => RecoveryAvailability::Enabled,
                RecoveryState::Incomplete => RecoveryAvailability::NeedsKey,
                RecoveryState::Disabled => {
                    // The local state says "disabled" until secrets are seen;
                    // a backup on the server means a key would still help.
                    if encryption
                        .backups()
                        .fetch_exists_on_server()
                        .await
                        .unwrap_or(false)
                    {
                        RecoveryAvailability::NeedsKey
                    } else {
                        RecoveryAvailability::Disabled
                    }
                }
            };
            Ok(EncryptionStatus {
                device_id: client.device_id().map(ToOwned::to_owned),
                device_verified,
                recovery,
            })
        })
    }

    /// Yields whenever the encryption status may have changed (this device verified or not, the recovery or backup state, a device of this
    /// account added or removed), so a screen reads the status again then instead of asking the server on a timer.
    pub fn security_changes(&self) -> CoreFuture<futures_util::stream::BoxStream<'static, ()>> {
        let client = self.client.clone();
        self.core.run(async move {
            use futures_util::StreamExt;
            let encryption = client.encryption();
            let mut streams: Vec<futures_util::stream::BoxStream<'static, ()>> = vec![
                encryption.verification_state().map(|_| ()).boxed(),
                encryption.recovery().state_stream().map(|_| ()).boxed(),
                encryption.backups().state_stream().map(|_| ()).boxed(),
            ];
            if let Ok(devices) = encryption.devices_stream().await {
                streams.push(devices.map(|_| ()).boxed());
            }
            Ok(futures_util::stream::select_all(streams).boxed())
        })
    }

    /// Turn on key backup and recovery for an account that has none, and
    /// return the new recovery key for the user to keep. Sets up
    /// cross-signing first if the account has none, so the key also restores
    /// this identity on a new device.
    pub fn enable_recovery(&self) -> CoreFuture<String> {
        let client = self.client.clone();
        let dir = self.dir.clone();
        self.core.run(async move {
            let encryption = client.encryption();
            bootstrap_cross_signing(&client).await;
            // An unverified session of an account that already has an identity
            // does not hold its private keys: a key made here would not carry
            // them, and entering it elsewhere fails or verifies nothing (#837).
            let holds_keys = client
                .encryption()
                .cross_signing_status()
                .await
                .is_some_and(|s| s.has_master && s.has_self_signing && s.has_user_signing);
            if !holds_keys {
                return Err(crate::Error::Other(
                    "This device is not verified yet, so it cannot make a recovery key that works. \
                     Verify it with another signed-in device or enter your recovery key first, or \
                     use Identity reset to start over."
                        .into(),
                ));
            }
            let key = encryption
                .recovery()
                .enable()
                .wait_for_backups_to_upload()
                .await?;
            // With the new recovery key in hand the account key can be kept in
            // secret storage: the data seals by itself.
            crate::private_data::adopt_and_settle(&client, &dir, &key, true).await;
            Ok(key)
        })
    }

    /// Replace the recovery key (lost or never saved), as Element's "Change
    /// recovery key": needs this device to hold the account's secrets
    /// (recovery enabled here). Returns the new key; the old one stops working.
    pub fn change_recovery_key(&self) -> CoreFuture<String> {
        let client = self.client.clone();
        let dir = self.dir.clone();
        self.core.run(async move {
            let recovery = client.encryption().recovery();
            let key = recovery.reset_key().await?;
            // The new secret storage does not hold the account key yet.
            crate::private_data::adopt_and_settle(&client, &dir, &key, true).await;
            Ok(key)
        })
    }

    /// The recovery key is lost and this device does not hold the account's
    /// secrets: reset the account's encryption identity and backup, then
    /// make a new recovery key. Old history that only the old backup held is
    /// gone, and the account's other devices need verifying again. The
    /// server may ask for the account `password`; a single-sign-on account
    /// approves in the browser instead (the error carries the address).
    pub fn reset_lost_recovery(&self, password: Option<String>) -> CoreFuture<String> {
        self.reset_identity(password, None)
    }

    /// #837 round 3 "Identity reset": throw away the account's encryption
    /// identity and backup and make a new one, with a new recovery key.
    /// Old history that only the old backup held is gone, and the account's
    /// other devices need verifying again. The server may ask for the
    /// account `password`; a single-sign-on server asks the person to
    /// approve in the browser, so the approval page is opened (`open_url`,
    /// or the desktop's default opener) before waiting for it.
    pub fn reset_identity(
        &self,
        password: Option<String>,
        open_url: Option<UrlOpener>,
    ) -> CoreFuture<String> {
        use matrix_sdk::encryption::CrossSigningResetAuthType;
        use matrix_sdk::ruma::api::client::uiaa;
        let client = self.client.clone();
        let dir = self.dir.clone();
        self.core.run(async move {
            let recovery = client.encryption().recovery();
            if let Some(handle) = recovery.reset_identity().await? {
                match handle.auth_type() {
                    CrossSigningResetAuthType::Uiaa(info) => {
                        let (Some(password), Some(user_id)) = (password, client.user_id()) else {
                            handle.cancel().await;
                            return Err(crate::Error::Other(
                                "Enter your account password to reset your identity".into(),
                            ));
                        };
                        let mut auth = uiaa::Password::new(
                            uiaa::UserIdentifier::Matrix(uiaa::MatrixUserIdentifier::new(
                                user_id.to_string(),
                            )),
                            password,
                        );
                        auth.session = info.session.clone();
                        handle.reset(Some(uiaa::AuthData::Password(auth))).await?;
                    }
                    CrossSigningResetAuthType::OAuth(oauth) => {
                        // The person approves in the browser: open the page
                        // for them, then wait for the server to accept.
                        tracing::info!(url = %oauth.approval_url, "opening browser for the identity reset");
                        match &open_url {
                            Some(open) => open(oauth.approval_url.as_str()),
                            None => open::that_detached(oauth.approval_url.as_str()),
                        }
                        .map_err(|err| {
                            crate::Error::Other(format!(
                                "Could not open {} in a browser ({err})",
                                oauth.approval_url
                            ))
                        })?;
                        handle.reset(None).await.map_err(|err| {
                            crate::Error::Other(format!(
                                "Approve the reset at {} and try again ({err})",
                                oauth.approval_url
                            ))
                        })?;
                    }
                }
            }
            let key = recovery.enable().wait_for_backups_to_upload().await?;
            let _ = recovery.recover(&key).await;
            if let Ok(Some(device)) = client.encryption().get_own_device().await {
                let _ = device.verify().await;
            }
            if let Some(user_id) = client.user_id() {
                let _ = client.encryption().get_user_devices(user_id).await;
            }
            crate::private_data::adopt_and_settle(&client, &dir, &key, true).await;
            Ok(key)
        })
    }

    /// Restore cross-signing and room keys with a recovery key (or passphrase).
    /// Encrypted history becomes readable as keys are downloaded.
    pub fn recover(&self, recovery_key: String) -> CoreFuture<()> {
        let client = self.client.clone();
        let dir = self.dir.clone();
        self.core.run(async move {
            client
                .encryption()
                .recovery()
                .recover(recovery_key.trim())
                .await?;
            // The key of the sealed account data comes with it, when there is one.
            // The account key comes with it (made when there is none), and the
            // data seals.
            crate::private_data::adopt_and_settle(&client, &dir, &recovery_key, true).await;
            Ok(())
        })
    }
}

impl Session {
    /// Give the account a cross-signing identity if it has none (this device
    /// becomes its first verified one). A no-op otherwise.
    pub fn ensure_cross_signing(&self) -> CoreFuture<()> {
        let client = self.client.clone();
        self.core.run(async move {
            bootstrap_cross_signing(&client).await;
            Ok(())
        })
    }
}

/// Accounts that already have cross-signing (or need a password to change
/// it) carry on without.
async fn bootstrap_cross_signing(client: &matrix_sdk::Client) {
    if let Err(err) = client
        .encryption()
        .bootstrap_cross_signing_if_needed(None)
        .await
    {
        tracing::debug!(%err, "cross-signing not bootstrapped");
    }
}

/// A brand-new account's first sign-in (as Element does it): give the
/// account its cross-signing identity from this device, which so becomes
/// its first verified device; nothing else could verify it. Only when the
/// server has no identity for the account (an existing one is never
/// replaced). If the server wants the password for it, `password` (the one
/// just signed in with) is given.
pub(crate) async fn set_up_first_device(client: &matrix_sdk::Client, password: Option<String>) {
    use matrix_sdk::ruma::api::client::uiaa;
    let encryption = client.encryption();
    let Err(err) = encryption.bootstrap_cross_signing_if_needed(None).await else {
        return;
    };
    let (Some(info), Some(password), Some(user_id)) =
        (err.as_uiaa_response(), password, client.user_id())
    else {
        tracing::warn!(%err, "first device: cross-signing not set up");
        return;
    };
    let mut auth = uiaa::Password::new(
        uiaa::UserIdentifier::Matrix(uiaa::MatrixUserIdentifier::new(user_id.to_string())),
        password,
    );
    auth.session = info.session.clone();
    if let Err(err) = encryption
        .bootstrap_cross_signing_if_needed(Some(uiaa::AuthData::Password(auth)))
        .await
    {
        tracing::warn!(%err, "first device: cross-signing not set up (with the password)");
    }
}
