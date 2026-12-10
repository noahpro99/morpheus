#![allow(clippy::expect_used)]
//! #854: messages sent in an encrypted DM must decrypt on the other person's
//! only device even when that device is an independent client (like Element:
//! its own crypto store, not cross-signed by the sender).
//!
//! Self-skips unless `MORPHEUS_TEST_HOMESERVER` is set.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use matrix_sdk::config::SyncSettings;
use matrix_sdk::ruma::events::room::encrypted::OriginalSyncRoomEncryptedEvent;
use matrix_sdk::ruma::events::room::message::OriginalSyncRoomMessageEvent;
use matrix_sdk::{Client, Room};
use morpheus_core::{Core, LoginRequest, Session, SessionStoreKind};
use tokio::time::{Instant, sleep};

fn hs() -> Option<String> {
    std::env::var("MORPHEUS_TEST_HOMESERVER").ok()
}

fn fresh_dir(tag: &str) -> std::path::PathBuf {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    std::env::temp_dir().join(format!("morpheus-dmkeys-{tag}-{nonce}"))
}

async fn new_account(homeserver: &str, name: &str) -> String {
    let http = matrix_sdk::reqwest::Client::new();
    let body = serde_json::json!({
        "type": "m.login.password",
        "identifier": { "type": "m.id.user", "user": "alice" },
        "password": "alice-password",
    });
    let login = http
        .post(format!("{homeserver}/_matrix/client/v3/login"))
        .header("content-type", "application/json")
        .body(body.to_string())
        .send()
        .await
        .expect("admin login")
        .text()
        .await
        .expect("body");
    let login: serde_json::Value = serde_json::from_str(&login).expect("json");
    let token = login["access_token"].as_str().expect("token").to_owned();
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let user = format!("{name}-{}-{}", std::process::id(), nonce % 100_000);
    let status = http
        .put(format!(
            "{homeserver}/_synapse/admin/v2/users/@{user}:localhost"
        ))
        .bearer_auth(&token)
        .header("content-type", "application/json")
        .body(serde_json::json!({ "password": format!("{user}-password") }).to_string())
        .send()
        .await
        .expect("create user")
        .status();
    assert!(status.is_success(), "creating {user}: {status}");
    let _ = http
        .post(format!("{homeserver}/_matrix/client/v3/logout"))
        .bearer_auth(&token)
        .send()
        .await;
    user
}

/// What an independent client (Element, say) saw.
#[derive(Clone, Default)]
struct Seen {
    decrypted: Arc<Mutex<Vec<String>>>,
    undecryptable: Arc<Mutex<usize>>,
}

impl Seen {
    fn bodies(&self) -> Vec<String> {
        self.decrypted.lock().expect("lock").clone()
    }
}

/// An independent device of `user`: its own matrix-sdk client and crypto
/// store, syncing in the background, joining every invite.
async fn independent_device(homeserver: &str, user: &str) -> (Client, Seen) {
    let client = Client::builder()
        .homeserver_url(homeserver)
        .sqlite_store(fresh_dir("indep"), None)
        .build()
        .await
        .expect("client");
    client
        .matrix_auth()
        .login_username(user, &format!("{user}-password"))
        .initial_device_display_name("Element-like")
        .send()
        .await
        .expect("login");
    let seen = Seen::default();
    let ok = seen.decrypted.clone();
    client.add_event_handler(move |ev: OriginalSyncRoomMessageEvent, _room: Room| {
        let ok = ok.clone();
        async move {
            ok.lock().expect("lock").push(ev.content.body().to_owned());
        }
    });
    let bad = seen.undecryptable.clone();
    client.add_event_handler(move |_ev: OriginalSyncRoomEncryptedEvent, _room: Room| {
        let bad = bad.clone();
        async move {
            *bad.lock().expect("lock") += 1;
        }
    });
    let sync_client = client.clone();
    tokio::spawn(async move {
        loop {
            for room in sync_client.invited_rooms() {
                let _ = room.join().await;
            }
            let _ = sync_client
                .sync_once(SyncSettings::default().timeout(Duration::from_secs(2)))
                .await;
        }
    });
    (client, seen)
}

async fn wait_for(seen: &Seen, bodies: &[String]) {
    let deadline = Instant::now() + Duration::from_secs(40);
    while Instant::now() < deadline {
        let got = seen.bodies();
        if bodies.iter().all(|b| got.contains(b)) {
            return;
        }
        sleep(Duration::from_millis(300)).await;
    }
    panic!(
        "the independent device never decrypted {:?}; it decrypted {:?} and could not decrypt {} events",
        bodies,
        seen.bodies(),
        seen.undecryptable.lock().expect("lock")
    );
}

async fn login(core: &Core, hs: &str, user: &str) -> Session {
    core.login(LoginRequest {
        homeserver: hs.into(),
        username: user.into(),
        password: format!("{user}-password"),
    })
    .await
    .expect("login")
}

async fn send(session: &Session, room: &matrix_sdk::ruma::OwnedRoomId, body: &str) {
    // A device just signed in learns of the room with its first sync.
    let deadline = Instant::now() + Duration::from_secs(30);
    let opened = loop {
        match session.timeline(room.clone()).await {
            Ok(opened) => break opened,
            Err(e) => {
                assert!(Instant::now() < deadline, "timeline: {e:?}");
                sleep(Duration::from_millis(500)).await;
            }
        }
    };
    opened.handle.send_text(body.to_owned()).await.expect("send");
    // Keep the timeline (and its send queue) alive until the message is out.
    sleep(Duration::from_secs(3)).await;
}

#[tokio::test]
async fn an_independent_device_decrypts_every_message_of_a_new_dm() {
    let Some(hs) = hs() else {
        eprintln!("MORPHEUS_TEST_HOMESERVER not set; skipping live test");
        return;
    };
    let (sender_name, peer_name) = (
        new_account(&hs, "dmsnd").await,
        new_account(&hs, "dmpeer").await,
    );
    // The peer's only device is signed in first, as in the report.
    let (peer, seen) = independent_device(&hs, &peer_name).await;
    let peer_id = peer.user_id().expect("peer").to_owned();

    let dir = fresh_dir("sender");
    let core = Core::with_session_store(&dir, SessionStoreKind::File).expect("core");
    let sender = login(&core, &hs, &sender_name).await;
    let room = sender.dm_with(peer_id.clone()).await.expect("dm");

    // The first message right after the DM is created.
    let first = "first after the DM was made".to_owned();
    send(&sender, &room, &first).await;
    wait_for(&seen, std::slice::from_ref(&first)).await;

    // More messages in the same session.
    let more: Vec<String> = (0..3).map(|i| format!("more {i}")).collect();
    for body in &more {
        send(&sender, &room, body).await;
    }
    wait_for(&seen, &more).await;

    // The app is closed and opened again: new messages still decrypt.
    sender.suspend().await.expect("suspend");
    drop(sender);
    let restarted = Core::with_session_store(&dir, SessionStoreKind::File).expect("core");
    let sender = restarted
        .restore_session()
        .await
        .expect("restore")
        .expect("a session");
    let after_restart = "right after the app restarted".to_owned();
    send(&sender, &room, &after_restart).await;
    wait_for(&seen, std::slice::from_ref(&after_restart)).await;

    // The peer adds a device: messages after that reach it too (the old
    // device stays, so both must decrypt).
    let (_second, second_seen) = independent_device(&hs, &peer_name).await;
    sleep(Duration::from_secs(3)).await;
    let after_new_device = "after the peer added a device".to_owned();
    send(&sender, &room, &after_new_device).await;
    wait_for(&seen, std::slice::from_ref(&after_new_device)).await;
    wait_for(&second_seen, std::slice::from_ref(&after_new_device)).await;
}

/// The report: the person reads the DM fine on Morpheus, but their Element
/// session shows "Waiting for this message". Their Morpheus session is
/// signed in first, the DM is made and used, and only then Element signs in
/// (an unverified device) - while the sender's app is closed, then reopened.
#[tokio::test]
async fn an_element_device_added_while_the_sender_was_away_gets_the_keys() {
    let Some(hs) = hs() else {
        eprintln!("MORPHEUS_TEST_HOMESERVER not set; skipping live test");
        return;
    };
    let (sender_name, peer_name) = (
        new_account(&hs, "dmsnd").await,
        new_account(&hs, "dmpeer").await,
    );
    let peer_core = Core::with_session_store(fresh_dir("peer"), SessionStoreKind::File).expect("core");
    let peer_morpheus = login(&peer_core, &hs, &peer_name).await;
    let peer_id = peer_morpheus.user_id().expect("peer").to_owned();

    let dir = fresh_dir("sender");
    let core = Core::with_session_store(&dir, SessionStoreKind::File).expect("core");
    let sender = login(&core, &hs, &sender_name).await;
    let room = sender.dm_with(peer_id.clone()).await.expect("dm");
    send(&sender, &room, "before element").await;

    // The sender's app goes away (killed), then Element signs in.
    sender.suspend().await.expect("suspend");
    drop(sender);
    let (_element, seen) = independent_device(&hs, &peer_name).await;
    sleep(Duration::from_secs(3)).await;

    // The app opens again and sends at once.
    let restarted = Core::with_session_store(&dir, SessionStoreKind::File).expect("core");
    let sender = restarted
        .restore_session()
        .await
        .expect("restore")
        .expect("a session");
    let first = "first after reopening".to_owned();
    send(&sender, &room, &first).await;
    wait_for(&seen, std::slice::from_ref(&first)).await;
}

/// A phone signed in to an account whose DM already exists (made on another
/// device of the sender), the peer having a Morpheus session and an Element-like one.
#[tokio::test]
async fn a_newly_signed_in_device_shares_keys_with_every_peer_device() {
    let Some(hs) = hs() else {
        eprintln!("MORPHEUS_TEST_HOMESERVER not set; skipping live test");
        return;
    };
    let (sender_name, peer_name) = (
        new_account(&hs, "dmsnd").await,
        new_account(&hs, "dmpeer").await,
    );
    let peer_core = Core::with_session_store(fresh_dir("peer"), SessionStoreKind::File).expect("core");
    let peer_morpheus = login(&peer_core, &hs, &peer_name).await;
    let peer_id = peer_morpheus.user_id().expect("peer").to_owned();
    let (_element, seen) = independent_device(&hs, &peer_name).await;

    let old_core = Core::with_session_store(fresh_dir("old"), SessionStoreKind::File).expect("core");
    let old = login(&old_core, &hs, &sender_name).await;
    let room = old.dm_with(peer_id).await.expect("dm");
    send(&old, &room, "from the old device").await;
    wait_for(&seen, &["from the old device".to_owned()]).await;

    let phone_core = Core::with_session_store(fresh_dir("phone"), SessionStoreKind::File).expect("core");
    let phone = login(&phone_core, &hs, &sender_name).await;
    let body = "from the new phone".to_owned();
    send(&phone, &room, &body).await;
    wait_for(&seen, std::slice::from_ref(&body)).await;
}
