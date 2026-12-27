//! Calls over MatrixRTC, the way Element Call does them: the homeserver
//! names a LiveKit service (MSC4143 transports, else the client
//! well-known), which swaps a Matrix OpenID token for a LiveKit token, and
//! each device in the call publishes an `m.call.member` state event so
//! everyone in the room sees who is there. The media itself is LiveKit's
//! business (`morpheus-call`).

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};

use matrix_sdk::ruma::{
    MilliSecondsSinceUnixEpoch, OwnedEventId, OwnedRoomId, OwnedUserId,
    api::client::{
        account::request_openid_token,
        delayed_events::{
            DelayParameters, delayed_state_event,
            update_delayed_event::{self, UpdateAction},
        },
        state::get_state_event_for_key,
    },
    events::{
        Mentions, StateEventType,
        call::member::{
            ActiveFocus, ActiveLivekitFocus, Application, CallApplicationContent,
            CallMemberEventContent, CallMemberStateKey, CallScope, Focus, LivekitFocus,
        },
        relation::Reference,
        rtc::{
            decline::RtcDeclineEventContent,
            notification::{CallIntent, NotificationType, RtcNotificationEventContent},
        },
    },
};
use matrix_sdk::{
    deserialized_responses::EncryptionInfo,
    event_handler::{EventHandlerDropGuard, RawEvent},
    ruma::events::AnySyncTimelineEvent,
};
use serde_json::{Value, json};
use tracing::{debug, info};

use crate::{CoreFuture, Error, Session};

/// The MatrixRTC slot for a room's call (application `m.call`, room scope).
const CALL_SLOT: &str = "m.call#ROOM";

/// Where a homeserver lists its call services (MSC4143), in the order asked.
/// The stable one first: matrix.org serves only it (`org.matrix.msc4143.stable`),
/// and Element X (matrix-rust-sdk) asks it before the well-known.
const TRANSPORTS_PATHS: [&str; 2] = [
    "/_matrix/client/v1/rtc/transports",
    "/_matrix/client/unstable/org.matrix.msc4143/rtc/transports",
];

/// What a device needs to connect to a room's call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallCredentials {
    /// The LiveKit server (a `ws(s)://` URL).
    pub livekit_url: String,
    /// The LiveKit access token for this device in this room's call.
    pub jwt: String,
    /// The service that issued it (advertised in the membership event).
    pub service_url: String,
    /// In an encrypted room, the media is too: this device's fresh key,
    /// to share with the room ([`Session::send_call_key`]).
    pub media_key: Option<Vec<u8>>,
}

impl Session {
    /// Join the call in `room_id` (starting one if nobody is in it): get
    /// LiveKit credentials, and tell the room this device is in the call.
    /// The two go on together (the membership names the service, not the
    /// token), and what the homeserver does not change between calls (the
    /// call service, the OpenID token, whether it takes delayed events, a
    /// LiveKit token's lifetime) is remembered, see [`Session::prepare_calls`].
    pub fn join_call(&self, room_id: OwnedRoomId) -> CoreFuture<CallCredentials> {
        let session = self.clone();
        self.core.run(async move {
            let room = session.room(&room_id)?;
            let client = session.client.clone();
            let user_id = client.user_id().ok_or(Error::NoSession)?.to_owned();
            let device_id = client.device_id().ok_or(Error::NoSession)?.to_owned();

            // Keys sent to this device once the others see it in the call
            // come once: listened for before the membership goes out.
            listen_for_to_device_keys(&client);
            let mut services = livekit_services_cached(&client).await;
            if services.is_empty() {
                // The well-known may have timed out: once more, before giving up.
                crate::rt::sleep(TOKEN_RETRY[0]).await;
                services = livekit_services_cached(&client).await;
            }
            // Then the services the people already in the call use (tests
            // name the one service to use).
            if std::env::var_os("MORPHEUS_LIVEKIT_SERVICE").is_none() {
                for service in room_services(&room, &user_id, device_id.as_str()).await {
                    if !services.contains(&service) {
                        services.push(service);
                    }
                }
            }
            let Some(first_service) = services.first().cloned() else {
                return Err(Error::Other(
                    "this homeserver has no call service (LiveKit) set up".into(),
                ));
            };
            let encrypted = room
                .latest_encryption_state()
                .await
                .map(|state| state.is_encrypted())
                .unwrap_or(false);
            let state_key = member_state_key(user_id.clone(), device_id.as_str());

            // The token, and the membership (with its scheduled leave), at
            // once. A service that is down for a moment (matrix.org's has
            // answered 503) is asked again a few times before the join fails.
            let token = first_token(&services, &TOKEN_RETRY, |service| {
                let (client, room_id, user_id, device_id) = (&client, &room_id, &user_id, &device_id);
                async move {
                    livekit_token_cached(client, room_id, user_id, device_id.as_str(), &service, Role::Publisher)
                        .await
                }
            });
            let membership = async {
                ensure_calls_allowed(&room, &user_id).await?;
                // If this device vanishes (crash, battery, network), the
                // homeserver hangs up for it: a leave is scheduled now and
                // postponed for as long as the app keeps checking in.
                let _writing = membership_writes(&user_id, &room_id).lock_owned().await;
                stop_heartbeat(&user_id, &room_id);
                let content = member_content(&room_id, &device_id, &first_service);
                let joined_at = now_ms();
                // Without a delayed leave to catch a crash the membership is short-lived and
                // renewed; whether there will be one is known from the start unless the
                // homeserver turns it down just now.
                let value = stamped(&content, joined_at, !delayed_expected(&client));
                // Kept, so the media state can be added to it later.
                if let Ok(mut kept) = memberships().lock() {
                    kept.insert(
                        (user_id.clone(), room_id.clone()),
                        (state_key.as_ref().to_owned(), value.clone()),
                    );
                }
                let others_in_call = call_participants(&room).iter().any(|u| *u != user_id);
                let (armed, sent) = futures_util::future::join(
                    schedule_leave(&client, &room_id, &user_id, &state_key),
                    room.send_state_event_raw(
                        &StateEventType::CallMember.to_string(),
                        state_key.as_ref(),
                        value,
                    ),
                )
                .await;
                let sent = sent?;
                if !armed {
                    let renewal = crate::rt::spawn(renew_membership(room.clone(), user_id.clone(), joined_at));
                    if let Ok(mut r) = renewals().lock() {
                        r.insert((user_id.clone(), room_id.clone()), renewal);
                    }
                }
                Ok::<_, Error>((sent.event_id, others_in_call, joined_at, armed))
            };
            let (credentials, membership) = futures_util::future::join(token, membership).await;
            let (event_id, others_in_call, joined_at, armed) = match (credentials.as_ref(), membership) {
                (Ok(_), Ok(done)) => done,
                (credentials, membership) => {
                    // One half failed: the other must not stay behind.
                    if membership.is_ok() {
                        let _ = leave_now(&session, &room, &client, &user_id, &device_id).await;
                    }
                    return match credentials {
                        Err(err) => Err(Error::Other(err.message.clone())),
                        Ok(_) => Err(membership.err().unwrap_or(Error::NoSession)),
                    };
                }
            };
            let mut credentials = credentials?;
            info!(
                service = %service_name(&credentials.service_url),
                can_publish = ?publish_rights(&credentials.jwt),
                foci_known = services.len(),
                "joining the call: publishing on this focus"
            );
            if credentials.service_url != first_service {
                // The first service refused: the membership names the one that answered.
                let content = stamped(
                    &member_content(&room_id, &device_id, &credentials.service_url),
                    joined_at,
                    !armed,
                );
                let _writing = membership_writes(&user_id, &room_id).lock_owned().await;
                // Not if a hang-up came meanwhile (it took the membership):
                // that would put this device back in the call.
                let still_in = memberships().lock().is_ok_and(|mut kept| {
                    let key = (user_id.clone(), room_id.clone());
                    if !kept.contains_key(&key) {
                        return false;
                    }
                    kept.insert(key, (state_key.as_ref().to_owned(), content.clone()));
                    true
                });
                if still_in {
                    room.send_state_event_raw(&StateEventType::CallMember.to_string(), state_key.as_ref(), content)
                        .await?;
                }
            }
            if encrypted {
                use rand::RngCore as _;
                let mut key = vec![0u8; 16];
                rand::rng().fill_bytes(&mut key);
                credentials.media_key = Some(key);
            }
            // The ring goes out on its own: nothing waits for it.
            let ring_room = room.clone();
            let ring_user = user_id.clone();
            let ring_device = device_id.to_string();
            crate::rt::spawn(async move {
                if let Err(err) = ring_if_direct(&ring_room, &ring_user, others_in_call, event_id, &ring_device).await {
                    debug!(%err, "could not ring");
                }
            });
            Ok(credentials)
        })
    }

    /// Leave the call in `room_id`: this device's membership is cleared.
    pub fn leave_call(&self, room_id: OwnedRoomId) -> CoreFuture<()> {
        let session = self.clone();
        self.core.run(async move {
            let room = session.room(&room_id)?;
            let client = session.client.clone();
            let user_id = client.user_id().ok_or(Error::NoSession)?.to_owned();
            let device_id = client.device_id().ok_or(Error::NoSession)?.to_owned();
            if let Ok(mut kept) = memberships().lock() {
                kept.remove(&(user_id.clone(), room_id.clone()));
            }
            // After any membership write already on its way (a media state
            // update sent just before hanging up must not land after the
            // leave, putting this device back in the call for hours).
            let _writing = membership_writes(&user_id, &room_id).lock_owned().await;
            // The scheduled leave, sent now: one request, so nothing is lost if
            // the app dies right after (cancelling it and then sending a leave
            // could leave a ghost for hours).
            if let Some(delay_id) = stop_heartbeat(&user_id, &room_id)
                && update_delay(&client, delay_id, UpdateAction::Send)
                    .await
                    .is_ok()
            {
                // The leave was sent; make sure the server shows it (#497): a name that stays in a voice channel for long is a leave that did not land.
                session.verify_left(room.clone(), user_id.clone(), device_id.clone());
                return Ok(());
            }
            room.send_state_event_for_key(
                &member_state_key(user_id.clone(), device_id.as_str()),
                CallMemberEventContent::new_empty(None),
            )
            .await?;
            session.verify_left(room.clone(), user_id.clone(), device_id.clone());
            Ok(())
        })
    }

    /// Clear any call membership this device left behind (a crash, a kill, a
    /// reload that did not say goodbye): at start the app has no call session,
    /// so a membership under this device's name only shows a ghost — the others
    /// see it in the call, and the app itself shows a call with no controls
    /// (#813). Rooms where nothing was cleared are left out of the answer.
    pub fn leave_stale_calls(&self) -> CoreFuture<Vec<OwnedRoomId>> {
        let session = self.clone();
        self.core.run(async move {
            use matrix_sdk::deserialized_responses::RawAnySyncOrStrippedState;
            let client = session.client.clone();
            let (Some(user_id), Some(device_id)) = (
                client.user_id().map(ToOwned::to_owned),
                client.device_id().map(ToOwned::to_owned),
            ) else {
                return Ok(Vec::new());
            };
            let mut cleared = Vec::new();
            for room in client.joined_rooms() {
                let Ok(events) = room.get_state_events(StateEventType::CallMember).await else {
                    continue;
                };
                for raw in events {
                    let RawAnySyncOrStrippedState::Sync(raw) = raw else {
                        continue;
                    };
                    let Ok(event) = raw.deserialize_as::<Value>() else {
                        continue;
                    };
                    let content = &event["content"];
                    // Left memberships carry no device: only a live one is ours to clear.
                    if event["sender"].as_str() != Some(user_id.as_str())
                        || content.get("device_id").and_then(Value::as_str)
                            != Some(device_id.as_str())
                    {
                        continue;
                    }
                    let state_key = event["state_key"]
                        .as_str()
                        .map(ToOwned::to_owned)
                        .unwrap_or_else(|| {
                            member_state_key(user_id.clone(), device_id.as_str())
                                .as_ref()
                                .to_owned()
                        });
                    let empty = serde_json::to_value(CallMemberEventContent::new_empty(None))
                        .unwrap_or_default();
                    match room
                        .send_state_event_raw(
                            &StateEventType::CallMember.to_string(),
                            &state_key,
                            empty,
                        )
                        .await
                    {
                        Ok(_) => cleared.push(room.room_id().to_owned()),
                        Err(err) => debug!(%err, "call: could not clear a stale membership"),
                    }
                }
            }
            if !cleared.is_empty() {
                info!(rooms = cleared.len(), "call: cleared memberships this device left behind");
            }
            Ok(cleared)
        })
    }
}

/// Element Call's state key: `_@user:server_DEVICE_m.call`.
fn member_state_key(user_id: OwnedUserId, device_id: &str) -> CallMemberStateKey {
    CallMemberStateKey::new(user_id, Some(format!("{device_id}_m.call")), true)
}

/// Everyone in the room's call, preserving multiple device sessions of the same user.
pub(crate) fn call_participants(room: &matrix_sdk::Room) -> Vec<OwnedUserId> {
    room.active_room_call_participants().to_vec()
}

/// The LiveKit token services the homeserver points at: the MSC4143
/// transports endpoint, else `org.matrix.msc4143.rtc_foci` in the client
/// well-known (on the server name's domain, then on the homeserver itself).
async fn livekit_services(client: &matrix_sdk::Client) -> Vec<String> {
    // Tests stand a different token service in front (one naming people as
    // matrix.org's does).
    if let Ok(service) = std::env::var("MORPHEUS_LIVEKIT_SERVICE") {
        return vec![service];
    }
    let http = client.http_client();
    let homeserver = client.homeserver().to_string();
    let homeserver = homeserver.trim_end_matches('/');
    let token = client.access_token().unwrap_or_default();

    for path in TRANSPORTS_PATHS {
        let transports =
            get_json(http.get(format!("{homeserver}{path}")).bearer_auth(&token)).await;
        let found = services_in(transports.as_ref().and_then(|v| v.get("rtc_transports")));
        if !found.is_empty() {
            return found;
        }
    }

    let mut well_knowns = Vec::new();
    if let Some(user) = client.user_id() {
        well_knowns.push(format!(
            "https://{}/.well-known/matrix/client",
            user.server_name()
        ));
    }
    well_knowns.push(format!("{homeserver}/.well-known/matrix/client"));
    for url in well_knowns {
        let body = get_json(http.get(url)).await;
        let found = services_in(
            body.as_ref()
                .and_then(|v| v.get("org.matrix.msc4143.rtc_foci")),
        );
        if !found.is_empty() {
            return found;
        }
    }
    Vec::new()
}

fn services_in(list: Option<&Value>) -> Vec<String> {
    list.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|t| t.get("type").and_then(Value::as_str) == Some("livekit"))
        .filter_map(|t| t.get("livekit_service_url").and_then(Value::as_str))
        .map(|url| url.trim_end_matches('/').to_owned())
        .collect()
}

async fn get_json(request: matrix_sdk::reqwest::RequestBuilder) -> Option<Value> {
    let response = request.timeout(Duration::from_secs(10)).send().await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    serde_json::from_str(&response.text().await.ok()?).ok()
}

/// Why a call service gave no token: `transient` when asking again later
/// may work (5xx, 429, a timeout, no connection), else it refused.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ServiceError {
    transient: bool,
    /// Plain words for people, naming the service (never its error page).
    message: String,
}

impl ServiceError {
    fn transient(message: String) -> Self {
        Self { transient: true, message }
    }
}

impl From<ServiceError> for Error {
    fn from(err: ServiceError) -> Self {
        Error::Other(err.message)
    }
}

/// A call service as people know it: its host.
fn service_name(service: &str) -> &str {
    let rest = service.split_once("://").map_or(service, |(_, rest)| rest);
    rest.split('/').next().unwrap_or(rest)
}

/// What a token service's answer `status` (with body `text`) means.
fn service_refusal(service: &str, status: u16, reason: &str, text: &str) -> ServiceError {
    let name = service_name(service);
    // A JSON error says why; an HTML page (nginx, a proxy) only repeats the status.
    let why = serde_json::from_str::<Value>(text)
        .ok()
        .and_then(|v| v.get("error").and_then(Value::as_str).map(str::to_owned))
        .filter(|why| !why.contains('<'))
        .map(|why| format!(": {why}"))
        .unwrap_or_default();
    let transient = status >= 500 || status == 429 || status == 408;
    let message = if transient {
        format!("the call service ({name}) is unavailable right now ({status} {reason}){why}")
    } else {
        format!("the call service ({name}) refused this call ({status} {reason}){why}")
    };
    ServiceError { transient, message }
}

/// How long a join waits before asking the call services again, after each
/// round in which none gave a token for a reason that may pass.
const TOKEN_RETRY: [Duration; 3] = [
    Duration::from_millis(500),
    Duration::from_millis(1500),
    Duration::from_secs(3),
];

/// The first token any of `services` gives (`fetch` asks one), trying them
/// in order and, while some failure may pass (an outage, a timeout), again
/// after each of `delays`. A service that refused outright is not asked
/// again. The error is the last service's, in plain words.
async fn first_token<F, Fut>(
    services: &[String],
    delays: &[Duration],
    mut fetch: F,
) -> Result<CallCredentials, ServiceError>
where
    F: FnMut(String) -> Fut,
    Fut: std::future::Future<Output = Result<CallCredentials, ServiceError>>,
{
    let mut refused: Vec<&String> = Vec::new();
    let mut last = None;
    for round in 0..=delays.len() {
        for service in services {
            if refused.contains(&service) {
                continue;
            }
            match fetch(service.clone()).await {
                Ok(found) => return Ok(found),
                Err(err) => {
                    debug!(%service, err = %err.message, round, "call service gave no token");
                    if !err.transient {
                        refused.push(service);
                    }
                    last = Some(err);
                }
            }
        }
        if refused.len() == services.len() {
            break;
        }
        if let Some(delay) = delays.get(round) {
            crate::rt::sleep(*delay).await;
        }
    }
    Err(last.unwrap_or_else(|| {
        ServiceError::transient("this homeserver has no call service (LiveKit) set up".into())
    }))
}

/// The call services the people already in `room`'s call use (their
/// memberships' preferred foci), other than this device's.
async fn room_services(
    room: &matrix_sdk::Room,
    user_id: &OwnedUserId,
    device_id: &str,
) -> Vec<String> {
    use matrix_sdk::deserialized_responses::RawAnySyncOrStrippedState;
    let Ok(events) = room.get_state_events(StateEventType::CallMember).await else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for raw in events {
        let RawAnySyncOrStrippedState::Sync(raw) = raw else {
            continue;
        };
        let Ok(event) = raw.deserialize_as::<Value>() else {
            continue;
        };
        let content = &event["content"];
        match content.get("device_id").and_then(Value::as_str) {
            // Left (an empty membership), or this device's own.
            None => continue,
            Some(device)
                if device == device_id && event["sender"].as_str() == Some(user_id.as_str()) =>
            {
                continue;
            }
            Some(_) => {}
        }
        for url in services_in(content.get("foci_preferred")) {
            if !found.contains(&url) {
                found.push(url);
            }
        }
    }
    found
}

/// The requests that swap `openid` for a LiveKit token, in the order they
/// are tried (the next only where the one before is missing). `/sfu/get`
/// first, as Element Call's publisher asks: it names this device
/// `@user:server:DEVICE` in LiveKit, the name Element Call looks for a
/// member under (`/get_token`'s hashed name it never finds).
fn token_requests(
    room_id: &OwnedRoomId,
    user_id: &OwnedUserId,
    device_id: &str,
    openid: &Value,
) -> [(&'static str, Value); 2] {
    [
        (
            "sfu/get",
            json!({ "room": room_id, "openid_token": openid, "device_id": device_id }),
        ),
        (
            "get_token",
            json!({
                "room_id": room_id,
                "slot_id": CALL_SLOT,
                "openid_token": openid,
                "member": {
                    "id": format!("{device_id}_m.call"),
                    "claimed_user_id": user_id,
                    "claimed_device_id": device_id,
                },
            }),
        ),
    ]
}

/// Swap an OpenID token for a LiveKit one at `service` (`/sfu/get`, or
/// `/get_token` where that is gone).
async fn livekit_token(
    client: &matrix_sdk::Client,
    room_id: &OwnedRoomId,
    user_id: &OwnedUserId,
    device_id: &str,
    service: &str,
    role: Role,
) -> Result<CallCredentials, ServiceError> {
    let name = service_name(service);
    let openid = client
        .send(request_openid_token::v3::Request::new(user_id.clone()))
        .await
        .map_err(|err| {
            ServiceError::transient(format!(
                "the homeserver gave no sign-in token for the call service: {err}"
            ))
        })?;
    let openid = json!({
        "access_token": openid.access_token,
        "token_type": openid.token_type.to_string(),
        "matrix_server_name": openid.matrix_server_name.to_string(),
        "expires_in": openid.expires_in.as_secs(),
    });
    let mut attempts = token_requests(room_id, user_id, device_id, &openid);
    if role == Role::Subscriber {
        attempts.reverse();
    }
    let http = client.http_client();
    let mut last = ServiceError::transient(format!("the call service ({name}) did not answer"));
    for (path, body) in attempts {
        let response = http
            .post(format!("{service}/{path}"))
            .header("Content-Type", "application/json")
            .body(body.to_string())
            .timeout(Duration::from_secs(10))
            .send()
            .await
            .map_err(|err| {
                let what = if err.is_timeout() {
                    "did not answer in time"
                } else {
                    "could not be reached"
                };
                debug!(%service, %err, "call service unreachable");
                ServiceError::transient(format!("the call service ({name}) {what}"))
            })?;
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        if status.is_success() {
            let lacking = |what: &str| ServiceError {
                transient: false,
                message: format!("the call service ({name}) gave an answer without {what}"),
            };
            let body: Value = serde_json::from_str(&text).map_err(|_| lacking("a token"))?;
            let field = |field: &str| {
                body.get(field)
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .ok_or_else(|| lacking(&format!("`{field}`")))
            };
            // Which service, asked how, and what it let this device do: the
            // LiveKit room and name as short ids (they are hashes of the
            // room and the person, or the person's id).
            let jwt = field("jwt")?;
            let claims = jwt_claims(&jwt).unwrap_or_default();
            let short = |v: &Value| v.as_str().map(short_id).unwrap_or_default();
            info!(
                service = %service_name(service),
                endpoint = path,
                ?role,
                can_publish = ?publish_rights(&jwt),
                livekit_room = %short(&claims["video"]["room"]),
                livekit_identity = %short(&claims["sub"]),
                "call service gave a token"
            );
            return Ok(CallCredentials {
                livekit_url: field("url")?,
                jwt,
                service_url: service.to_owned(),
                media_key: None,
            });
        }
        debug!(%service, %status, body = %text, "call service refused a token");
        last = service_refusal(
            service,
            status.as_u16(),
            status.canonical_reason().unwrap_or(""),
            &text,
        );
        // Only a missing endpoint is worth the other one.
        if status.as_u16() != 404 && status.as_u16() != 405 {
            break;
        }
    }
    Err(last)
}

/// How long after this device stops checking in the homeserver hangs up for it.
const LEAVE_DELAY: Duration = Duration::from_secs(10);
/// How often a device in a call checks in (well inside [`LEAVE_DELAY`]).
const HEARTBEAT: Duration = Duration::from_secs(4);

type Heartbeats = Mutex<HashMap<(OwnedUserId, OwnedRoomId), (crate::rt::JoinHandle<()>, Arc<Mutex<String>>)>>;

/// How long a membership lasts when nothing postpones a delayed leave for it (a
/// homeserver without delayed events): short, and renewed ([`renew_membership`]), so
/// a device that vanished drops out of the call for everyone within about a minute.
const FALLBACK_EXPIRY: Duration = Duration::from_secs(40);
/// How often such a membership is renewed.
const RENEW_EVERY: Duration = Duration::from_secs(15);

type Renewals = Mutex<HashMap<(OwnedUserId, OwnedRoomId), crate::rt::JoinHandle<()>>>;

fn renewals() -> &'static Renewals {
    static RENEWALS: OnceLock<Renewals> = OnceLock::new();
    RENEWALS.get_or_init(Default::default)
}

/// The running heartbeat (and delayed leave id) per account and room.
fn heartbeats() -> &'static Heartbeats {
    static HEARTBEATS: OnceLock<Heartbeats> = OnceLock::new();
    HEARTBEATS.get_or_init(Default::default)
}

/// Stop checking in for a call; returns the delayed leave it kept postponed.
fn stop_heartbeat(user_id: &OwnedUserId, room_id: &OwnedRoomId) -> Option<String> {
    if let Some(task) = renewals()
        .lock()
        .ok()
        .and_then(|mut r| r.remove(&(user_id.clone(), room_id.clone())))
    {
        task.abort();
    }
    let (task, delay_id) = heartbeats()
        .lock()
        .ok()?
        .remove(&(user_id.clone(), room_id.clone()))?;
    task.abort();
    let id = delay_id.lock().ok()?.clone();
    Some(id)
}

/// Whether a delayed leave is armed for this device in `room_id`'s call now: if the app
/// is killed, the homeserver hangs up for it within [`LEAVE_DELAY`].
pub(crate) fn delayed_leave_armed(user_id: &OwnedUserId, room_id: &OwnedRoomId) -> bool {
    heartbeats()
        .lock()
        .is_ok_and(|b| b.contains_key(&(user_id.clone(), room_id.clone())))
}

async fn heartbeat(
    client: matrix_sdk::Client,
    room_id: OwnedRoomId,
    state_key: CallMemberStateKey,
    delay_id: Arc<Mutex<String>>,
) {
    loop {
        crate::rt::sleep(HEARTBEAT).await;
        let id = delay_id.lock().map(|id| id.clone()).unwrap_or_default();
        if let Err(err) = update_delay(&client, id, UpdateAction::Restart).await {
            // The homeserver forgot the delayed leave (it fired, or a restart): arm a
            // new one, or the next crash would leave this device in the call for hours.
            tracing::warn!(%err, "call heartbeat: the delayed leave is gone, arming another");
            if let Ok(new_id) = send_delayed_leave(&client, &room_id, &state_key).await
                && let Ok(mut id) = delay_id.lock()
            {
                *id = new_id;
            }
        }
    }
}

/// Ask the homeserver to hang up for this device in [`LEAVE_DELAY`] unless postponed.
async fn send_delayed_leave(
    client: &matrix_sdk::Client,
    room_id: &OwnedRoomId,
    state_key: &CallMemberStateKey,
) -> Result<String, matrix_sdk::Error> {
    let request = delayed_state_event::unstable::Request::new(
        room_id.clone(),
        state_key.as_ref().to_owned(),
        DelayParameters::Timeout { timeout: LEAVE_DELAY },
        &CallMemberEventContent::new_empty(None),
    )
    .map_err(|err| matrix_sdk::Error::UnknownError(Box::new(err)))?;
    Ok(client.send(request).await?.delay_id)
}

/// Restart, send or cancel a delayed event (both unstable MSC4140 shapes).
async fn update_delay(
    client: &matrix_sdk::Client,
    delay_id: String,
    action: UpdateAction,
) -> crate::Result<()> {
    let newer = client
        .send(update_delayed_event::unstable_v2::Request::new(
            delay_id.clone(),
            action.clone(),
        ))
        .await;
    if newer.is_ok() {
        return Ok(());
    }
    client
        .send(update_delayed_event::unstable_v1::Request::new(
            delay_id, action,
        ))
        .await?;
    Ok(())
}

/// Members need permission to post their call membership (state). Rooms
/// Morpheus creates allow it; in others an admin joining turns it on, and
/// anyone else is told why they can't.
async fn ensure_calls_allowed(room: &matrix_sdk::Room, user_id: &OwnedUserId) -> crate::Result<()> {
    let levels = room
        .power_levels()
        .await
        .map_err(|err| Error::Other(format!("reading power levels: {err}")))?;
    let needed = levels
        .events
        .get(&StateEventType::CallMember.to_string().into())
        .copied()
        .unwrap_or(levels.state_default);
    if levels.users_default >= needed {
        return Ok(());
    }
    // Members can't join; whoever may change that turns calls on for all.
    if levels.user_can_send_state(user_id, StateEventType::RoomPowerLevels) {
        return allow_calls(room).await;
    }
    if levels.user_can_send_state(user_id, StateEventType::CallMember) {
        return Ok(());
    }
    // What this device knows may be behind: an admin may have just turned
    // calls on by joining (the change not synced here yet). The server says.
    if server_allows_calls(room, user_id).await.unwrap_or(false) {
        return Ok(());
    }
    Err(Error::Other(
        "calls aren't allowed in this room; an admin can turn them on by joining one".into(),
    ))
}

/// Whether `user_id` may post its call membership in `room`, by the power
/// levels the server has now.
async fn server_allows_calls(room: &matrix_sdk::Room, user_id: &OwnedUserId) -> crate::Result<bool> {
    let current = room
        .client()
        .send(get_state_event_for_key::v3::Request::new(
            room.room_id().to_owned(),
            StateEventType::RoomPowerLevels,
            String::new(),
        ))
        .await?;
    let content: Value = serde_json::from_str(current.event_or_content.get())?;
    let level = |v: &Value| v.as_i64();
    let needed = level(&content["events"][StateEventType::CallMember.to_string()])
        .or_else(|| level(&content["state_default"]))
        .unwrap_or(50);
    let mine = level(&content["users"][user_id.as_str()])
        .or_else(|| level(&content["users_default"]))
        .unwrap_or(0);
    Ok(mine >= needed)
}

/// Let every member join calls in `room` (power level 0 for the membership).
pub(crate) async fn allow_calls(room: &matrix_sdk::Room) -> crate::Result<()> {
    // From the server, not the local store: a fresh room may not have
    // synced yet, and writing back a partial event would wipe the rest.
    let current = room
        .client()
        .send(get_state_event_for_key::v3::Request::new(
            room.room_id().to_owned(),
            StateEventType::RoomPowerLevels,
            String::new(),
        ))
        .await?;
    let mut content: Value = serde_json::from_str(current.event_or_content.get())?;
    if !content.is_object() {
        return Err(Error::Other("unexpected power levels".into()));
    }
    if content["events"][StateEventType::CallMember.to_string()] == json!(0) {
        return Ok(());
    }
    if !content["events"].is_object() {
        content["events"] = json!({});
    }
    content["events"][StateEventType::CallMember.to_string()] = json!(0);
    room.send_state_event_raw("m.room.power_levels", "", content)
        .await?;
    Ok(())
}

/// One device in a room's call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallMember {
    pub user_id: OwnedUserId,
    pub device_id: String,
    /// The LiveKit identities this device can show up as (the token
    /// service derives them from the user and device), for matching
    /// LiveKit's speaking reports to people.
    pub livekit_identities: Vec<String>,
    /// The call service (its focus: the SFU behind it) this device
    /// publishes on, its membership's first preferred focus, as Element
    /// Call's `multi_sfu` reads it. `None` for a focus that is not LiveKit.
    pub service: Option<String>,
}

impl Session {
    /// Who is in `room_id`'s call now (memberships past their expiry left
    /// out), as the room list shows it.
    pub fn call_participants(&self, room_id: OwnedRoomId) -> CoreFuture<Vec<OwnedUserId>> {
        let session = self.clone();
        self.core
            .run(async move { Ok(call_participants(&session.room(&room_id)?)) })
    }

    /// The devices currently in `room_id`'s call.
    pub fn call_members(&self, room_id: OwnedRoomId) -> CoreFuture<Vec<CallMember>> {
        let session = self.clone();
        self.core.run(async move {
            let room = session.room(&room_id)?;
            let events = room
                .get_state_events_static::<CallMemberEventContent>()
                .await?;
            let mut members = Vec::new();
            for raw in events {
                let Ok(matrix_sdk::deserialized_responses::SyncOrStrippedState::Sync(event)) =
                    raw.deserialize()
                else {
                    continue;
                };
                let Some(original) = event.as_original() else {
                    continue;
                };
                for membership in original
                    .content
                    .active_memberships(Some(original.origin_server_ts))
                {
                    let device_id = membership.device_id().to_string();
                    let user_id = original.state_key.user_id().to_owned();
                    #[allow(unreachable_patterns)]
                    let service = membership.foci_preferred().iter().find_map(|focus| match focus {
                        Focus::Livekit(focus) => {
                            Some(focus.service_url.trim_end_matches('/').to_owned())
                        }
                        _ => None,
                    });
                    members.push(CallMember {
                        service,
                        livekit_identities: livekit_identities(&user_id, &device_id),
                        user_id,
                        device_id,
                    });
                }
            }
            Ok(members)
        })
    }
}

/// Which way a LiveKit connection goes: this device publishes on its own
/// homeserver's focus, and only listens on everyone else's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Publisher,
    Subscriber,
}

/// The foci (call services) to listen on besides `own_service`, the one this
/// device publishes on: every other service someone in the call publishes
/// on, each once, in the order the members come. As Element Call
/// (`multi_sfu`): each person publishes on their own homeserver's SFU, and
/// everyone subscribes to all of them. A focus is told apart by its service
/// URL (its LiveKit room alias is the room's, the same for everyone).
pub fn foci_to_subscribe(
    members: &[CallMember],
    own_service: &str,
    me: (&OwnedUserId, &str),
) -> Vec<String> {
    let own = own_service.trim_end_matches('/');
    let mut found: Vec<String> = Vec::new();
    for member in members {
        if (&member.user_id, member.device_id.as_str()) == me {
            continue;
        }
        if let Some(service) = &member.service
            && service != own
            && !found.contains(service)
        {
            found.push(service.clone());
        }
    }
    found
}

impl Session {
    /// LiveKit credentials to listen on another focus of `room_id`'s call
    /// (someone else's homeserver's call service, [`foci_to_subscribe`]):
    /// `/get_token` first, as Element Call's subscriber asks, `/sfu/get`
    /// where that is missing. Nothing is published there.
    pub fn call_focus_token(
        &self,
        room_id: OwnedRoomId,
        service: String,
    ) -> CoreFuture<CallCredentials> {
        let client = self.client.clone();
        self.core.run(async move {
            let user_id = client.user_id().ok_or(Error::NoSession)?.to_owned();
            let device_id = client.device_id().ok_or(Error::NoSession)?.to_owned();
            info!(service = %service_name(&service), "listening on another focus of the call");
            Ok(livekit_token_cached(
                &client,
                &room_id,
                &user_id,
                device_id.as_str(),
                &service,
                Role::Subscriber,
            )
            .await?)
        })
    }
}

/// What the token service names a device in LiveKit: `/get_token` hashes
/// user, device and member id (ours is `{device}_m.call`); the older
/// `/sfu/get` uses `user:device`.
fn livekit_identities(user_id: &OwnedUserId, device_id: &str) -> Vec<String> {
    use base64::Engine as _;
    use sha2::Digest as _;
    let member_id = format!("{device_id}_m.call");
    let parts = json!([user_id.as_str(), device_id, member_id]).to_string();
    let hashed = base64::engine::general_purpose::STANDARD_NO_PAD
        .encode(sha2::Sha256::digest(parts.as_bytes()));
    vec![hashed, format!("{user_id}:{device_id}")]
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn a_second_person_joining_at_once_does_not_ring_the_first_again() {
        let alice = OwnedUserId::try_from("@alice:x").expect("id");
        let bob = OwnedUserId::try_from("@bob:x").expect("id");
        // A membership event: who, the server's time, the device ("" = left), its own
        // created_ts (the writer's clock) and expires.
        let member = |sender: &str, ts: u64, device: &str, created: Option<u64>, expires: Option<u64>| {
            let mut content = json!({});
            if !device.is_empty() {
                content["device_id"] = json!(device);
            }
            if let Some(created) = created {
                content["created_ts"] = json!(created);
            }
            if let Some(expires) = expires {
                content["expires"] = json!(expires);
            }
            json!({ "type": "org.matrix.msc3401.call.member", "sender": sender, "origin_server_ts": ts, "content": content })
        };
        // Alice was in from 1000 (server time), bob joins at 2000: bob does not ring, alice does.
        let both = [member("@alice:x", 1000, "A", Some(1000), None), member("@bob:x", 2000, "B", Some(2000), None)];
        assert!(earlier_member_in_call(&both, &bob, "B"));
        assert!(!earlier_member_in_call(&both, &alice, "A"));
        // Bob's own clock is a minute slow (created_ts 60 s behind): only server times count.
        let slow = [member("@alice:x", 61_000, "A", Some(61_000), None), member("@bob:x", 62_000, "B", Some(2_000), None)];
        assert!(earlier_member_in_call(&slow, &bob, "B"), "a slow clock must not make bob ring again");
        assert!(!earlier_member_in_call(&slow, &alice, "A"));
        // Alice's membership was renewed (rewritten) a minute into her call, before bob joined: it still counts.
        let renewed = [member("@alice:x", 70_000, "A", Some(1_000), Some(100_000)), member("@bob:x", 80_000, "B", Some(80_000), None)];
        assert!(earlier_member_in_call(&renewed, &bob, "B"), "a renewed membership still counts");
        // A person who left, or whose membership ran out, does not count.
        let left = [member("@alice:x", 1000, "", None, None), member("@bob:x", 2000, "B", Some(2000), None)];
        assert!(!earlier_member_in_call(&left, &bob, "B"));
        let ran_out = [member("@alice:x", 1000, "A", Some(1000), Some(500)), member("@bob:x", 2000, "B", Some(2000), None)];
        assert!(!earlier_member_in_call(&ran_out, &bob, "B"));
        // Alone, or without this device's own membership in the list: ring.
        assert!(!earlier_member_in_call(&[member("@bob:x", 1500, "B", Some(1500), None)], &bob, "B"));
        assert!(!earlier_member_in_call(&[member("@alice:x", 1000, "A", Some(1000), None)], &bob, "B"));
    }

    #[test]
    fn livekit_identity_matches_the_token_service() {
        // The service's own derivation (lk-jwt-service `legacy_livekit_identity_for`),
        // checked against a token it issued on the dev server.
        let user: OwnedUserId = "@alice:localhost".try_into().expect("user id");
        let ids = livekit_identities(&user, "DEV1");
        assert_eq!(ids[1], "@alice:localhost:DEV1");
        assert_eq!(ids[0], "mZs3Bdzfyu9aKeiedvidIcX5EmK9NtRPyMb9gc3ISa8");
    }

    fn token(service: &str) -> CallCredentials {
        CallCredentials {
            livekit_url: "ws://sfu".into(),
            jwt: "jwt".into(),
            service_url: service.into(),
            media_key: None,
        }
    }

    const NGINX_503: &str = "<html>\r\n<head><title>503 Service Temporarily Unavailable</title></head>\r\n<body>\r\n<center><h1>503 Service Temporarily Unavailable</h1></center>\r\n<hr><center>nginx</center>\r\n</body>\r\n</html>\r\n";

    /// A fake call service: fails its first `failures` requests with
    /// `failure`, then gives a token. Counts what it was asked.
    fn fake(
        failures: usize,
        failure: ServiceError,
    ) -> (
        Arc<Mutex<Vec<String>>>,
        impl FnMut(String) -> std::future::Ready<Result<CallCredentials, ServiceError>>,
    ) {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let seen = asked.clone();
        let fetch = move |service: String| {
            let mut seen = seen.lock().expect("lock");
            seen.push(service.clone());
            std::future::ready(if seen.len() <= failures {
                Err(failure.clone())
            } else {
                Ok(token(&service))
            })
        };
        (asked, fetch)
    }

    const QUICK: [Duration; 3] = [Duration::from_millis(1); 3];

    #[tokio::test]
    async fn a_service_down_for_a_moment_is_asked_again() {
        let services = vec!["https://livekit-jwt.call.matrix.org".to_owned()];
        let down = service_refusal(&services[0], 503, "Service Unavailable", NGINX_503);
        let (asked, fetch) = fake(2, down);
        let found = first_token(&services, &QUICK, fetch).await.expect("a token");
        assert_eq!(found.service_url, services[0]);
        assert_eq!(asked.lock().expect("lock").len(), 3, "two failures, then the token");
    }

    #[tokio::test]
    async fn a_long_outage_ends_in_plain_words_after_a_few_tries() {
        let services = vec!["https://livekit-jwt.call.matrix.org".to_owned()];
        let down = service_refusal(&services[0], 503, "Service Unavailable", NGINX_503);
        let (asked, fetch) = fake(usize::MAX, down);
        let err = first_token(&services, &QUICK, fetch).await.expect_err("down");
        assert!(err.transient);
        assert_eq!(asked.lock().expect("lock").len(), QUICK.len() + 1);
        assert_eq!(
            err.message,
            "the call service (livekit-jwt.call.matrix.org) is unavailable right now (503 Service Unavailable)"
        );
    }

    #[tokio::test]
    async fn a_refusal_is_not_asked_again_but_the_next_service_is() {
        let services = vec!["https://a.example".to_owned(), "https://b.example".to_owned()];
        let refused = service_refusal(
            &services[0],
            403,
            "Forbidden",
            r#"{"errcode":"M_FORBIDDEN","error":"not a member of this room"}"#,
        );
        assert!(!refused.transient);
        assert_eq!(
            refused.message,
            "the call service (a.example) refused this call (403 Forbidden): not a member of this room"
        );
        let (asked, fetch) = fake(1, refused.clone());
        let found = first_token(&services, &QUICK, fetch).await.expect("b's token");
        assert_eq!(found.service_url, "https://b.example");
        // Refused everywhere: one try each, no waiting.
        let (asked_all, fetch) = fake(usize::MAX, refused);
        let err = first_token(&services, &QUICK, fetch).await.expect_err("refused");
        assert!(!err.transient);
        assert_eq!(*asked.lock().expect("lock"), services);
        assert_eq!(*asked_all.lock().expect("lock"), services);
    }

    fn member(user: &str, device: &str, service: Option<&str>) -> CallMember {
        let user_id: OwnedUserId = user.try_into().expect("user id");
        CallMember {
            livekit_identities: livekit_identities(&user_id, device),
            user_id,
            device_id: device.into(),
            service: service.map(str::to_owned),
        }
    }

    #[test]
    fn every_other_focus_in_the_call_is_listened_on_once() {
        let me: OwnedUserId = "@alice:a.example".try_into().expect("user id");
        let own = "https://jwt.a.example";
        let members = [
            member("@alice:a.example", "PHONE", Some(own)),
            // This device: its own focus, however it is written.
            member("@alice:a.example", "DESK", Some("https://jwt.a.example")),
            member("@bob:b.example", "B1", Some("https://jwt.b.example")),
            member("@bob:b.example", "B2", Some("https://jwt.b.example")),
            member("@carol:a.example", "C1", Some(own)),
            member("@dan:c.example", "D1", Some("https://jwt.c.example")),
            member("@erin:x.example", "E1", None),
        ];
        assert_eq!(
            foci_to_subscribe(&members, &format!("{own}/"), (&me, "DESK")),
            ["https://jwt.b.example", "https://jwt.c.example"],
        );
        // Everyone on one focus (most calls): nothing more than today.
        assert!(foci_to_subscribe(&members[..2], own, (&me, "DESK")).is_empty());
        assert!(foci_to_subscribe(&members[4..5], own, (&me, "DESK")).is_empty());
    }

    #[test]
    fn unreachable_and_rate_limited_services_count_as_passing() {
        assert!(service_refusal("https://x", 429, "Too Many Requests", "").transient);
        assert!(service_refusal("https://x", 502, "Bad Gateway", NGINX_503).transient);
        assert!(!service_refusal("https://x", 401, "Unauthorized", "").transient);
        assert_eq!(service_name("https://livekit-jwt.call.matrix.org/livekit/jwt"), "livekit-jwt.call.matrix.org");
    }
}

/// Element Call's event for sharing a device's media key with the room.
const KEYS_EVENT: &str = "io.element.call.encryption_keys";

/// Someone's media key for a room's encrypted call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallKey {
    pub user_id: OwnedUserId,
    pub device_id: String,
    pub index: u32,
    pub key: Vec<u8>,
    /// The LiveKit identities it applies to: the one its sender said it has
    /// in the call, first, then those worked out from user and device (see
    /// [`CallMember`]; apps that do not say).
    pub livekit_identities: Vec<String>,
    /// The sender's LiveKit identity as it said (`IDENTITY_FIELD`).
    pub livekit_identity: Option<String>,
    /// It came to this device alone (to-device, Element Call's way), not
    /// as a room event.
    pub to_device: bool,
}

/// Our field in the key event: the sender's own LiveKit identity, from its
/// token. Token services do not all name devices the way the dev one does
/// (matrix.org's names cannot be worked out from user and device, and its
/// tokens let nobody tell LiveKit who they are), so the name travels with
/// the key, encrypted.
const IDENTITY_FIELD: &str = "dev.morpheus.livekit_identity";

/// Media keys arriving for one room.
pub struct CallKeyUpdates {
    rx: tokio::sync::mpsc::UnboundedReceiver<CallKey>,
    _handle: EventHandlerDropGuard,
}

impl CallKeyUpdates {
    pub async fn next(&mut self) -> Option<CallKey> {
        self.rx.recv().await
    }
}

impl Session {
    /// Share this device's media key with everyone in `room_id`'s call:
    /// to each device in it, Olm-encrypted (Element Call reads only that),
    /// and as an encrypted room event (what Morpheus 0.2.3 and older read).
    /// `livekit_identity` is this device's name in the call, from its token.
    pub fn send_call_key(
        &self,
        room_id: OwnedRoomId,
        key: Vec<u8>,
        livekit_identity: String,
    ) -> CoreFuture<()> {
        let session = self.clone();
        self.core.run(async move {
            use base64::Engine as _;
            let room = session.room(&room_id)?;
            let client = &session.client;
            let user_id = client.user_id().ok_or(Error::NoSession)?.to_owned();
            let device_id = client.device_id().ok_or(Error::NoSession)?.to_string();
            let sent_ts = now_ms();
            let content = json!({
                "keys": [{
                    "index": 0,
                    "key": base64::engine::general_purpose::STANDARD_NO_PAD.encode(&key),
                }],
                "device_id": device_id,
                "call_id": "",
                "sent_ts": sent_ts,
                IDENTITY_FIELD: livekit_identity,
            });
            // First: sending it brings the room's devices up to date, which
            // the to-device keys need.
            let in_room = room.send_raw(KEYS_EVENT, content).await;
            let to_device = to_device_content_for_call(
                &room,
                &to_device_key_content(
                    &room_id,
                    &user_id,
                    &device_id,
                    &key,
                    &livekit_identity,
                    sent_ts,
                ),
            )
            .await;
            match (in_room, to_device) {
                (Err(err), Err(_)) => Err(err.into()),
                (in_room, to_device) => {
                    if let Err(err) = in_room {
                        debug!(%err, "call key not sent to the room");
                    }
                    if let Err(err) = to_device {
                        debug!(%err, "call key not sent to the devices in the call");
                    }
                    Ok(())
                }
            }
        })
    }

    /// Media keys others share in `room_id`. Only keys that arrived
    /// encrypted count: in the clear, anyone could claim to be anyone.
    pub fn call_keys(&self, room_id: OwnedRoomId) -> CoreFuture<CallKeyUpdates> {
        let client = self.client.clone();
        self.core.run(async move {
            let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
            // Each device's newest key event so far (its `sent_ts`): a key
            // decrypted late must not replace a newer one.
            let newest: Arc<Mutex<HashMap<(OwnedUserId, String), u64>>> = Arc::default();
            let handle = client.add_room_event_handler(&room_id, {
                let (tx, newest) = (tx.clone(), newest.clone());
                move |event: AnySyncTimelineEvent,
                      encryption: Option<EncryptionInfo>,
                      raw: RawEvent| {
                    let (tx, newest) = (tx.clone(), newest.clone());
                    async move {
                        if event.event_type().to_string() != KEYS_EVENT || encryption.is_none() {
                            return;
                        }
                        for key in keys_in(raw.0.get(), &newest, 0) {
                            let _ = tx.send(key);
                        }
                    }
                }
            });
            // Keys sent to this device alone (Element Call's only way).
            {
                let mut arriving = to_device_key_stream(&client);
                let (tx, newest, room_id) = (tx.clone(), newest.clone(), room_id.clone());
                crate::rt::spawn(async move {
                    loop {
                        let next = Box::pin(arriving.recv());
                        let closed = Box::pin(tx.closed());
                        let (room, sender, content) =
                            match futures_util::future::select(next, closed).await {
                                futures_util::future::Either::Left((Some(found), _)) => found,
                                _ => break,
                            };
                        if room != room_id {
                            continue;
                        }
                        for key in to_device_keys_in(&room_id, &sender, &content, &newest) {
                            let _ = tx.send(key);
                        }
                    }
                });
            }
            // A key event that arrived before the room key it is encrypted
            // with (they travel separately: the room key to-device) is
            // undecryptable at first, and the handler above never sees it
            // again. The event cache decrypts it once the room key is here
            // and says so: read it then, as Element Call does
            // (matrix-js-sdk waits for such an event's `Decrypted`).
            {
                use futures_util::StreamExt as _;
                use matrix_sdk::event_cache::RedecryptorReport;
                let client = client.clone();
                // Keys from earlier calls, decrypted now, are no use.
                let since = now_ms().saturating_sub(5 * 60_000);
                crate::rt::spawn(async move {
                    let cache = client.event_cache();
                    let mut reports = Box::pin(cache.subscribe_to_decryption_reports());
                    loop {
                        let next = reports.next();
                        let closed = Box::pin(tx.closed());
                        let report = match futures_util::future::select(next, closed).await {
                            futures_util::future::Either::Left((Some(report), _)) => report,
                            _ => break,
                        };
                        let Ok(RedecryptorReport::ResolvedUtds { room_id: in_room, events }) =
                            report
                        else {
                            continue;
                        };
                        if in_room != room_id {
                            continue;
                        }
                        let Some(room) = client.get_room(&room_id) else {
                            continue;
                        };
                        let Ok((cache, _drop)) = room.event_cache().await else {
                            continue;
                        };
                        for event_id in events {
                            let Ok(Some(event)) = cache.find_event(&event_id).await else {
                                continue;
                            };
                            if event.encryption_info().is_none() {
                                continue;
                            }
                            let json = event.raw().json().get();
                            for key in keys_in(json, &newest, since) {
                                tracing::info!(
                                    user = %key.user_id,
                                    device = %key.device_id,
                                    "call key decrypted late"
                                );
                                let _ = tx.send(key);
                            }
                        }
                    }
                });
            }
            Ok(CallKeyUpdates {
                rx,
                _handle: client.event_handler_drop_guard(handle),
            })
        })
    }
}

/// The keys in a decrypted key room event (its JSON), unless its sender's
/// device already gave a newer one or it was sent before `since` (ms).
fn keys_in(
    json: &str,
    newest: &Mutex<HashMap<(OwnedUserId, String), u64>>,
    since: u64,
) -> Vec<CallKey> {
    let Ok(event) = serde_json::from_str::<Value>(json) else {
        return Vec::new();
    };
    if event["type"].as_str() != Some(KEYS_EVENT) {
        return Vec::new();
    }
    let Some(sender) = event["sender"]
        .as_str()
        .and_then(|s| OwnedUserId::try_from(s).ok())
    else {
        return Vec::new();
    };
    let sent_at = event["origin_server_ts"].as_u64().unwrap_or_default();
    keys_from(&sender, &event["content"], sent_at, newest, since)
}

/// The key in a decrypted to-device key event's `content` from `sender`,
/// if it is for `room_id`'s call, read as Element Call reads it
/// (`ToDeviceKeyTransport`): `media_key` (or `keys`) with its index, from
/// the device `member.claimed_device_id`.
fn to_device_keys_in(
    room_id: &OwnedRoomId,
    sender: &OwnedUserId,
    content: &Value,
    newest: &Mutex<HashMap<(OwnedUserId, String), u64>>,
) -> Vec<CallKey> {
    if content["room_id"].as_str() != Some(room_id.as_str()) {
        return Vec::new();
    }
    // Element Call's say nothing of when: they count from their arrival.
    let mut keys = keys_from(sender, content, now_ms(), newest, 0);
    for key in &mut keys {
        key.to_device = true;
    }
    keys
}

/// The keys in a key event's `content` from `sender` (a room event's, or a
/// to-device one's), sent at `sent_at` unless it says (`sent_ts`), unless
/// that device already gave a newer one or it was sent before `since`.
fn keys_from(
    sender: &OwnedUserId,
    content: &Value,
    sent_at: u64,
    newest: &Mutex<HashMap<(OwnedUserId, String), u64>>,
    since: u64,
) -> Vec<CallKey> {
    use base64::Engine as _;
    let sent = content["sent_ts"].as_u64().unwrap_or(sent_at);
    if sent < since {
        return Vec::new();
    }
    let Some(device_id) = content["device_id"]
        .as_str()
        .or_else(|| content["member"]["claimed_device_id"].as_str())
    else {
        return Vec::new();
    };
    if let Ok(mut newest) = newest.lock() {
        let at = newest.entry((sender.clone(), device_id.to_owned())).or_default();
        if sent < *at {
            return Vec::new();
        }
        *at = sent;
    }
    let said = content[IDENTITY_FIELD].as_str().map(str::to_owned);
    let mut identities: Vec<String> = said.iter().cloned().collect();
    identities.extend(livekit_identities(sender, device_id));
    // A room event lists its keys; a to-device one has one (`media_key`,
    // or `keys` in Element Call's older ones).
    let entries: Vec<&Value> = match &content["keys"] {
        Value::Array(entries) => entries.iter().collect(),
        _ => [&content["media_key"], &content["keys"]]
            .into_iter()
            .find(|entry| entry.is_object())
            .into_iter()
            .collect(),
    };
    entries
        .into_iter()
        .filter_map(|entry| {
            let encoded = entry["key"].as_str().filter(|k| !k.is_empty())?;
            let key = base64::engine::general_purpose::STANDARD_NO_PAD
                .decode(encoded.trim_end_matches('='))
                .ok()?;
            Some(CallKey {
                livekit_identities: identities.clone(),
                livekit_identity: said.clone(),
                user_id: sender.clone(),
                device_id: device_id.to_owned(),
                index: entry["index"].as_u64().unwrap_or(0) as u32,
                key,
                to_device: false,
            })
        })
        .collect()
}

/// Element Call's to-device key event for this device's `key` (index 0:
/// Morpheus keeps one key for the whole call), with Morpheus's own fields
/// (when it was sent, and the name this device has in the call).
fn to_device_key_content(
    room_id: &OwnedRoomId,
    user_id: &OwnedUserId,
    device_id: &str,
    key: &[u8],
    livekit_identity: &str,
    sent_ts: u64,
) -> Value {
    use base64::Engine as _;
    let media_key = json!({
        "index": 0,
        "key": base64::engine::general_purpose::STANDARD.encode(key),
    });
    // The member id Element Call gives a membership like Morpheus's.
    let member_id = format!("{user_id}:{device_id}");
    json!({
        "room_id": room_id,
        "member_id": member_id,
        "media_key": media_key,
        "keys": media_key,
        "member": { "claimed_device_id": device_id, "id": member_id },
        "device_id": device_id,
        "call_id": "",
        "sent_ts": sent_ts,
        IDENTITY_FIELD: livekit_identity,
    })
}

/// Send `content` (a to-device key event's) to each device in `room`'s call
/// but this one, Olm-encrypted.
async fn to_device_content_for_call(room: &matrix_sdk::Room, content: &Value) -> crate::Result<()> {
    let client = room.client();
    let own = (client.user_id().map(ToOwned::to_owned), client.device_id().map(ToOwned::to_owned));
    let mut devices = Vec::new();
    for raw in room
        .get_state_events_static::<CallMemberEventContent>()
        .await?
    {
        let Ok(matrix_sdk::deserialized_responses::SyncOrStrippedState::Sync(event)) =
            raw.deserialize()
        else {
            continue;
        };
        let Some(original) = event.as_original() else {
            continue;
        };
        let user_id = original.state_key.user_id().to_owned();
        for membership in original
            .content
            .active_memberships(Some(original.origin_server_ts))
        {
            let device_id = membership.device_id().to_owned();
            if (Some(&user_id), Some(&device_id)) == (own.0.as_ref(), own.1.as_ref()) {
                continue;
            }
            match client.encryption().get_device(&user_id, &device_id).await {
                Ok(Some(device)) => devices.push(device),
                _ => debug!(%user_id, %device_id, "no keys for a device in the call"),
            }
        }
    }
    if devices.is_empty() {
        return Ok(());
    }
    let raw = matrix_sdk::ruma::serde::Raw::new(content)?.cast_unchecked();
    let failed = client
        .encryption()
        .encrypt_and_send_raw_to_device(devices.iter().collect(), KEYS_EVENT, raw, Default::default())
        .await?;
    if !failed.is_empty() {
        debug!(?failed, "call key not sent to some devices");
    }
    Ok(())
}

/// Keys that came to-device lately, and who wants them, per account:
/// they come once, and may come before the call's key stream is asked for.
#[derive(Default)]
struct ToDeviceKeys {
    listening: bool,
    /// When each came, its room, sender and content.
    recent: Vec<(Instant, OwnedRoomId, OwnedUserId, Value)>,
    wanted: Vec<tokio::sync::mpsc::UnboundedSender<(OwnedRoomId, OwnedUserId, Value)>>,
}

/// A signed-in device: its user and device ids.
type Account = (OwnedUserId, matrix_sdk::ruma::OwnedDeviceId);

/// How long a to-device key waits for its call's key stream.
const KEEP_TO_DEVICE_KEYS: Duration = Duration::from_secs(120);

fn to_device_keys() -> &'static Mutex<HashMap<Account, ToDeviceKeys>> {
    static KEYS: OnceLock<Mutex<HashMap<Account, ToDeviceKeys>>> = OnceLock::new();
    KEYS.get_or_init(Default::default)
}

/// Listen for to-device keys on `client` (once per account), keeping them
/// for the key streams of their calls. Only Olm-encrypted ones count, its
/// sender as Olm says, as Element Call does.
fn listen_for_to_device_keys(client: &matrix_sdk::Client) {
    let (Some(user), Some(device)) = (client.user_id(), client.device_id()) else {
        return;
    };
    let me: Account = (user.to_owned(), device.to_owned());
    {
        let Ok(mut all) = to_device_keys().lock() else {
            return;
        };
        let mine = all.entry(me.clone()).or_default();
        if mine.listening {
            return;
        }
        mine.listening = true;
    }
    client.add_event_handler(
        move |event: matrix_sdk::ruma::events::AnyToDeviceEvent,
              encryption: Option<EncryptionInfo>,
              raw: RawEvent| {
            let me = me.clone();
            async move {
                if event.event_type().to_string() != KEYS_EVENT {
                    return;
                }
                let Some(encryption) = encryption else {
                    debug!("a call key came in the clear: ignored");
                    return;
                };
                let Ok(event) = serde_json::from_str::<Value>(raw.0.get()) else {
                    return;
                };
                let content = event["content"].clone();
                let Some(room_id) = content["room_id"]
                    .as_str()
                    .and_then(|r| OwnedRoomId::try_from(r).ok())
                else {
                    return;
                };
                let sender = encryption.sender;
                let Ok(mut all) = to_device_keys().lock() else {
                    return;
                };
                let mine = all.entry(me).or_default();
                mine.recent
                    .retain(|(at, ..)| at.elapsed() < KEEP_TO_DEVICE_KEYS);
                mine.recent
                    .push((Instant::now(), room_id.clone(), sender.clone(), content.clone()));
                mine.wanted.retain(|tx| {
                    tx.send((room_id.clone(), sender.clone(), content.clone()))
                        .is_ok()
                });
            }
        },
    );
}

/// The to-device keys for `client`'s account from now on, those of the last
/// minutes first.
fn to_device_key_stream(
    client: &matrix_sdk::Client,
) -> tokio::sync::mpsc::UnboundedReceiver<(OwnedRoomId, OwnedUserId, Value)> {
    listen_for_to_device_keys(client);
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    if let (Some(user), Some(device)) = (client.user_id(), client.device_id())
        && let Ok(mut all) = to_device_keys().lock()
    {
        let mine = all.entry((user.to_owned(), device.to_owned())).or_default();
        mine.recent
            .retain(|(at, ..)| at.elapsed() < KEEP_TO_DEVICE_KEYS);
        for (_, room, sender, content) in &mine.recent {
            let _ = tx.send((room.clone(), sender.clone(), content.clone()));
        }
        mine.wanted.push(tx);
    }
    rx
}

/// How long a call rings before giving up (MSC4075's lifetime), in milliseconds.
pub const RING_FOR_MS: u64 = 30_000;
const RING_FOR: Duration = Duration::from_millis(RING_FOR_MS);

/// A ring, by its stable and unstable (MSC4075) names.
const RING_EVENTS: [&str; 2] = ["m.rtc.notification", "org.matrix.msc4075.rtc.notification"];
/// A declined ring (MSC4310).
const DECLINE_EVENTS: [&str; 2] = ["m.rtc.decline", "org.matrix.msc4310.rtc.decline"];

/// A call ringing this account: someone started one in a direct message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncomingCall {
    pub room_id: OwnedRoomId,
    pub caller: OwnedUserId,
    /// The ring (`m.rtc.notification`), which a decline answers.
    pub notification: OwnedEventId,
    /// When it stops ringing, in milliseconds since the Unix epoch.
    pub rings_until: u64,
}

/// What happens to rings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ringing {
    /// Someone is calling.
    Incoming(IncomingCall),
    /// A ring was declined: by the person called (the caller hears), or by
    /// another of this account's devices (stop ringing here too).
    Declined {
        room_id: OwnedRoomId,
        by: OwnedUserId,
        notification: OwnedEventId,
    },
}

/// Rings and declines as they arrive.
pub struct RingUpdates {
    rx: tokio::sync::mpsc::UnboundedReceiver<Ringing>,
    _handle: EventHandlerDropGuard,
}

impl RingUpdates {
    pub async fn next(&mut self) -> Option<Ringing> {
        self.rx.recv().await
    }
}

fn now_ms() -> u64 {
    crate::rt::SystemTime::now()
        .duration_since(crate::rt::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or_default()
}

/// Whether somebody else was in the call before this device joined, from the room's call
/// membership events as the homeserver has them (`events`, state events as JSON). Only the
/// homeserver's clock is used (`origin_server_ts` of both memberships), never this
/// device's own, so a laptop clock that is off does not matter: another user's membership
/// that is not empty, not past its expiry, and written no later than this device's own
/// membership (`me` and `device`). A membership rewritten after this device joined (a renewal,
/// a mute) looks later and is missed, but only within the moments between this device's write and
/// this check. The local copy of the room's state can lag, so a second person joining at once must not
/// ring the first again (#665).
fn earlier_member_in_call(events: &[Value], me: &OwnedUserId, device: &str) -> bool {
    let mine = events.iter().find(|event| {
        event["sender"].as_str() == Some(me.as_str())
            && event["content"]["device_id"].as_str() == Some(device)
    });
    let Some(mine) = mine else {
        return false;
    };
    let my_written = mine["origin_server_ts"].as_u64().unwrap_or(0);
    events.iter().any(|event| {
        let content = &event["content"];
        // Left (an empty membership).
        if content.get("device_id").and_then(Value::as_str).is_none() {
            return false;
        }
        if event["sender"].as_str() == Some(me.as_str()) {
            return false;
        }
        let written = event["origin_server_ts"].as_u64().unwrap_or(0);
        // Past its expiry, by the server's clock.
        if let Some(expires) = content.get("expires").and_then(Value::as_u64)
            && written.saturating_add(expires) <= my_written
        {
            return false;
        }
        written <= my_written
    })
}

/// [`earlier_member_in_call`] against the homeserver's own list of the room's state.
async fn someone_was_in_call_before(room: &matrix_sdk::Room, me: &OwnedUserId, device: &str) -> bool {
    use matrix_sdk::ruma::api::client::state::get_state_events;
    let Ok(response) = room
        .client()
        .send(get_state_events::v3::Request::new(room.room_id().to_owned()))
        .await
    else {
        return false;
    };
    let call_member = StateEventType::CallMember.to_string();
    let events: Vec<Value> = response
        .room_state
        .iter()
        .filter_map(|raw| raw.deserialize_as::<Value>().ok())
        .filter(|event| event["type"].as_str() == Some(call_member.as_str()))
        .collect();
    earlier_member_in_call(&events, me, device)
}


/// Ring the other person in a direct message, if nobody else is in its call
/// yet. `membership` is the event that put this device in the call.
async fn ring_if_direct(
    room: &matrix_sdk::Room,
    user_id: &OwnedUserId,
    others_in_call: bool,
    membership: OwnedEventId,
    device: &str,
) -> crate::Result<()> {
    if others_in_call || room.direct_targets_length() == 0 {
        return Ok(());
    }
    // The local state can lag: ask the homeserver whether the other person is already in.
    if someone_was_in_call_before(room, user_id, device).await {
        return Ok(());
    }
    let callee: Vec<OwnedUserId> = room
        .direct_targets()
        .into_iter()
        .filter_map(|target| target.into_user_id())
        .filter(|target| target != user_id)
        .collect();
    room.send(ring_content(callee, membership)).await?;
    debug!(room_id = %room.room_id(), "ringing");
    Ok(())
}

/// The ring for `callee`, about the membership event `membership`.
fn ring_content(callee: Vec<OwnedUserId>, membership: OwnedEventId) -> RtcNotificationEventContent {
    let mut content = RtcNotificationEventContent::new(
        MilliSecondsSinceUnixEpoch::now(),
        RING_FOR,
        NotificationType::Ring,
    );
    // A voice call (the camera is off on joining): without the intent,
    // Element X answers as a video call (see `member_content`).
    content.call_intent = Some(CallIntent::Audio);
    content.mentions = Some(Mentions::with_user_ids(callee));
    content.relates_to = Some(Reference::new(membership));
    content
}

impl Session {
    /// Calls ringing this account, and declines of rings (its own and others').
    pub fn ring_updates(&self) -> CoreFuture<RingUpdates> {
        let client = self.client.clone();
        let own_user = self.user_id();
        self.core.run(async move {
            let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
            // One raw handler: rings and declines go out under unstable names
            // (ruma sends `org.matrix.msc4075.rtc.notification`), and typed
            // handlers only hear the stable ones.
            let handle = client.add_event_handler(
                move |event: AnySyncTimelineEvent, room: matrix_sdk::Room, raw: RawEvent| {
                    let tx = tx.clone();
                    let own_user = own_user.clone();
                    async move {
                        if room.state() != matrix_sdk::RoomState::Joined {
                            return;
                        }
                        let kind = event.event_type().to_string();
                        let Some(content) = serde_json::from_str::<Value>(raw.0.get())
                            .ok()
                            .map(|event| event["content"].clone())
                        else {
                            return;
                        };
                        let sent: u64 = event.origin_server_ts().get().into();
                        if RING_EVENTS.contains(&kind.as_str()) {
                            let Ok(ring) =
                                serde_json::from_value::<RtcNotificationEventContent>(content)
                            else {
                                return;
                            };
                            let rings_until: u64 = ring
                                .expiration_ts(event.origin_server_ts(), None)
                                .get()
                                .into();
                            if own_user.as_deref() == Some(event.sender())
                                || ring.notification_type != NotificationType::Ring
                                || rings_until <= now_ms()
                            {
                                return;
                            }
                            let _ = tx.send(Ringing::Incoming(IncomingCall {
                                room_id: room.room_id().to_owned(),
                                caller: event.sender().to_owned(),
                                notification: event.event_id().to_owned(),
                                rings_until,
                            }));
                        } else if DECLINE_EVENTS.contains(&kind.as_str()) {
                            // Old declines (catching up after a while away) mean nothing now.
                            if now_ms().saturating_sub(sent) > RING_FOR.as_millis() as u64 {
                                return;
                            }
                            let Ok(decline) =
                                serde_json::from_value::<RtcDeclineEventContent>(content)
                            else {
                                return;
                            };
                            let _ = tx.send(Ringing::Declined {
                                room_id: room.room_id().to_owned(),
                                by: event.sender().to_owned(),
                                notification: decline.relates_to.event_id,
                            });
                        }
                    }
                },
            );
            Ok(RingUpdates {
                rx,
                _handle: client.event_handler_drop_guard(handle),
            })
        })
    }

    /// When an event was sent (the server's time, in milliseconds since the Unix
    /// epoch), if it can be found: to tell a ring's decline from a stale one.
    pub fn event_sent_at(
        &self,
        room_id: OwnedRoomId,
        event_id: OwnedEventId,
    ) -> CoreFuture<Option<u64>> {
        let session = self.clone();
        self.core.run(async move {
            let room = session.room(&room_id)?;
            let event = room.load_or_fetch_event(&event_id, None).await?;
            Ok(event
                .raw()
                .get_field::<u64>("origin_server_ts")
                .ok()
                .flatten())
        })
    }

    /// Decline a call ringing this account (the caller hears, and this
    /// account's other devices stop ringing).
    pub fn decline_call(&self, room_id: OwnedRoomId, notification: OwnedEventId) -> CoreFuture<()> {
        let session = self.clone();
        self.core.run(async move {
            let room = session.room(&room_id)?;
            room.send(RtcDeclineEventContent::new(notification)).await?;
            Ok(())
        })
    }
}

impl Session {
    /// The name a device of `user_id` goes by (what its owner called it), as the crypto store
    /// knows it: to tell one account's devices in a call apart (#1068). `None` when it is
    /// unknown or empty.
    pub fn device_display_name(
        &self,
        user_id: OwnedUserId,
        device_id: String,
    ) -> CoreFuture<Option<String>> {
        let client = self.client.clone();
        self.core.run(async move {
            let Ok(Some(device)) = client
                .encryption()
                .get_device(&user_id, device_id.as_str().into())
                .await
            else {
                return Ok(None);
            };
            Ok(device
                .display_name()
                .map(ToOwned::to_owned)
                .filter(|name| !name.trim().is_empty()))
        })
    }
}

/// Whether an event of this type is a ring.
pub(crate) fn is_ring(event_type: &str) -> bool {
    RING_EVENTS.contains(&event_type)
}

/// Where Morpheus keeps a call member's media state in its membership.
const MEDIA_KEY: &str = "dev.morpheus.media";

/// What someone in a call has on: their microphone and sound (muted,
/// deafened), camera and shared screen. Morpheus adds it to its call
/// membership; people in other apps show none of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct CallMedia {
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub deafened: bool,
    #[serde(default)]
    pub camera: bool,
    #[serde(default)]
    pub screen: bool,
}

/// This device's membership in each call it is in (its state key and the
/// content sent on joining), so its media state can be added to it.
type Memberships = Mutex<HashMap<(OwnedUserId, OwnedRoomId), (String, Value)>>;

fn memberships() -> &'static Memberships {
    static MEMBERSHIPS: OnceLock<Memberships> = OnceLock::new();
    MEMBERSHIPS.get_or_init(Default::default)
}

type MembershipWrites =
    Mutex<HashMap<(OwnedUserId, OwnedRoomId), Arc<tokio::sync::Mutex<()>>>>;

/// This device's membership in a room's call is written one request at a
/// time, in the order asked (tokio's lock is first come, first served): the
/// join, media state updates, the leave. Sent side by side, a media state
/// update from just before a hang-up could reach the homeserver after the
/// leave and put this device back in the call until it expires (#110).
fn membership_writes(user_id: &OwnedUserId, room_id: &OwnedRoomId) -> Arc<tokio::sync::Mutex<()>> {
    static WRITES: OnceLock<MembershipWrites> = OnceLock::new();
    let mut writes = WRITES
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    writes
        .entry((user_id.clone(), room_id.clone()))
        .or_default()
        .clone()
}

/// Each person in a room's call with the media state they publish (a person
/// on several devices: any device's camera or screen; muted only if all are).
pub(crate) async fn call_media(room: &matrix_sdk::Room) -> Vec<(OwnedUserId, CallMedia)> {
    use matrix_sdk::deserialized_responses::RawAnySyncOrStrippedState;
    let Ok(events) = room.get_state_events(StateEventType::CallMember).await else {
        return Vec::new();
    };
    let mut found: Vec<(OwnedUserId, CallMedia)> = Vec::new();
    for raw in events {
        let RawAnySyncOrStrippedState::Sync(raw) = raw else {
            continue;
        };
        let Ok(event) = raw.deserialize_as::<Value>() else {
            continue;
        };
        let content = &event["content"];
        // Left: an empty membership.
        if content.get("device_id").is_none() {
            continue;
        }
        let Some(user) = event["sender"]
            .as_str()
            .and_then(|s| OwnedUserId::try_from(s).ok())
        else {
            continue;
        };
        let media: CallMedia =
            serde_json::from_value(content[MEDIA_KEY].clone()).unwrap_or_default();
        match found.iter_mut().find(|(u, _)| *u == user) {
            Some((_, seen)) => {
                seen.camera |= media.camera;
                seen.screen |= media.screen;
                seen.muted &= media.muted;
                seen.deafened &= media.deafened;
            }
            None => found.push((user, media)),
        }
    }
    found
}

impl Session {
    /// Publish this device's media state in its membership of `room_id`'s
    /// call, for everyone to show. Nothing happens outside a call.
    pub fn set_call_media(&self, room_id: OwnedRoomId, media: CallMedia) -> CoreFuture<()> {
        let session = self.clone();
        self.core.run(async move {
            let room = session.room(&room_id)?;
            let user_id = session.client.user_id().ok_or(Error::NoSession)?.to_owned();
            // In turn with the join and the leave; read under it, so nothing
            // goes out once this device has hung up.
            let _writing = membership_writes(&user_id, &room_id).lock_owned().await;
            let kept = memberships()
                .lock()
                .ok()
                .and_then(|kept| kept.get(&(user_id, room_id)).cloned());
            let Some((state_key, content)) = kept else {
                return Ok(());
            };
            let content = with_media(content, media);
            room.send_state_event_raw(&StateEventType::CallMember.to_string(), &state_key, content)
                .await?;
            Ok(())
        })
    }
}

/// A membership's `content` with `media` in it, and the call's intent
/// with it: a video call while the camera is on.
fn with_media(mut content: Value, media: CallMedia) -> Value {
    content[MEDIA_KEY] = serde_json::to_value(media).unwrap_or_default();
    content["m.call.intent"] = json!(if media.camera { "video" } else { "audio" });
    content
}

// ---- What joining remembers, and does together --------------------------

/// The membership event's content for this device, naming `service`.
/// A voice call (`m.call.intent` "audio"; "video" once the camera is on,
/// [`with_media`]), as Element Call says it: Element X takes a call without
/// an intent for a video call, starts it with the camera on, and asks for
/// camera and microphone at once, so a camera it cannot open keeps the
/// microphone off too (#95).
fn member_content(
    room_id: &OwnedRoomId,
    device_id: &matrix_sdk::ruma::OwnedDeviceId,
    service: &str,
) -> CallMemberEventContent {
    let mut application = CallApplicationContent::new(String::new(), CallScope::Room);
    application.call_intent = Some(CallIntent::Audio);
    CallMemberEventContent::new(
        Application::Call(application),
        device_id.clone(),
        ActiveFocus::Livekit(ActiveLivekitFocus::new()),
        vec![Focus::Livekit(LivekitFocus::new(
            room_id.to_string(),
            service.to_owned(),
        ))],
        None,
        None,
    )
}

/// How long a homeserver that refused delayed events is left alone.
const DELAYED_RETRY: Duration = Duration::from_secs(30 * 60);
/// How long a homeserver's call services are trusted.
const SERVICES_FOR: Duration = Duration::from_secs(30 * 60);

fn delayed_refused() -> &'static Mutex<HashMap<String, Instant>> {
    static REFUSED: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();
    REFUSED.get_or_init(Default::default)
}

fn cached_services() -> &'static Mutex<HashMap<String, (Instant, Vec<String>)>> {
    static SERVICES: OnceLock<Mutex<HashMap<String, (Instant, Vec<String>)>>> = OnceLock::new();
    SERVICES.get_or_init(Default::default)
}

/// A usable OpenID token, and the moment to stop reusing it.
type OpenIdKept = (Instant, Value);

fn cached_openid() -> &'static Mutex<HashMap<OwnedUserId, OpenIdKept>> {
    static OPENID: OnceLock<Mutex<HashMap<OwnedUserId, OpenIdKept>>> = OnceLock::new();
    OPENID.get_or_init(Default::default)
}

type TokenKey = (OwnedRoomId, OwnedUserId, String, String);

fn cached_tokens() -> &'static Mutex<HashMap<TokenKey, (Instant, CallCredentials)>> {
    static TOKENS: OnceLock<Mutex<HashMap<TokenKey, (Instant, CallCredentials)>>> =
        OnceLock::new();
    TOKENS.get_or_init(Default::default)
}

fn homeserver_key(client: &matrix_sdk::Client) -> String {
    client.homeserver().to_string()
}

/// The call services, from memory when this homeserver was asked lately.
async fn livekit_services_cached(client: &matrix_sdk::Client) -> Vec<String> {
    let key = homeserver_key(client);
    if let Ok(kept) = cached_services().lock()
        && let Some((at, found)) = kept.get(&key)
        && at.elapsed() < SERVICES_FOR
    {
        return found.clone();
    }
    let found = livekit_services(client).await;
    if !found.is_empty()
        && let Ok(mut kept) = cached_services().lock()
    {
        kept.insert(key, (Instant::now(), found.clone()));
    }
    found
}

/// The OpenID token for `user_id`, a fresh one only when the last is about
/// to expire.
async fn openid_cached(
    client: &matrix_sdk::Client,
    user_id: &OwnedUserId,
) -> crate::Result<Value> {
    if let Ok(kept) = cached_openid().lock()
        && let Some((until, token)) = kept.get(user_id)
        && Instant::now() < *until
    {
        return Ok(token.clone());
    }
    let openid = client
        .send(request_openid_token::v3::Request::new(user_id.clone()))
        .await?;
    let lifetime = openid.expires_in;
    let token = json!({
        "access_token": openid.access_token,
        "token_type": openid.token_type.to_string(),
        "matrix_server_name": openid.matrix_server_name.to_string(),
        "expires_in": lifetime.as_secs(),
    });
    // Reused for most of its life; the services check it against the
    // homeserver when swapping it, so it must still be valid then.
    let keep = lifetime.saturating_sub(Duration::from_secs(120)) / 2;
    if let Ok(mut kept) = cached_openid().lock() {
        kept.insert(user_id.clone(), (Instant::now() + keep, token.clone()));
    }
    Ok(token)
}

/// When a LiveKit token (a JWT) stops being good: its `exp` claim.
fn jwt_expiry(jwt: &str) -> Option<std::time::SystemTime> {
    let claims = jwt_claims(jwt)?;
    let exp = claims.get("exp")?.as_u64()?;
    Some(std::time::UNIX_EPOCH + Duration::from_secs(exp))
}

/// Whether a LiveKit token lets its holder publish (`video.canPublish`;
/// LiveKit allows it where the grant is not said). `None`: not a JWT.
fn publish_rights(jwt: &str) -> Option<bool> {
    let claims = jwt_claims(jwt)?;
    let video = claims.get("video")?;
    Some(video.get("canPublish").and_then(Value::as_bool).unwrap_or(true))
}

/// A JWT's claims (its payload), not checked.
fn jwt_claims(jwt: &str) -> Option<Value> {
    use base64::Engine as _;
    let payload = jwt.split('.').nth(1)?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload.trim_end_matches('='))
        .ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// A short name for an identity or LiveKit room in the log, the same in
/// every run (FNV-1a), so a log can be shared without the names in it and
/// still say who is who. `morpheus_call` names participants the same way.
pub fn short_id(name: &str) -> String {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in name.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    format!("{:06x}", hash & 0x00ff_ffff)
}

/// A LiveKit token for the room's call: the last one while it has well over
/// a minute left, else a new one.
async fn livekit_token_cached(
    client: &matrix_sdk::Client,
    room_id: &OwnedRoomId,
    user_id: &OwnedUserId,
    device_id: &str,
    service: &str,
    role: Role,
) -> Result<CallCredentials, ServiceError> {
    let key: TokenKey = (
        room_id.clone(),
        user_id.clone(),
        device_id.to_owned(),
        match role {
            Role::Publisher => service.to_owned(),
            Role::Subscriber => format!("{service} (subscriber)"),
        },
    );
    if let Ok(kept) = cached_tokens().lock()
        && let Some((until, credentials)) = kept.get(&key)
        && Instant::now() < *until
    {
        return Ok(credentials.clone());
    }
    let found = livekit_token(client, room_id, user_id, device_id, service, role).await?;
    let left = jwt_expiry(&found.jwt)
        .and_then(|exp| exp.duration_since(std::time::SystemTime::now()).ok())
        .unwrap_or_default();
    if left > Duration::from_secs(300)
        && let Ok(mut kept) = cached_tokens().lock()
    {
        kept.insert(key, (Instant::now() + left - Duration::from_secs(120), found.clone()));
    }
    Ok(found)
}

/// Schedule the homeserver's leave for this device and keep postponing it
/// ([`heartbeat`]), unless the homeserver has refused delayed events (then
/// the membership is short-lived and renewed instead, [`renew_membership`], and
/// nobody asks again for half an hour). Whether a delayed leave is armed.
async fn schedule_leave(
    client: &matrix_sdk::Client,
    room_id: &OwnedRoomId,
    user_id: &OwnedUserId,
    state_key: &CallMemberStateKey,
) -> bool {
    // `MORPHEUS_DELAYED_EVENTS=off` does without them, as on matrix.org
    // (which turns them off): what a test of the fallback needs.
    if !delayed_expected(client) {
        return false;
    }
    let key = homeserver_key(client);
    match send_delayed_leave(client, room_id, state_key).await {
        Ok(delay_id) => {
            let delay_id = Arc::new(Mutex::new(delay_id));
            let heartbeat = crate::rt::spawn(heartbeat(
                client.clone(),
                room_id.clone(),
                state_key.clone(),
                delay_id.clone(),
            ));
            if let Ok(mut beats) = heartbeats().lock() {
                beats.insert((user_id.clone(), room_id.clone()), (heartbeat, delay_id));
            }
            info!("call: a delayed leave is armed ({LEAVE_DELAY:?}, postponed every {HEARTBEAT:?})");
            true
        }
        Err(err) => {
            // A homeserver that says no (unsupported, forbidden, too long) is left alone for
            // a while; a network error or a 5xx may pass, so the next join tries again.
            let refused = err
                .as_client_api_error()
                .is_some_and(|e| e.status_code.as_u16() != 429 && e.status_code.as_u16() < 500);
            tracing::warn!(%err, refused, "call: no delayed leave; the membership will expire quickly instead");
            if refused && let Ok(mut refused) = delayed_refused().lock() {
                refused.insert(key, Instant::now());
            }
            false
        }
    }
}

/// Whether to try a delayed leave on this homeserver: not turned off
/// (`MORPHEUS_DELAYED_EVENTS=off`) and not refused lately.
fn delayed_expected(client: &matrix_sdk::Client) -> bool {
    if std::env::var("MORPHEUS_DELAYED_EVENTS").is_ok_and(|v| v == "off" || v == "old") {
        return false;
    }
    let key = homeserver_key(client);
    !delayed_refused()
        .lock()
        .is_ok_and(|refused| refused.get(&key).is_some_and(|at| at.elapsed() < DELAYED_RETRY))
}

/// `MORPHEUS_DELAYED_EVENTS=old` (tests): behave like a build from before delayed leaves and
/// expiry, which leaves nothing to take this device out of a call if it dies.
fn like_an_old_build() -> bool {
    std::env::var("MORPHEUS_DELAYED_EVENTS").is_ok_and(|v| v == "old")
}

/// The membership's `content` stamped with when this device joined and, when no delayed
/// leave is there to catch a crash, a short `expires` (renewed by [`renew_membership`]).
fn stamped(content: &CallMemberEventContent, joined_at: u64, short_lived: bool) -> Value {
    let mut value = serde_json::to_value(content).unwrap_or_default();
    value["created_ts"] = json!(joined_at);
    if short_lived && !like_an_old_build() {
        value["expires"] = json!(now_ms().saturating_sub(joined_at) + FALLBACK_EXPIRY.as_millis() as u64);
    }
    value
}

/// Keep a short-lived membership alive while this device is in the call: a fresh
/// `expires` every [`RENEW_EVERY`], so that if the app dies nothing more comes and
/// everyone's view drops the member when it runs out.
async fn renew_membership(room: matrix_sdk::Room, user_id: OwnedUserId, joined_at: u64) {
    let room_id = room.room_id().to_owned();
    while !like_an_old_build() {
        crate::rt::sleep(RENEW_EVERY).await;
        let _writing = membership_writes(&user_id, &room_id).lock_owned().await;
        let kept = memberships()
            .lock()
            .ok()
            .and_then(|k| k.get(&(user_id.clone(), room_id.clone())).cloned());
        let Some((state_key, mut content)) = kept else {
            break;
        };
        content["expires"] = json!(now_ms().saturating_sub(joined_at) + FALLBACK_EXPIRY.as_millis() as u64);
        if let Ok(mut k) = memberships().lock() {
            k.insert((user_id.clone(), room_id.clone()), (state_key.clone(), content.clone()));
        }
        if let Err(err) = room
            .send_state_event_raw(&StateEventType::CallMember.to_string(), &state_key, content)
            .await
        {
            debug!(%err, "renewing the call membership");
        }
    }
}

/// Clear this device's membership now (a join that did not come off).
async fn leave_now(
    _session: &Session,
    room: &matrix_sdk::Room,
    client: &matrix_sdk::Client,
    user_id: &OwnedUserId,
    device_id: &matrix_sdk::ruma::OwnedDeviceId,
) -> crate::Result<()> {
    if let Ok(mut kept) = memberships().lock() {
        kept.remove(&(user_id.clone(), room.room_id().to_owned()));
    }
    let _writing = membership_writes(user_id, &room.room_id().to_owned())
        .lock_owned()
        .await;
    if let Some(delay_id) = stop_heartbeat(user_id, &room.room_id().to_owned())
        && update_delay(client, delay_id, UpdateAction::Send).await.is_ok()
    {
        return Ok(());
    }
    room.send_state_event_for_key(
        &member_state_key(user_id.clone(), device_id.as_str()),
        CallMemberEventContent::new_empty(None),
    )
    .await?;
    Ok(())
}

/// One member of a room's call as its state event says (MatrixRTC); the
/// call's start is worked out from these (`view_model::calls::call_start`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CallMembership {
    /// Left: the event's content is empty.
    pub left: bool,
    /// When this device joined, as it says (`created_ts`).
    pub created_ts: Option<u64>,
    /// When the event was sent (the server's clock).
    pub origin_server_ts: Option<u64>,
    /// How long the membership lasts from when it began (`expires`, an older
    /// way of letting a membership lapse), when it says.
    pub expires_ms: Option<u64>,
}

/// Every call membership event of the room, left ones too.
pub(crate) async fn call_memberships(room: &matrix_sdk::Room) -> Vec<CallMembership> {
    use matrix_sdk::deserialized_responses::RawAnySyncOrStrippedState;
    let Ok(events) = room.get_state_events(StateEventType::CallMember).await else {
        return Vec::new();
    };
    events
        .into_iter()
        .filter_map(|raw| {
            let RawAnySyncOrStrippedState::Sync(raw) = raw else {
                return None;
            };
            let event = raw.deserialize_as::<Value>().ok()?;
            let content = &event["content"];
            Some(CallMembership {
                left: content.get("device_id").is_none(),
                created_ts: content["created_ts"].as_u64(),
                origin_server_ts: event["origin_server_ts"].as_u64(),
                expires_ms: content["expires"].as_u64(),
            })
        })
        .collect()
}
impl Session {
    /// Get ready for a call: find the homeserver's call service and take an
    /// OpenID token, so joining does not wait for them. With a room, its
    /// LiveKit token too. Quiet and cheap to repeat; the app calls it when
    /// it starts and when a voice channel comes into view.
    pub fn prepare_calls(&self, room_id: Option<OwnedRoomId>) -> CoreFuture<()> {
        let client = self.client.clone();
        self.core.run(async move {
            let Some(user_id) = client.user_id().map(ToOwned::to_owned) else {
                return Ok(());
            };
            let services = livekit_services_cached(&client).await;
            if let Err(err) = openid_cached(&client, &user_id).await {
                debug!(%err, "no OpenID token ahead of a call");
                return Ok(());
            }
            if let (Some(room_id), Some(service), Some(device_id)) =
                (room_id, services.first(), client.device_id())
                && let Err(err) =
                    livekit_token_cached(
                        &client,
                        &room_id,
                        &user_id,
                        device_id.as_str(),
                        service,
                        Role::Publisher,
                    )
                        .await
            {
                debug!(err = %err.message, "no call token ahead of a call");
            }
            Ok(())
        })
    }
}

impl CallCredentials {
    /// This device's name in the call (the token's subject), known before
    /// connecting: the media key can go out while LiveKit is being reached.
    pub fn identity(&self) -> Option<String> {
        use base64::Engine as _;
        let payload = self.jwt.split('.').nth(1)?;
        let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(payload.trim_end_matches('='))
            .ok()?;
        let claims: Value = serde_json::from_slice(&bytes).ok()?;
        claims.get("sub")?.as_str().map(str::to_owned)
    }
}

/// Morpheus against what Element Call sends and expects (fixtures written
/// out from its source; see docs/element-call-interop.md).
#[cfg(test)]
#[allow(clippy::expect_used)]
mod element_call_tests {
    use super::*;

    fn fixture(name: &str) -> Value {
        let text = match name {
            "membership" => include_str!("../fixtures/element-call/membership.json"),
            "sfu-get" => include_str!("../fixtures/element-call/sfu-get-request.json"),
            "get-token" => include_str!("../fixtures/element-call/get-token-request.json"),
            "key" => include_str!("../fixtures/element-call/encryption-keys-to-device.json"),
            "notification" => include_str!("../fixtures/element-call/notification.json"),
            "transports" => include_str!("../fixtures/element-call/rtc-transports.json"),
            _ => unreachable!(),
        };
        serde_json::from_str(text).expect("fixture")
    }

    /// Element Call's own reading of a session membership
    /// (`checkSessionsMembershipData`, `CallMembership.parseFromEvent`):
    /// `None` if it would not count it, else its member id and the LiveKit
    /// names it looks for that member under.
    fn as_element_call_reads(sender: &str, content: &Value) -> Option<(String, Vec<String>)> {
        for field in ["device_id", "call_id", "application"] {
            content.get(field)?.as_str()?;
        }
        content["focus_active"]["type"].as_str()?;
        if content["application"] != "m.call" || content["call_id"] != "" {
            return None;
        }
        let device = content["device_id"].as_str()?;
        let member_id = content["membershipID"]
            .as_str()
            .map(str::to_owned)
            .unwrap_or(format!("{sender}:{device}"));
        let transports: Vec<&Value> = content["foci_preferred"]
            .as_array()?
            .iter()
            .filter(|t| t["type"] == "livekit")
            .collect();
        let mut identities = Vec::new();
        if transports.iter().any(|t| t.get("url").is_some()) {
            use base64::Engine as _;
            use sha2::Digest as _;
            let parts = json!([sender, member_id]).to_string();
            identities.push(
                base64::engine::general_purpose::STANDARD_NO_PAD
                    .encode(sha2::Sha256::digest(parts.as_bytes())),
            );
        }
        if transports.iter().any(|t| t.get("livekit_service_url").is_some()) {
            identities.push(format!("{sender}:{device}"));
        }
        Some((member_id, identities))
    }

    /// The LiveKit name lk-jwt-service (v0.10) gives for each request.
    fn token_service_names(user: &str, path: &str, body: &Value) -> String {
        match path {
            "sfu/get" => format!("{user}:{}", body["device_id"].as_str().expect("device")),
            "get_token" => {
                use base64::Engine as _;
                use sha2::Digest as _;
                let member = &body["member"];
                let parts = json!([user, member["claimed_device_id"], member["id"]]).to_string();
                base64::engine::general_purpose::STANDARD_NO_PAD
                    .encode(sha2::Sha256::digest(parts.as_bytes()))
            }
            _ => unreachable!(),
        }
    }

    #[test]
    fn element_call_membership_counts_as_in_the_call() {
        let mut event = fixture("membership");
        // Fresh, or it has expired (`created_ts` + 4 h).
        let now = u64::from(MilliSecondsSinceUnixEpoch::now().get());
        event["content"]["created_ts"] = json!(now);
        event["origin_server_ts"] = json!(now);
        let parsed: matrix_sdk::ruma::events::call::member::OriginalSyncCallMemberEvent =
            serde_json::from_value(event.clone()).expect("ruma reads Element Call's membership");
        let active = parsed.content.active_memberships(Some(parsed.origin_server_ts));
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].device_id().as_str(), "ELEMENTDEV");
        assert_eq!(
            services_in(event["content"].get("foci_preferred")),
            vec!["http://localhost:8080".to_owned()]
        );
        // Morpheus looks for them under the name Element Call publishes as.
        let user: OwnedUserId = "@ellie:localhost".try_into().expect("user");
        let (_, theirs) =
            as_element_call_reads("@ellie:localhost", &event["content"]).expect("element reads");
        let ours = livekit_identities(&user, "ELEMENTDEV");
        assert!(theirs.iter().all(|id| ours.contains(id)), "{ours:?} lacks {theirs:?}");
    }

    #[test]
    fn element_call_finds_morpheus_under_the_name_morpheus_has_in_livekit() {
        let room: OwnedRoomId = "!call:localhost".try_into().expect("room");
        let user: OwnedUserId = "@me:localhost".try_into().expect("user");
        let device: matrix_sdk::ruma::OwnedDeviceId = "MYDEVICE".into();
        let content =
            serde_json::to_value(member_content(&room, &device, "http://localhost:8080"))
                .expect("content");
        let (member_id, looks_for) =
            as_element_call_reads(user.as_str(), &content).expect("Element Call counts it");
        assert_eq!(member_id, "@me:localhost:MYDEVICE");
        // The name the token service gives Morpheus (its first request).
        let [(path, body), _] = token_requests(&room, &user, device.as_str(), &json!({}));
        let name = token_service_names(user.as_str(), path, &body);
        assert!(
            looks_for.contains(&name),
            "Element Call looks for {looks_for:?}, Morpheus is {name}"
        );
    }

    #[test]
    fn token_requests_are_element_calls() {
        let room: OwnedRoomId = "!call:localhost".try_into().expect("room");
        let user: OwnedUserId = "@ellie:localhost".try_into().expect("user");
        let openid = fixture("sfu-get")["openid_token"].clone();
        let [(first, body), (then, fallback)] =
            token_requests(&room, &user, "ELEMENTDEV", &openid);
        // Element Call's publisher asks `/sfu/get`, exactly so.
        assert_eq!((first, body), ("sfu/get", fixture("sfu-get")));
        // `/get_token` as Element Call's subscriber asks it, but for the member id.
        let mut expected = fixture("get-token");
        expected["member"]["id"] = fallback["member"]["id"].clone();
        assert_eq!((then, fallback), ("get_token", expected));
    }

    #[test]
    fn element_call_keys_are_read_at_their_index_for_their_livekit_name() {
        let room: OwnedRoomId = "!call:localhost".try_into().expect("room");
        let event = fixture("key");
        let sender: OwnedUserId = "@ellie:localhost".try_into().expect("user");
        let newest = Mutex::default();
        let keys = to_device_keys_in(&room, &sender, &event["content"], &newest);
        assert_eq!(keys.len(), 1, "{keys:?}");
        let key = &keys[0];
        assert_eq!(key.user_id, sender);
        assert_eq!(key.device_id, "ELEMENTDEV");
        assert_eq!(key.index, 1);
        assert_eq!(key.key, (0u8..16).collect::<Vec<u8>>());
        // Filed under the name Element Call publishes as (`/sfu/get`'s).
        assert!(
            key.livekit_identities
                .contains(&"@ellie:localhost:ELEMENTDEV".to_owned()),
            "{:?}",
            key.livekit_identities
        );
        // Another room's call: not this one's key.
        let other: OwnedRoomId = "!other:localhost".try_into().expect("room");
        assert!(to_device_keys_in(&other, &sender, &event["content"], &newest).is_empty());
        // `keys` alone (no `media_key`) is read too, as Element Call does.
        let mut older = event["content"].clone();
        older.as_object_mut().expect("object").remove("media_key");
        assert_eq!(to_device_keys_in(&room, &sender, &older, &newest).len(), 1);
    }

    /// Element X's reading of a call's intent, from the ring it answers
    /// (`TimelineEventToNotificationContentMapper`: anything but "audio" is
    /// VIDEO) and from the memberships of a call it joins
    /// (`RoomCallStatePresenter`): whether it opens the call as a voice
    /// call. A video call starts with the camera on, and Element Call then
    /// opens camera and microphone with one request
    /// (`enableCameraAndMicrophone`): where the camera cannot be opened, the
    /// microphone is not published either, and the camera switch hangs.
    fn element_x_voice_call(content: &Value) -> bool {
        content["m.call.intent"] == "audio"
    }

    #[test]
    fn element_x_answers_a_morpheus_call_as_a_voice_call() {
        // Element's own voice call rings so.
        assert!(element_x_voice_call(&fixture("notification")["content"]));
        let room: OwnedRoomId = "!call:localhost".try_into().expect("room");
        let device: matrix_sdk::ruma::OwnedDeviceId = "MYDEVICE".into();
        let callee: OwnedUserId = "@ellie:localhost".try_into().expect("user");
        let membership: OwnedEventId = "$membership".try_into().expect("event");
        let ring = serde_json::to_value(ring_content(vec![callee], membership)).expect("ring");
        assert!(element_x_voice_call(&ring), "Element X answers {ring} as a video call");
        let joined = serde_json::to_value(member_content(&room, &device, "http://localhost:8080"))
            .expect("content");
        assert!(element_x_voice_call(&joined), "Element X joins {joined} as a video call");
        // With the camera on it is a video call, as Element Call's own is.
        let camera = with_media(joined, CallMedia { camera: true, ..CallMedia::default() });
        assert_eq!(camera["m.call.intent"], "video");
        let off = with_media(camera, CallMedia::default());
        assert_eq!(off["m.call.intent"], "audio");
    }

    #[test]
    fn the_stable_transports_list_is_asked_first_as_element_x_asks() {
        // matrix.org serves only `v1` (`org.matrix.msc4143.stable`); Element
        // X (matrix-rust-sdk `discover_rtc_transports`) asks it before the
        // well-known, so Morpheus must too, or the two may publish on
        // different services.
        assert_eq!(TRANSPORTS_PATHS[0], "/_matrix/client/v1/rtc/transports");
        assert_eq!(
            services_in(fixture("transports").get("rtc_transports")),
            vec!["https://matrix-rtc.example.com/livekit/jwt".to_owned()]
        );
    }

    #[test]
    fn a_token_says_whether_it_lets_this_device_publish() {
        use base64::Engine as _;
        let jwt = |claims: Value| {
            let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
            format!("{}.{}.sig", b64.encode("{}"), b64.encode(claims.to_string()))
        };
        let full = jwt(json!({ "sub": "@me:localhost:DEV", "video": { "room": "abc", "canPublish": true } }));
        let listen = jwt(json!({ "sub": "x", "video": { "room": "abc", "canPublish": false } }));
        // LiveKit lets a token without the grant publish.
        let unsaid = jwt(json!({ "sub": "x", "video": { "room": "abc" } }));
        assert_eq!(publish_rights(&full), Some(true));
        assert_eq!(publish_rights(&listen), Some(false));
        assert_eq!(publish_rights(&unsaid), Some(true));
        assert_eq!(publish_rights("not a jwt"), None);
    }

    #[test]
    fn short_ids_are_the_call_crates() {
        // `morpheus_call::short_id` pins the same value: a log line from
        // either crate names the same person the same way.
        assert_eq!(short_id("@me:localhost:DEV"), "8eae53");
        assert_ne!(short_id("@me:localhost:DEV"), short_id("@me:localhost:DEW"));
    }

    /// Element Call's reading of a to-device key event
    /// (`ToDeviceKeyTransport.getValidEventContent`): the room, the key and
    /// its index, and the device that sent it.
    fn as_element_call_reads_key(room: &str, content: &Value) -> Option<(String, u64, String)> {
        if content["room_id"] != room {
            return None;
        }
        let parse = |media: &Value| {
            let key = media["key"].as_str().filter(|k| !k.is_empty())?;
            Some((key.to_owned(), media["index"].as_u64()?))
        };
        let (key, index) = parse(&content["media_key"]).or_else(|| parse(&content["keys"]))?;
        let device = content["member"]["claimed_device_id"].as_str()?.to_owned();
        Some((key, index, device))
    }

    #[test]
    fn morpheus_keys_read_as_element_call_reads_them() {
        use base64::Engine as _;
        let room: OwnedRoomId = "!call:localhost".try_into().expect("room");
        let user: OwnedUserId = "@me:localhost".try_into().expect("user");
        let key: Vec<u8> = (0u8..16).collect();
        let content = to_device_key_content(&room, &user, "MYDEVICE", &key, "@me:localhost:MYDEVICE", 7);
        let (sent, index, device) =
            as_element_call_reads_key(room.as_str(), &content).expect("Element Call reads it");
        assert_eq!(base64::engine::general_purpose::STANDARD.decode(sent).expect("b64"), key);
        assert_eq!((index, device.as_str()), (0, "MYDEVICE"));
        // Under the member id Element Call gives Morpheus's membership.
        assert_eq!(content["member_id"], "@me:localhost:MYDEVICE");
        assert_eq!(content["member"]["id"], "@me:localhost:MYDEVICE");
        // And Morpheus reads its own (the name it has in the call first).
        let newest = Mutex::default();
        let back = to_device_keys_in(&room, &user, &content, &newest);
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].key, key);
        assert_eq!(back[0].livekit_identity.as_deref(), Some("@me:localhost:MYDEVICE"));
    }
}

impl Session {
    /// Whether the homeserver will hang up for this device on its own if the app dies in
    /// `room_id`'s call (a delayed leave is armed and being postponed). For diagnostics.
    pub fn delayed_leave_armed(&self, room_id: &OwnedRoomId) -> bool {
        self.client
            .user_id()
            .is_some_and(|user| delayed_leave_armed(&user.to_owned(), room_id))
    }
}

impl Session {
    /// A few seconds after a leave: ask the server (not the local store, which may not have synced) whether this device is still in the room's
    /// call, and clear it again if so (#497). The delayed-event send can answer yes and not take effect; a state event cannot.
    fn verify_left(&self, room: matrix_sdk::Room, user_id: OwnedUserId, device_id: matrix_sdk::ruma::OwnedDeviceId) {
        self.core.spawn(async move {
            for _ in 0..3 {
                crate::rt::sleep(std::time::Duration::from_secs(4)).await;
                let key = format!("_{user_id}_{device_id}_m.call");
                let now = room
                    .client()
                    .send(get_state_event_for_key::v3::Request::new(room.room_id().to_owned(), StateEventType::CallMember, key))
                    .await;
                let still_in = now
                    .ok()
                    .and_then(|reply| serde_json::from_str::<Value>(reply.event_or_content.get()).ok())
                    .is_some_and(|content| content.get("device_id").is_some());
                if !still_in {
                    return;
                }
                tracing::warn!(room = %room.room_id(), "the call leave did not land; sending it again");
                let _ = room
                    .send_state_event_for_key(&member_state_key(user_id.clone(), device_id.as_str()), CallMemberEventContent::new_empty(None))
                    .await;
            }
        });
    }
}
