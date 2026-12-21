//! Where the last run ended (#1006, #1010): the server whose channels the list showed, the tab and the room that was open. The phone apps
//! read it before the first frame and draw that place at once, and write it as the person moves; it is the device's, in the data folder, so
//! every app shares one rule (Android's `ui-state` preferences are to move onto it).

use std::path::Path;

use serde::{Deserialize, Serialize};

/// The file in the data folder (a JSON object).
pub const FILE: &str = "ui-state.json";

/// The place the app was left in. Every field is optional: none kept means the app's default.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kept {
    /// The rail entry (`ScopeItem.key`) the channel list showed.
    pub scope: Option<String>,
    /// The home's tab, by name.
    pub tab: Option<String>,
    /// The room that was open.
    pub room: Option<String>,
}

/// The kept place; nothing kept (or a file that cannot be read) is the default.
pub fn load(dir: &Path) -> Kept {
    std::fs::read(dir.join(FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Changes one field and writes the file.
pub fn update(dir: &Path, change: impl FnOnce(&mut Kept)) -> std::io::Result<()> {
    let mut kept = load(dir);
    change(&mut kept);
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join(FILE), serde_json::to_vec(&kept)?)
}

/// Forgets the place (sign-out): the next sign-in starts from the defaults.
pub fn clear(dir: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(dir.join(FILE)) {
        Err(err) if err.kind() != std::io::ErrorKind::NotFound => Err(err),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_place_the_app_was_left_in_comes_back_and_sign_out_forgets_it() {
        let dir = std::env::temp_dir().join(format!("morpheus-kept-ui-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(
            load(&dir),
            Kept::default(),
            "nothing kept on a fresh device"
        );
        update(&dir, |kept| kept.scope = Some("rooms".into())).expect("scope");
        update(&dir, |kept| kept.room = Some("!r:x".into())).expect("room");
        let kept = load(&dir);
        assert_eq!(
            kept.scope.as_deref(),
            Some("rooms"),
            "a later change keeps the earlier fields"
        );
        assert_eq!(kept.room.as_deref(), Some("!r:x"));
        update(&dir, |kept| kept.room = None).expect("close");
        assert_eq!(load(&dir).room, None, "a closed room is not reopened");
        clear(&dir).expect("clear");
        assert_eq!(load(&dir), Kept::default());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
