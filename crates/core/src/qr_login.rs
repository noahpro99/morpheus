use tokio::sync::mpsc;
use futures_util::StreamExt;

use crate::{
    Core, CoreFuture, Error, Session,
};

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
    Done,
    Error(String),
}

impl Core {
    /// Start a desktop QR login session against a homeserver (MSC4108 / Matrix OAuth QR login).
    pub fn start_desktop_qr_login(
        &self,
        homeserver: impl Into<String>,
    ) -> (CoreFuture<Session>, mpsc::UnboundedReceiver<DesktopQrState>) {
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

            let login_builder = oauth.login_with_qr_code(None);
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
                                let check_code = String::new();
                                let _ = tx_clone.send(DesktopQrState::QrReady {
                                    width,
                                    dark,
                                    data: bytes,
                                    check_code: check_code.clone(),
                                });
                            }
                        }
                        matrix_sdk::authentication::oauth::qrcode::LoginProgress::EstablishingSecureChannel(
                            matrix_sdk::authentication::oauth::qrcode::GeneratedQrProgress::QrScanned(_cctx),
                        ) => {
                            let _ = tx_clone.send(DesktopQrState::EstablishingSecureChannel {
                                check_code: String::new(),
                            });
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

        (future, rx)
    }
}
