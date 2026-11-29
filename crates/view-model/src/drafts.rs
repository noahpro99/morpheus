//! Drafts (#593): what was typed in a room's message box and not sent, kept in a small file so closing the room or the app loses nothing
//! (the phone keeps them the same way). One JSON object, `{ "<account>|<room>": "<text>" }`, at most [`MAX`] entries (the oldest go).

use std::{collections::BTreeMap, path::Path};

const FILE: &str = "drafts.json";

/// How many drafts are kept.
pub const MAX: usize = 100;

fn key(account: &str, room: &str) -> String {
    format!("{account}|{room}")
}

fn read(dir: &Path) -> BTreeMap<String, (u64, String)> {
    let Some(text) = std::fs::read_to_string(dir.join(FILE)).ok() else { return BTreeMap::new() };
    let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(&text) else { return BTreeMap::new() };
    map.into_iter()
        .filter_map(|(k, v)| {
            let at = v.get("at")?.as_u64()?;
            let text = v.get("text")?.as_str()?.to_owned();
            Some((k, (at, text)))
        })
        .collect()
}

fn write(dir: &Path, drafts: &BTreeMap<String, (u64, String)>) {
    let object: serde_json::Map<String, serde_json::Value> =
        drafts.iter().map(|(k, (at, text))| (k.clone(), serde_json::json!({ "at": at, "text": text }))).collect();
    let _ = std::fs::create_dir_all(dir).and_then(|()| std::fs::write(dir.join(FILE), serde_json::Value::Object(object).to_string()));
}

/// The draft of `room` for `account`, if there is one.
pub fn get(dir: &Path, account: &str, room: &str) -> Option<String> {
    read(dir).remove(&key(account, room)).map(|(_, text)| text).filter(|text| !text.is_empty())
}

/// Keep `text` as the draft (an empty one forgets it); `now` orders the drafts so the oldest go over [`MAX`].
pub fn put(dir: &Path, account: &str, room: &str, text: &str, now: u64) {
    let mut drafts = read(dir);
    let k = key(account, room);
    if text.is_empty() {
        if drafts.remove(&k).is_none() {
            return;
        }
    } else {
        if drafts.get(&k).is_some_and(|(_, old)| old == text) {
            return;
        }
        drafts.insert(k, (now, text.to_owned()));
        while drafts.len() > MAX {
            let Some(oldest) = drafts.iter().min_by_key(|(_, (at, _))| *at).map(|(k, _)| k.clone()) else { break };
            drafts.remove(&oldest);
        }
    }
    write(dir, &drafts);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("morpheus-drafts-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn a_draft_is_kept_per_account_and_room_and_forgotten_when_empty() {
        let d = dir("kept");
        assert_eq!(get(&d, "@a:s", "!r"), None);
        put(&d, "@a:s", "!r", "hello", 1);
        put(&d, "@a:s", "!q", "other", 2);
        assert_eq!(get(&d, "@a:s", "!r").as_deref(), Some("hello"));
        assert_eq!(get(&d, "@b:s", "!r"), None, "another account has its own");
        put(&d, "@a:s", "!r", "", 3);
        assert_eq!(get(&d, "@a:s", "!r"), None);
        assert_eq!(get(&d, "@a:s", "!q").as_deref(), Some("other"));
    }

    #[test]
    fn the_oldest_drafts_go_over_the_limit() {
        let d = dir("limit");
        for n in 0..(MAX as u64 + 5) {
            put(&d, "@a:s", &format!("!r{n}"), "text", n + 1);
        }
        assert_eq!(get(&d, "@a:s", "!r0"), None);
        assert_eq!(get(&d, "@a:s", &format!("!r{}", MAX as u64 + 4)).as_deref(), Some("text"));
    }

    #[test]
    fn a_broken_file_reads_as_no_drafts() {
        let d = dir("broken");
        std::fs::create_dir_all(&d).expect("dir");
        std::fs::write(d.join(FILE), "not json").expect("write");
        assert_eq!(get(&d, "@a:s", "!r"), None);
    }
}
