//! Morpheus's private account data (your friends, nicknames and notes) kept
//! so the homeserver cannot read it: each `dev.morpheus.<name>` content is
//! also stored sealed (ChaCha20-Poly1305) as `dev.morpheus.<name>.enc`, under
//! a 32-byte account key that lives in secret storage (SSSS, the same place
//! as the cross-signing keys, under the secret name
//! [`SECRET_NAME`]) and, once a device has it, in a file of the account's
//! folder.
//!
//! Nothing is ever lost on the way:
//! - turning encryption on seals what is there and leaves the plaintext
//!   copies, which devices that do not have the key (or are older) keep
//!   reading and writing;
//! - while a sealed copy exists, a device without the key does not write
//!   (it would be overwritten by a stale plaintext copy on the others);
//!   reading falls back to the plaintext copy, or says "locked" once
//!   [`remove_plaintext_copies`](Session::remove_plaintext_copies) emptied
//!   it, never an empty list;
//! - the layout and theme (`dev.morpheus.ui`) and the private marks (pinned,
//!   closed, ignored, muted_until) are sealed the same way (#194). The emoji
//!   packs (`im.ponies.*`) stay plaintext on purpose: they are a standard
//!   other clients read, and are not private (room members see the same
//!   pictures);
//! - a Morpheus older than a kind being sealed writes plaintext again; every
//!   sign-in on a device with the key folds such plaintext into the sealed
//!   copy ([`merge`]) and empties it, so a stale client's edits are kept (its
//!   removals are not) and the plaintext does not linger;
//! - the plaintext copies are removed only on request, after the sealed ones
//!   are written and read back equal.

use base64::{Engine as _, engine::general_purpose::STANDARD};
use chacha20poly1305::{
    ChaCha20Poly1305, Key, KeyInit, Nonce,
    aead::{Aead, Payload},
};
use matrix_sdk::ruma::{
    events::{AnyGlobalAccountDataEventContent, GlobalAccountDataEventType},
    serde::Raw,
};
use rand::RngCore as _;
use serde_json::{Value, json};

use crate::{CoreFuture, Error, Result, Session, people::read_account_data};

/// The secret in secret storage that holds the account key (base64).
pub const SECRET_NAME: &str = "dev.morpheus.account_key";
/// Account data saying the plaintext copies were removed.
const STATE_TYPE: &str = "dev.morpheus.enc.state";
const KEY_FILE: &str = "account_key";
const KEY_LEN: usize = 32;
const NONCE_LEN: usize = 12;

/// What is kept sealed.
pub const KINDS: [&str; 8] = [
    "dev.morpheus.friends",
    "dev.morpheus.nicknames",
    "dev.morpheus.notes",
    // The layout and theme, and the private marks (#194).
    "dev.morpheus.ui",
    "dev.morpheus.pinned",
    "dev.morpheus.closed",
    "dev.morpheus.ignored",
    "dev.morpheus.muted_until",
];

/// Where the sealed copy of `kind` lives.
pub fn sealed_type(kind: &str) -> String {
    format!("{kind}.enc")
}

/// `content` sealed under `key`, bound to `kind`.
pub fn seal(key: &[u8; KEY_LEN], kind: &str, content: &Value) -> Result<Value> {
    let cipher = ChaCha20Poly1305::new(&Key::from(*key));
    let mut nonce = [0u8; NONCE_LEN];
    rand::rng().fill_bytes(&mut nonce);
    let plaintext = serde_json::to_vec(content)?;
    let sealed = cipher
        .encrypt(&Nonce::from(nonce), Payload { msg: &plaintext, aad: kind.as_bytes() })
        .map_err(|_| Error::SessionCrypto)?;
    Ok(json!({
        "v": 1,
        "alg": "chacha20-poly1305",
        "n": STANDARD.encode(nonce),
        "ct": STANDARD.encode(sealed),
    }))
}

/// Whether `content` is a sealed blob.
pub fn is_sealed(content: &Value) -> bool {
    content.get("v").is_some() && content.get("ct").is_some() && content.get("n").is_some()
}

/// The content inside a sealed blob; an error for the wrong key, another
/// kind's blob or a damaged one.
pub fn open(key: &[u8; KEY_LEN], kind: &str, blob: &Value) -> Result<Value> {
    let bytes = |field: &str| {
        blob.get(field)
            .and_then(Value::as_str)
            .and_then(|s| STANDARD.decode(s).ok())
            .ok_or(Error::SessionCrypto)
    };
    if blob.get("v") != Some(&json!(1)) {
        return Err(Error::Other("a newer version of Morpheus sealed this data".into()));
    }
    let nonce: [u8; NONCE_LEN] = bytes("n")?.try_into().map_err(|_| Error::SessionCrypto)?;
    let ciphertext = bytes("ct")?;
    let plaintext = ChaCha20Poly1305::new(&Key::from(*key))
        .decrypt(&Nonce::from(nonce), Payload { msg: &ciphertext, aad: kind.as_bytes() })
        .map_err(|_| Error::SessionCrypto)?;
    Ok(serde_json::from_slice(&plaintext)?)
}

fn load_key(dir: &std::path::Path) -> Option<[u8; KEY_LEN]> {
    let text = crate::fs::read(&dir.join(KEY_FILE)).ok()?;
    let text = String::from_utf8(text).ok()?;
    STANDARD.decode(text.trim()).ok()?.try_into().ok()
}

fn save_key(dir: &std::path::Path, key: &[u8; KEY_LEN]) -> Result<()> {
    let path = dir.join(KEY_FILE);
    crate::fs::write(&path, STANDARD.encode(key).as_bytes())?;
    #[cfg(all(unix, not(target_arch = "wasm32")))]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

async fn write_raw(client: &matrix_sdk::Client, kind: &str, content: &Value) -> Result<()> {
    let raw: Raw<AnyGlobalAccountDataEventContent> =
        Raw::from_json(serde_json::value::to_raw_value(content)?);
    client
        .account()
        .set_account_data_raw(GlobalAccountDataEventType::from(kind), raw)
        .await?;
    Ok(())
}

async fn read_value(client: &matrix_sdk::Client, kind: &str) -> Result<Option<Value>> {
    read_value_with(client, kind, false).await
}

async fn read_value_with(client: &matrix_sdk::Client, kind: &str, local: bool) -> Result<Option<Value>> {
    Ok(crate::people::read_account_data_with(client, kind, local)
        .await?
        .and_then(|raw| raw.deserialize_as::<Value>().ok()))
}

async fn plaintext_removed(client: &matrix_sdk::Client) -> bool {
    plaintext_removed_with(client, false).await
}

async fn plaintext_removed_with(client: &matrix_sdk::Client, local: bool) -> bool {
    read_value_with(client, STATE_TYPE, local)
        .await
        .ok()
        .flatten()
        .is_some_and(|s| s.get("plaintext_removed") == Some(&json!(true)))
}

/// The content of `kind` as this device may read it: the sealed copy when
/// it holds the key, else the plaintext copy, else `Locked`.
pub(crate) async fn read_private(
    client: &matrix_sdk::Client,
    dir: &std::path::Path,
    kind: &str,
) -> Result<Option<Value>> {
    read_private_with(client, dir, kind, false).await
}

/// [`read_private`] from the local store alone when `local`.
pub(crate) async fn read_private_with(
    client: &matrix_sdk::Client,
    dir: &std::path::Path,
    kind: &str,
    local: bool,
) -> Result<Option<Value>> {
    let sealed = read_value_with(client, &sealed_type(kind), local)
        .await?
        .filter(is_sealed);
    match (sealed, load_key(dir)) {
        (Some(blob), Some(key)) => open(&key, kind, &blob).map(Some),
        (Some(_), None) => {
            if plaintext_removed_with(client, local).await {
                Err(Error::PrivateDataLocked)
            } else {
                read_value_with(client, kind, local).await
            }
        }
        (None, _) => read_value_with(client, kind, local).await,
    }
}

/// Stores `content` as `kind`: sealed (and, until the plaintext copies are
/// removed, in plaintext too) when this device has the key; refused while a
/// sealed copy exists that this device cannot update.
pub(crate) async fn write_private(
    client: &matrix_sdk::Client,
    dir: &std::path::Path,
    kind: &str,
    content: &Value,
) -> Result<()> {
    match load_key(dir) {
        Some(key) => {
            write_raw(client, &sealed_type(kind), &seal(&key, kind, content)?).await?;
            if !plaintext_removed(client).await {
                write_raw(client, kind, content).await?;
            }
            Ok(())
        }
        None => {
            let sealed_exists = read_value(client, &sealed_type(kind))
                .await?
                .is_some_and(|v| is_sealed(&v));
            if sealed_exists {
                return Err(Error::PrivateDataLocked);
            }
            write_raw(client, kind, content).await
        }
    }
}

/// Whether any sealed copy exists (so a new key must never be made).
async fn any_sealed(client: &matrix_sdk::Client) -> bool {
    for kind in KINDS {
        if read_value(client, &sealed_type(kind))
            .await
            .ok()
            .flatten()
            .is_some_and(|v| is_sealed(&v))
        {
            return true;
        }
    }
    false
}

/// Seals what is still in plaintext and then empties the plaintext copies,
/// by itself, on a device that has the account key (#195). Does nothing
/// without the key.
///
/// It runs at every sign-in, not only once: a Morpheus older than the
/// sealing (or than a kind being sealed) writes plaintext again, and a kind
/// added later (the layout and marks, #194) is plaintext on accounts that
/// sealed the first three. Whatever plaintext is found is folded into the
/// sealed copy (see [`merge`]) and emptied again.
pub(crate) async fn settle(client: &matrix_sdk::Client, dir: &std::path::Path) -> Result<()> {
    if load_key(dir).is_none() {
        return Ok(());
    }
    remove_plaintext(client, dir).await
}

/// [`settle`], logging instead of failing.
pub(crate) async fn settle_logged(client: &matrix_sdk::Client, dir: &std::path::Path) {
    if let Err(err) = settle(client, dir).await {
        tracing::warn!(%err, "sealing the private data");
    }
}

/// Reads the account key with the recovery key (making it, with `create`,
/// when there is none anywhere) and seals what this device can.
pub(crate) async fn adopt_and_settle(
    client: &matrix_sdk::Client,
    dir: &std::path::Path,
    recovery_key: &str,
    create: bool,
) {
    if let Err(err) = adopt_key(client, dir, recovery_key, create).await {
        tracing::warn!(%err, "reading the private data key");
        return;
    }
    settle_logged(client, dir).await;
}

/// Gets the account key out of secret storage (making it, with `create`,
/// when there is none) and keeps it on this device.
pub(crate) async fn adopt_key(
    client: &matrix_sdk::Client,
    dir: &std::path::Path,
    recovery_key: &str,
    create: bool,
) -> Result<bool> {
    let store = client
        .encryption()
        .secret_storage()
        .open_secret_store(recovery_key.trim())
        .await
        .map_err(|e| Error::Other(e.to_string()))?;
    let name = matrix_sdk::ruma::events::secret::request::SecretName::from(SECRET_NAME);
    let existing = store
        .get_secret(name.clone())
        .await
        .map_err(|e| Error::Other(e.to_string()))?
        .and_then(|s| STANDARD.decode(s.trim()).ok())
        .and_then(|b| <[u8; KEY_LEN]>::try_from(b).ok());
    let key = match existing {
        Some(key) => key,
        None if create && (load_key(dir).is_some() || !any_sealed(client).await) => {
            // This device's own copy goes back into a new secret storage;
            // else a new key, unless sealed data exists that it would orphan.
            let key = load_key(dir).unwrap_or_else(|| {
                let mut key = [0u8; KEY_LEN];
                rand::rng().fill_bytes(&mut key);
                key
            });
            store
                .put_secret(name, &STANDARD.encode(key))
                .await
                .map_err(|e| Error::Other(e.to_string()))?;
            key
        }
        None => return Ok(false),
    };
    save_key(dir, &key)?;
    Ok(true)
}

/// What this device knows about the sealing of the account's data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrivateDataState {
    /// Sealed copies exist (it was turned on, on some device).
    pub sealed: bool,
    /// This device holds the key and can read and write them.
    pub unlocked: bool,
    /// The plaintext copies were emptied.
    pub plaintext_removed: bool,
}

impl Session {
    /// Where sealing stands.
    pub fn private_data_state(&self) -> CoreFuture<PrivateDataState> {
        let (client, dir) = (self.client.clone(), self.dir.clone());
        self.core.run(async move {
            let mut sealed = false;
            for kind in KINDS {
                sealed |= read_value(&client, &sealed_type(kind))
                    .await?
                    .is_some_and(|v| is_sealed(&v));
            }
            Ok(PrivateDataState {
                sealed,
                unlocked: load_key(&dir).is_some(),
                plaintext_removed: plaintext_removed(&client).await,
            })
        })
    }

    /// Seals the friends, nicknames and notes and empties the plaintext
    /// copies, if this device has the account key and it was not done yet.
    /// Happens by itself (at sign-in, with a recovery key); this is for a
    /// caller that wants it now.
    pub fn settle_private_data(&self) -> CoreFuture<()> {
        let (client, dir) = (self.client.clone(), self.dir.clone());
        self.core.run(async move { settle(&client, &dir).await })
    }
}

/// The empty content of `kind`, what its plaintext copy is emptied to.
fn empty_content(kind: &str) -> Value {
    if kind == "dev.morpheus.friends" {
        json!({ "users": [] })
    } else {
        json!({})
    }
}

/// Whether `content` holds nothing (an emptied copy).
fn is_empty_content(content: &Value) -> bool {
    match content {
        Value::Null => true,
        Value::Object(map) => map.values().all(is_empty_content),
        Value::Array(items) => items.is_empty(),
        _ => false,
    }
}

/// `sealed` with what a plaintext copy holds folded in: the plaintext
/// entries win (it was written later, by a client that did not know about
/// the sealing) and lists (the friends) are joined. An older client's
/// removals are not seen, only what it added or changed.
pub fn merge(sealed: &Value, plain: &Value) -> Value {
    match (sealed, plain) {
        (Value::Object(a), Value::Object(b)) => {
            let mut out = a.clone();
            for (key, value) in b {
                let merged = match out.get(key) {
                    Some(old) => merge(old, value),
                    None => value.clone(),
                };
                out.insert(key.clone(), merged);
            }
            Value::Object(out)
        }
        (Value::Array(a), Value::Array(b)) => {
            let mut out = a.clone();
            for item in b {
                if !out.contains(item) {
                    out.push(item.clone());
                }
            }
            Value::Array(out)
        }
        (_, plain) => plain.clone(),
    }
}

/// Seals every kind that has plaintext in it (folded into its sealed copy,
/// if any), reads each sealed copy back, and only then empties the
/// plaintext copies, so nothing is lost. Devices without the key see
/// "locked" afterwards until they have recovered with the recovery key.
async fn remove_plaintext(client: &matrix_sdk::Client, dir: &std::path::Path) -> Result<()> {
    let key = load_key(dir).ok_or(Error::PrivateDataLocked)?;
    let mut to_empty = Vec::new();
    for kind in KINDS {
        let Some(plain) = read_value(client, kind).await? else {
            continue;
        };
        if is_sealed(&plain) || is_empty_content(&plain) {
            continue;
        }
        let sealed = match read_value(client, &sealed_type(kind)).await? {
            Some(blob) if is_sealed(&blob) => Some(open(&key, kind, &blob)?),
            _ => None,
        };
        let merged = match &sealed {
            Some(sealed) => merge(sealed, &plain),
            None => plain,
        };
        if sealed.as_ref() != Some(&merged) {
            write_raw(client, &sealed_type(kind), &seal(&key, kind, &merged)?).await?;
            // Read back: the sealed copy opens to what was meant.
            let blob = read_value(client, &sealed_type(kind))
                .await?
                .ok_or_else(|| Error::Other("the sealed copy did not arrive".into()))?;
            if open(&key, kind, &blob)? != merged {
                return Err(Error::Other(
                    "the sealed copy differs from the data; nothing was removed".into(),
                ));
            }
        }
        to_empty.push(kind);
    }
    if !plaintext_removed(client).await {
        write_raw(client, STATE_TYPE, &json!({ "plaintext_removed": true })).await?;
    }
    for kind in to_empty {
        write_raw(client, kind, &empty_content(kind)).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sealed_data_opens_only_with_its_key_and_kind() {
        let key = [7u8; KEY_LEN];
        let content = json!({ "@bob:x": "Bobby" });
        let blob = seal(&key, "dev.morpheus.nicknames", &content).expect("seal");
        assert!(is_sealed(&blob));
        assert!(!blob.to_string().contains("Bobby"));
        assert_eq!(open(&key, "dev.morpheus.nicknames", &blob).expect("open"), content);
        assert!(open(&[8u8; KEY_LEN], "dev.morpheus.nicknames", &blob).is_err(), "wrong key");
        assert!(open(&key, "dev.morpheus.notes", &blob).is_err(), "bound to its kind");
        let mut damaged = blob.clone();
        damaged["ct"] = json!("AAAA");
        assert!(open(&key, "dev.morpheus.nicknames", &damaged).is_err());
        let again = seal(&key, "dev.morpheus.nicknames", &content).expect("seal");
        assert_ne!(blob["n"], again["n"], "a fresh nonce each time");
        assert!(!is_sealed(&content));
        assert_eq!(sealed_type("dev.morpheus.notes"), "dev.morpheus.notes.enc");
    }

    #[test]
    fn plaintext_an_older_client_wrote_is_folded_into_the_sealed_copy() {
        let sealed = json!({ "theme": "dark", "rail": ["a", "b"], "users": ["@x:y"] });
        let plain = json!({ "theme": "light", "users": ["@x:y", "@z:y"], "new": 1 });
        let merged = merge(&sealed, &plain);
        assert_eq!(merged["theme"], "light", "the later write wins");
        assert_eq!(merged["rail"], json!(["a", "b"]), "what it did not touch stays");
        assert_eq!(merged["users"], json!(["@x:y", "@z:y"]), "lists are joined");
        assert_eq!(merged["new"], 1);
    }

    #[test]
    fn emptied_copies_hold_nothing() {
        for kind in KINDS {
            assert!(is_empty_content(&empty_content(kind)), "{kind}");
        }
        assert!(!is_empty_content(&json!({ "theme": "dark" })));
        assert!(!is_empty_content(&json!({ "!r:x": 0 })));
        assert!(!is_empty_content(&json!({ "users": ["@a:b"] })));
    }

    #[test]
    fn the_layout_and_marks_are_sealed_but_not_emoji_packs() {
        for kind in ["dev.morpheus.ui", "dev.morpheus.pinned", "dev.morpheus.closed", "dev.morpheus.ignored", "dev.morpheus.muted_until"] {
            assert!(KINDS.contains(&kind), "{kind}");
        }
        assert!(!KINDS.iter().any(|k| k.contains("emotes")));
    }

    #[test]
    fn a_newer_version_is_not_misread() {
        let key = [1u8; KEY_LEN];
        let mut blob = seal(&key, "dev.morpheus.notes", &json!({})).expect("seal");
        blob["v"] = json!(2);
        assert!(open(&key, "dev.morpheus.notes", &blob).is_err());
    }
}
