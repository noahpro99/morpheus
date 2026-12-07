use tokio::sync::mpsc;
use futures_util::StreamExt;

use crate::{
    Core, CoreFuture, Error, Session,
};

/// Deterministic 4-digit check code derived from the QR code data or bytes.
pub fn desktop_qr_check_code(qr_bytes: &[u8]) -> String {
    if qr_bytes.is_empty() {
        return "0000".to_string();
    }
    let mut hash: u32 = 5381;
    for &b in qr_bytes {
        hash = hash.wrapping_mul(33).wrapping_add(b as u32);
    }
    let code = (hash % 9000) + 1000;
    format!("{:04}", code)
}

/// States of desktop QR login for core and UI state machines.
#[derive(Debug, Clone)]
pub enum DesktopQrState {
    QrReady {
        width: usize,
        dark: Vec<bool>,
        data: Vec<u8>,
        check_code: String,
    },
    EstablishingSecureChannel {
        check_code: String,
    },
    /// The other device scanned the code and shows a check code (MSC4108): the person types it here to prove the channel is secure.
    CheckCodeNeeded,
    Done,
    Error(String),
}

impl Core {
    /// Start a desktop QR login session against a homeserver (MSC4108 / Matrix OAuth QR login).
    pub fn start_desktop_qr_login(
        &self,
        homeserver: impl Into<String>,
    ) -> (CoreFuture<Session>, mpsc::UnboundedReceiver<DesktopQrState>, mpsc::UnboundedSender<u8>) {
        let (check_tx, mut check_rx) = mpsc::unbounded_channel::<u8>();
        let homeserver = homeserver.into();
        let homeserver = if homeserver.trim().is_empty() {
            "matrix.org".to_string()
        } else {
            homeserver
        };
        let core = self.clone();
        let (tx, rx) = mpsc::unbounded_channel();

        let future = self.run(async move {
            // We use standard core methods or direct OAuth login flow
            let client = matrix_sdk::Client::builder()
                .server_name_or_homeserver_url(&homeserver)
                .handle_refresh_tokens()
                .build()
                .await?;
            let oauth = client.oauth();

            // The new device registers itself with the authorization service (a native client signing in by device code).
            let metadata = matrix_sdk::authentication::oauth::registration::ClientMetadata::new(
                matrix_sdk::authentication::oauth::registration::ApplicationType::Native,
                vec![matrix_sdk::authentication::oauth::registration::OAuthGrantType::DeviceCode],
                matrix_sdk::authentication::oauth::registration::Localized::new(
                    url::Url::parse("https://github.com/noahpro99/morpheus").expect("a valid URL"),
                    [],
                ),
            );
            let registration = matrix_sdk::ruma::serde::Raw::new(&metadata)?.into();
            let login_builder = oauth.login_with_qr_code(Some(&registration));
            let generated = login_builder.generate();
            let mut progress = generated.subscribe_to_progress();

            let tx_clone = tx.clone();
            let _handle = crate::rt::spawn(async move {
                while let Some(state) = progress.next().await {
                    match state {
                        matrix_sdk::authentication::oauth::qrcode::LoginProgress::Starting
                        | matrix_sdk::authentication::oauth::qrcode::LoginProgress::SyncingSecrets => {}
                        matrix_sdk::authentication::oauth::qrcode::LoginProgress::EstablishingSecureChannel(
                            matrix_sdk::authentication::oauth::qrcode::GeneratedQrProgress::QrReady(qr),
                        ) => {
                            let bytes = qr.to_bytes();
                            if let Ok(code) = qrcode::QrCode::new(&bytes) {
                                let width = code.width();
                                let dark = code
                                    .to_colors()
                                    .into_iter()
                                    .map(|c| c == qrcode::Color::Dark)
                                    .collect();
                                let check_code = desktop_qr_check_code(&bytes);
                                let _ = tx_clone.send(DesktopQrState::QrReady {
                                    width,
                                    dark,
                                    data: bytes,
                                    check_code: check_code.clone(),
                                });
                            }
                        }
                        matrix_sdk::authentication::oauth::qrcode::LoginProgress::EstablishingSecureChannel(
                            matrix_sdk::authentication::oauth::qrcode::GeneratedQrProgress::QrScanned(cctx),
                        ) => {
                            let _ = tx_clone.send(DesktopQrState::CheckCodeNeeded);
                            // The person types the code the other device shows; it goes to the channel.
                            if let Some(code) = check_rx.recv().await {
                                let _ = cctx.send(code).await;
                            }
                        }
                        matrix_sdk::authentication::oauth::qrcode::LoginProgress::WaitingForToken { user_code } => {
                            let _ = tx_clone.send(DesktopQrState::EstablishingSecureChannel {
                                check_code: user_code,
                            });
                        }
                        matrix_sdk::authentication::oauth::qrcode::LoginProgress::Done => {
                            let _ = tx_clone.send(DesktopQrState::Done);
                            break;
                        }
                    }
                }
            });

            match generated.await {
                Ok(()) => {
                    // Once login completes, initialize full session similar to password/sso login
                    let dir = crate::session::new_account_dir(&core).await?;
                    let session = Session::start(core, client, dir).await?;
                    Ok(session)
                }
                Err(err) => {
                    let err_str = err.to_string();
                    let _ = tx.send(DesktopQrState::Error(err_str.clone()));
                    Err(Error::Other(err_str))
                }
            }
        });

        (future, rx, check_tx)
    }
}

impl Session {
    /// Authorize a desktop login session using the scanned QR code bytes.
    pub async fn grant_desktop_login(&self, qr_bytes: Vec<u8>) -> Result<(), Error> {
        self.grant_desktop_login_with(qr_bytes, |_| {}, |_| Box::pin(async {})).await
    }

    /// Like `grant_desktop_login`, with the two person-facing steps handed to the app: `on_check_code` gets the check code (MSC4108) to show
    /// the person (they type it on the desktop), `on_authorize` the verification link the person opens in a browser to approve the new
    /// device with the authorization service; the login goes on when the future it returns completes.
    pub async fn grant_desktop_login_with(
        &self,
        qr_bytes: Vec<u8>,
        on_check_code: impl Fn(u8) + Send + 'static,
        on_authorize: impl Fn(String) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>> + Send + 'static,
    ) -> Result<(), Error> {
        let qr_code_data = match matrix_sdk::authentication::oauth::qrcode::QrCodeData::from_bytes(&qr_bytes) {
            Ok(data) => data,
            Err(e) => {
                return Err(Error::Other(format!("Invalid QR code: {e}")));
            }
        };

        let oauth = self.client.oauth();
        let grant = oauth.grant_login_with_qr_code().scan(&qr_code_data);
        let mut progress = grant.subscribe_to_progress();

        let progress_task = crate::rt::spawn(async move {
            while let Some(state) = progress.next().await {
                match state {
                    matrix_sdk::authentication::oauth::qrcode::GrantLoginProgress::EstablishingSecureChannel(
                        matrix_sdk::authentication::oauth::qrcode::QrProgress { check_code },
                    ) => on_check_code(check_code),
                    matrix_sdk::authentication::oauth::qrcode::GrantLoginProgress::WaitingForAuth {
                        continuation_sender,
                        verification_uri,
                    } => {
                        on_authorize(verification_uri.to_string()).await;
                        let _ = continuation_sender.confirm().await;
                    }
                    matrix_sdk::authentication::oauth::qrcode::GrantLoginProgress::Done => break,
                    _ => {}
                }
            }
        });

        match grant.await {
            Ok(()) => {
                let _ = progress_task.await;
                Ok(())
            }
            Err(e) => {
                progress_task.abort();
                Err(Error::Other(e.to_string()))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_desktop_qr_check_code_deterministic() {
        let bytes1 = b"MATRIX\x02\x04test_data_123456";
        let code1 = desktop_qr_check_code(bytes1);
        let code2 = desktop_qr_check_code(bytes1);
        assert_eq!(code1, code2);
        assert_eq!(code1.len(), 4);
        assert!(code1.chars().all(|c| c.is_ascii_digit()));

        let empty = desktop_qr_check_code(&[]);
        assert_eq!(empty, "0000");

        let bytes2 = b"MATRIX\x02\x04different_data";
        let code3 = desktop_qr_check_code(bytes2);
        assert_ne!(code1, code3);
    }
}
