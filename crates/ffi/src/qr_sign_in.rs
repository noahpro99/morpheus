//! Signing in on this phone with a QR code (#818, #745, MSC4108): the sign-in screen shows a code, a device that is
//! already signed in scans it, shows a check code, and the person types that code here.

use std::sync::Arc;

use morpheus_core::DesktopQrState;

use crate::{Account, FfiError, Morpheus};

/// Where the QR sign-in is.
#[derive(Clone, Debug, PartialEq, uniffi::Enum)]
pub enum QrSignInState {
    /// The code to show: `width` x `width` modules, row by row (true: dark).
    Ready { width: u32, dark: Vec<bool>, check_code: String },
    /// The other device scanned it; waiting on it (and the authorization service).
    Connecting { check_code: String },
    /// The other device shows a check code: the person types it here.
    CheckCodeNeeded,
    /// Signed in.
    Done,
    /// This server cannot sign in with a QR code (it has no OAuth service), or it failed.
    Unavailable { reason: String },
}

/// What the sign-in screen is told while a QR sign-in runs.
#[uniffi::export(with_foreign)]
pub trait QrSignInListener: Send + Sync {
    fn on_state(&self, state: QrSignInState);
}

/// The state the screen shows for the core's.
pub(crate) fn qr_state_of(state: DesktopQrState) -> QrSignInState {
    match state {
        DesktopQrState::QrReady { width, dark, check_code, .. } => {
            QrSignInState::Ready { width: width as u32, dark, check_code }
        }
        DesktopQrState::EstablishingSecureChannel { check_code } => QrSignInState::Connecting { check_code },
        DesktopQrState::CheckCodeNeeded => QrSignInState::CheckCodeNeeded,
        DesktopQrState::Done => QrSignInState::Done,
        DesktopQrState::Error(reason) => QrSignInState::Unavailable { reason },
    }
}

#[uniffi::export]
impl Morpheus {
    /// Sign in by QR code at `homeserver`: `listener` gets the code to show, then each step; this returns the
    /// account once the other device has approved it. Dropping the call (the coroutine cancelled) ends it.
    pub async fn qr_sign_in(&self, homeserver: String, listener: Arc<dyn QrSignInListener>) -> Result<Account, FfiError> {
        let (future, mut states, check) = self.core.start_desktop_qr_login(homeserver);
        if let Ok(mut slot) = self.qr_check.lock() {
            *slot = Some(check);
        }
        let forward = crate::runtime().spawn(async move {
            while let Some(state) = states.recv().await {
                listener.on_state(qr_state_of(state));
            }
        });
        let result = future.await;
        forward.abort();
        if let Ok(mut slot) = self.qr_check.lock() {
            *slot = None;
        }
        Ok(self.keep(result?))
    }

    /// The check code the other device shows (two digits), typed here while the QR sign-in waits for it.
    pub fn qr_sign_in_check_code(&self, code: String) -> bool {
        let Ok(code) = code.trim().parse::<u8>() else { return false };
        self.qr_check.lock().ok().and_then(|slot| slot.as_ref().map(|tx| tx.send(code).is_ok())).unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cores_states_become_the_screens() {
        let ready = qr_state_of(DesktopQrState::QrReady { width: 2, dark: vec![true, false, false, true], data: vec![1], check_code: "1234".into() });
        assert_eq!(ready, QrSignInState::Ready { width: 2, dark: vec![true, false, false, true], check_code: "1234".into() });
        assert_eq!(qr_state_of(DesktopQrState::CheckCodeNeeded), QrSignInState::CheckCodeNeeded);
        assert_eq!(qr_state_of(DesktopQrState::Error("no oauth".into())), QrSignInState::Unavailable { reason: "no oauth".into() });
    }
}
