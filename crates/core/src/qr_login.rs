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

impl Session {
    /// Authorize a desktop login session using the scanned QR code bytes.
    pub async fn grant_desktop_login(&self, qr_bytes: Vec<u8>) -> Result<(), Error> {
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
                    matrix_sdk::authentication::oauth::qrcode::GrantLoginProgress::WaitingForAuth {
                        continuation_sender,
                        ..
                    } => {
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
