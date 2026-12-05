//! Desktop QR login authorization for phone apps (#746, #272).

use crate::{FfiError, Morpheus};

#[uniffi::export]
impl Morpheus {
    /// Authorize a desktop session when the phone scans the desktop's QR code.
    pub async fn grant_desktop_login(&self, qr_bytes: Vec<u8>) -> Result<(), FfiError> {
        let session = self.session()?;
        session
            .grant_desktop_login(qr_bytes)
            .await
            .map_err(|e| FfiError::Failed {
                reason: e.to_string(),
            })
    }

    /// Calculate the 4-digit check code from scanned QR bytes to show in the confirmation prompt.
    pub fn desktop_qr_check_code(&self, qr_bytes: Vec<u8>) -> String {
        morpheus_core::qr_login::desktop_qr_check_code(&qr_bytes)
    }
}

/// Calculate the 4-digit check code from scanned QR bytes.
#[uniffi::export]
pub fn desktop_login_check_code(qr_bytes: Vec<u8>) -> String {
    morpheus_core::qr_login::desktop_qr_check_code(&qr_bytes)
}
