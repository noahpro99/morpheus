use crate::OwnedRoomId;

/// Everything that can go wrong inside the core.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("the homeserver did not answer")]
    Unanswered,

    #[error("core runtime task failed: {0}")]
    Join(#[from] crate::rt::JoinError),

    #[error("stored session is unreadable: {0}")]
    SessionFormat(#[from] serde_json::Error),

    #[error("could not build Matrix client: {0}")]
    ClientBuild(#[from] matrix_sdk::ClientBuildError),

    #[error("Matrix error: {0}")]
    Matrix(#[from] matrix_sdk::Error),

    #[error("Matrix HTTP error: {0}")]
    Http(#[from] matrix_sdk::HttpError),

    #[error("recovery failed: {0}")]
    Recovery(#[from] matrix_sdk::encryption::recovery::RecoveryError),

    #[error("sync error: {0}")]
    Sync(#[from] matrix_sdk_ui::sync_service::Error),

    #[error("room list error: {0}")]
    RoomList(#[from] matrix_sdk_ui::room_list_service::Error),

    #[error("timeline error: {0}")]
    Timeline(#[from] matrix_sdk_ui::timeline::Error),

    #[error("This server does not keep status messages")]
    StatusUnavailable,

    #[error("login succeeded but the client has no session")]
    NoSession,

    #[error("unknown room {0}")]
    UnknownRoom(OwnedRoomId),

    #[cfg(not(target_arch = "wasm32"))]
    #[error("OS keyring error: {0}")]
    Keyring(#[from] keyring::Error),

    #[error("could not decrypt the stored session; its key is missing or the file is corrupt")]
    SessionCrypto,

    #[error("no other device of this user was found to verify against")]
    NoOtherDevice,

    #[error("this verification flow has not reached that step yet")]
    VerificationNotReady,

    #[error("that is not a verification QR code: {0}")]
    Verification(String),

    #[error("only messages can be forwarded")]
    NotForwardable,

    #[error("your friends, nicknames and notes are sealed and this device does not have the key yet: enter your recovery key in Settings")]
    PrivateDataLocked,

    /// Single sign-on was asked for at a server whose sign-in options no longer include it (#768).
    #[error("This server doesn't support single sign-on")]
    SsoUnsupported,

    /// Account creation was asked for at a server with registration turned off (#768).
    #[error("This server has registration disabled")]
    RegistrationDisabled,

    /// The server wants more to create an account than a username and password (an email, a captcha, terms) (#768).
    #[error("This server needs more than a username and password to create an account. Create it on the server's website, then sign in here.")]
    RegistrationNeedsMore,

    #[error("{0}")]
    Other(String),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
