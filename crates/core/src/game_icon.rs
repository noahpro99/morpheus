//! The icon of the game someone is playing (#1057): Steam's public image for
//! an app id, fetched once and kept on disk, so it is asked for once per game
//! and never when the game is not shown. When it cannot be fetched the caller
//! draws a controller glyph.

use crate::{CoreFuture, Session};

/// Steam's public image for an app (a wide capsule; drawn centre-cropped to a square).
pub fn steam_icon_url(app_id: u32) -> String {
    format!("https://cdn.cloudflare.steamstatic.com/steam/apps/{app_id}/capsule_184x69.jpg")
}

fn cache_path(dir: &std::path::Path, app_id: u32) -> std::path::PathBuf {
    dir.join("game-icons").join(format!("steam-{app_id}.jpg"))
}

impl Session {
    /// The picture of Steam app `app_id`: from the disk cache, else the CDN
    /// (then cached). None when there is none or it cannot be fetched now.
    pub fn game_icon(&self, app_id: u32) -> CoreFuture<Option<Vec<u8>>> {
        let dir = self.core.data_dir().to_path_buf();
        self.core.run(async move {
            let path = cache_path(&dir, app_id);
            if let Ok(bytes) = crate::fs::nonblocking::read(&path).await
                && !bytes.is_empty()
            {
                return Ok(Some(bytes));
            }
            let url = steam_icon_url(app_id);
            let http = crate::session::http_client();
            let fetched = crate::rt::timeout(
                std::time::Duration::from_secs(10),
                crate::session::fetch_image(&http, &url),
            )
            .await
            .ok()
            .flatten();
            if let Some(bytes) = &fetched {
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent).ok();
                }
                std::fs::write(&path, bytes).ok();
            }
            Ok(fetched)
        })
    }
}
