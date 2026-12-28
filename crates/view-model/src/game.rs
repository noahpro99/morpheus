//! The game someone is playing, shown in voice (#1057): the status text says
//! "Playing <name>"; a Steam game also carries its app id in an invisible tag
//! after the text, so other clients can show the game's icon. Old clients show
//! the plain text (the tag is zero-width characters, none of them whitespace, so
//! no server or client trims it).
//!
//! Icon source (decision on #1057): Steam's public CDN image for the app id,
//! fetched once by each viewer and cached on disk. The mxc route would need a
//! second place to carry the media id next to the status and an upload by the
//! sender; the CDN tells Steam the viewer's IP, so it is fetched only for a
//! game someone in a voice channel you can see is playing, once per game, and
//! when it cannot be fetched a controller glyph is drawn instead.

/// Starts the tag.
const TAG_START: char = '\u{2063}';
const ZERO: char = '\u{200B}';
const ONE: char = '\u{200C}';

/// What a "Playing" status says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Playing {
    /// The game's name.
    pub name: String,
    /// Its Steam app id, when the sender published one.
    pub app_id: Option<u32>,
}

impl Playing {
    /// The tip on its icon: "Playing Hades".
    pub fn tooltip(&self) -> String {
        format!("Playing {}", self.name)
    }

    /// Where its icon is fetched from (None: show the controller glyph).
    pub fn icon_url(&self) -> Option<String> {
        self.app_id.map(steam_icon_url)
    }

    /// The file the cached icon is kept in.
    pub fn cache_name(&self) -> Option<String> {
        self.app_id.map(|id| format!("steam-{id}.jpg"))
    }
}

pub use morpheus_core::steam_icon_url;

/// `text` with the app id as an invisible tag after it.
pub fn tag(text: &str, app_id: u32) -> String {
    let mut out = String::from(text);
    out.push(TAG_START);
    for bit in (0..32).rev() {
        out.push(if (app_id >> bit) & 1 == 1 { ONE } else { ZERO });
    }
    out
}

/// A status without its tag, and the app id the tag held.
pub fn split_tag(status: &str) -> (&str, Option<u32>) {
    let Some(at) = status.rfind(TAG_START) else {
        return (status, None);
    };
    let (text, rest) = (&status[..at], &status[at + TAG_START.len_utf8()..]);
    let mut id: u64 = 0;
    let mut bits = 0;
    for c in rest.chars() {
        match c {
            ZERO => id <<= 1,
            ONE => id = (id << 1) | 1,
            _ => return (text, None),
        }
        bits += 1;
    }
    match u32::try_from(id) {
        Ok(id) if bits == 32 && id != 0 => (text, Some(id)),
        _ => (text, None),
    }
}

/// The status as it reads: without the tag.
pub fn plain(status: &str) -> &str {
    split_tag(status).0
}

/// The game a status says is being played: only "Playing <name>" (Kind::Playing),
/// never listening, watching or a line of someone's own.
pub fn playing(status: Option<&str>) -> Option<Playing> {
    let (text, app_id) = split_tag(status?);
    let rest = text.trim().strip_prefix("Playing ")?;
    // The text may carry " - details"; the game is what comes before.
    let name = rest.split(" - ").next().unwrap_or(rest).trim();
    (!name.is_empty()).then(|| Playing { name: name.to_owned(), app_id })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tag_round_trips_and_is_invisible_text() {
        let tagged = tag("Playing Hades", 1145360);
        assert_ne!(tagged, "Playing Hades");
        assert!(tagged.chars().skip("Playing Hades".len()).all(|c| c.is_alphanumeric() == false && !c.is_whitespace()));
        assert_eq!(split_tag(&tagged), ("Playing Hades", Some(1145360)));
        assert_eq!(plain(&tagged), "Playing Hades");
        assert_eq!(tagged.trim(), tagged, "a server trimming whitespace keeps it");
    }

    #[test]
    fn untagged_and_damaged_tags_have_no_id() {
        assert_eq!(split_tag("Playing Hades"), ("Playing Hades", None));
        let cut = tag("Playing Hades", 7);
        let cut = &cut[..cut.len() - 3];
        assert_eq!(split_tag(cut).1, None);
        assert_eq!(split_tag(&format!("Playing X{TAG_START}abc")).1, None);
    }

    #[test]
    fn only_a_playing_status_is_a_game() {
        let p = playing(Some(&tag("Playing Hades", 1145360))).unwrap();
        assert_eq!(p, Playing { name: "Hades".into(), app_id: Some(1145360) });
        assert_eq!(p.tooltip(), "Playing Hades");
        assert!(p.icon_url().unwrap().contains("/1145360/"));
        assert_eq!(playing(Some("Playing chess")).unwrap().app_id, None);
        assert_eq!(playing(Some("Playing chess")).unwrap().icon_url(), None);
        assert_eq!(playing(Some("Playing Hades - level 3")).unwrap().name, "Hades");
        assert_eq!(playing(Some("Listening to Song - Artist")), None);
        assert_eq!(playing(Some("Watching a film")), None);
        assert_eq!(playing(Some("Playing ")), None);
        assert_eq!(playing(Some("In a meeting")), None);
        assert_eq!(playing(None), None);
    }
}
