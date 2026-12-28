//! The game someone in voice is playing (#1057), for the phones: the same reading of the status the desktop
//! does (`morpheus_view_model::game`), and the game's icon (Steam's public image, kept on the device's disk by
//! the core).

use morpheus_view_model::game;

use crate::{FfiError, Morpheus};

/// A "Playing <game>" status.
#[derive(uniffi::Record)]
pub struct PlayingGame {
    pub name: String,
    /// The game's Steam app id; 0 when the status carries none (the controller glyph is drawn).
    pub app_id: u32,
    /// "Playing <name>", for the hover or long-press tip and the accessibility label.
    pub tooltip: String,
}

impl From<game::Playing> for PlayingGame {
    fn from(playing: game::Playing) -> Self {
        Self { tooltip: playing.tooltip(), app_id: playing.app_id.unwrap_or(0), name: playing.name }
    }
}

#[uniffi::export]
impl Morpheus {
    /// The game `user_id` is playing now (read from their profile each time), None for any other status.
    pub async fn playing_game(&self, user_id: String) -> Result<Option<PlayingGame>, FfiError> {
        let session = self.session()?;
        let user = morpheus_core::OwnedUserId::try_from(user_id.as_str())
            .map_err(|_| FfiError::Failed { reason: format!("{user_id} is not a Matrix ID") })?;
        let profile = session.profile(user).await?;
        Ok(game::playing(profile.status.as_deref()).map(PlayingGame::from))
    }

    /// The picture (JPEG bytes) of Steam game `app_id`: from the disk, else fetched once and kept. None when
    /// it cannot be had now.
    pub async fn game_icon(&self, app_id: u32) -> Result<Option<Vec<u8>>, FfiError> {
        Ok(self.session()?.game_icon(app_id).await?)
    }
}
