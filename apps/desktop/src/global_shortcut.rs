//! The push-to-talk shortcut outside the app (#804). Where the platform lets an
//! app see key presses and releases globally, they become `ptt press` and
//! `ptt release`: on Wayland through the XDG GlobalShortcuts portal
//! (`Activated` and `Deactivated`), the compositor owning the binding (KDE and
//! GNOME ask the user in their own dialog; Hyprland binds it in
//! `hyprland.conf` as `global, <app id>:push-to-talk`). Anywhere else the
//! user binds `morpheus-desktop ptt press|release` themselves.

use std::sync::Mutex;

use crate::view_model::ptt::{Action, PORTAL_APP_ID};

/// The portal's shortcut id (what `hyprland.conf` names after the app id and a colon).
pub const SHORTCUT_ID: &str = "push-to-talk";

/// What the app found out about the portal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Portal {
    /// Not asked (push to talk is off, or the portal is being asked).
    Unknown,
    /// The portal could not be used: why.
    Failed(String),
    /// Registered: the compositor delivers the shortcut.
    Registered,
}

static PORTAL: Mutex<Portal> = Mutex::new(Portal::Unknown);
/// Whether a portal thread runs (so it is started once, and again after it failed).
static RUNNING: Mutex<bool> = Mutex::new(false);
/// When (ms on the push-to-talk clock, plus one) a press last arrived by any way.
static LAST_PRESS_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn portal() -> Portal {
    PORTAL.lock().map(|p| p.clone()).unwrap_or(Portal::Unknown)
}

fn set_portal(status: Portal) {
    if let Ok(mut p) = PORTAL.lock() {
        *p = status;
    }
}

/// A press reached the app (the portal, the command, the button): the
/// settings page shows that the shortcut works.
pub fn note_press(now_ms: u64) {
    LAST_PRESS_MS.store(now_ms + 1, std::sync::atomic::Ordering::Relaxed);
}

/// Whether any press has reached the app since it started.
pub fn press_seen() -> bool {
    LAST_PRESS_MS.load(std::sync::atomic::Ordering::Relaxed) != 0
}

/// The action a portal signal means.
pub fn action_of_signal(member: &str, shortcut_id: &str) -> Option<Action> {
    if shortcut_id != SHORTCUT_ID {
        return None;
    }
    match member {
        "Activated" => Some(Action::Press),
        "Deactivated" => Some(Action::Release),
        _ => None,
    }
}

/// The path a portal request's reply comes on, which must be listened to
/// before the call is made: `/org/freedesktop/portal/desktop/request/<sender>/<token>`
/// with the sender's unique name minus its colon and dots turned to
/// underscores.
pub fn request_path(unique_name: &str, token: &str) -> String {
    let sender = unique_name.trim_start_matches(':').replace('.', "_");
    format!("/org/freedesktop/portal/desktop/request/{sender}/{token}")
}

/// Register with the portal, in the background, when push to talk is on: once,
/// and again if the last try failed (push to talk switched off and on).
pub fn start_once() {
    if let Ok(mut running) = RUNNING.lock() {
        if *running {
            return;
        }
        *running = true;
    }
    start(|action| crate::send_command(crate::Command::Ptt(action)));
}

/// Start listening: on Linux, registers with the portal in a thread.
/// `on_action` is called from the listener's thread.
#[cfg(target_os = "linux")]
fn start(on_action: impl Fn(Action) + Send + Sync + 'static) {
    std::thread::spawn(move || {
        set_portal(Portal::Unknown);
        let result = connect()
            .and_then(|connection| portal_loop(&connection, &on_action, &set_portal));
        let why = match result {
            Ok(()) => "the portal went away".to_owned(),
            Err(err) => err.to_string(),
        };
        tracing::warn!(target: "morpheus", "global shortcut portal: {why}");
        set_portal(Portal::Failed(why));
        if let Ok(mut running) = RUNNING.lock() {
            *running = false;
        }
    });
}

#[cfg(not(target_os = "linux"))]
fn start(_on_action: impl Fn(Action) + Send + Sync + 'static) {
    set_portal(Portal::Failed("not on Linux".into()));
    if let Ok(mut running) = RUNNING.lock() {
        *running = false;
    }
}

/// The bus the portal is on: the session bus; `MORPHEUS_PORTAL_ADDRESS` names
/// another (a private one with a fake portal). Test runs (`MORPHEUS_E2E_PORT`)
/// never touch the session bus: they would register on the user's own desktop.
#[cfg(target_os = "linux")]
fn connect() -> zbus::Result<zbus::blocking::Connection> {
    if let Ok(address) = std::env::var("MORPHEUS_PORTAL_ADDRESS") {
        return zbus::blocking::connection::Builder::address(address.as_str())?.build();
    }
    if std::env::var_os("MORPHEUS_E2E_PORT").is_some() {
        return Err(zbus::Error::Failure("not asked in a test run".into()));
    }
    zbus::blocking::Connection::session()
}

/// Talk to the portal on `connection` until it goes away: bind the shortcut,
/// then call `on_action` for each press and release.
#[cfg(target_os = "linux")]
fn portal_loop(
    connection: &zbus::blocking::Connection,
    on_action: &(dyn Fn(Action) + Sync),
    set_status: &dyn Fn(Portal),
) -> zbus::Result<()> {
    use std::collections::HashMap;
    use zbus::{
        blocking::Proxy,
        zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value},
    };

    const BUS: &str = "org.freedesktop.portal.Desktop";
    const PATH: &str = "/org/freedesktop/portal/desktop";
    const IFACE: &str = "org.freedesktop.portal.GlobalShortcuts";

    // An app outside a sandbox has no app id for the portal until it says which
    // one it is (GlobalShortcuts binds shortcuts to an app); an error here is
    // logged, and the rest tried anyway (a sandbox already has an id).
    let registry = Proxy::new(
        connection,
        BUS,
        PATH,
        "org.freedesktop.host.portal.Registry",
    )?;
    let no_options: HashMap<&str, Value> = HashMap::new();
    if let Err(err) = registry.call_method("Register", &(PORTAL_APP_ID, no_options)) {
        tracing::warn!(target: "morpheus", "global shortcut portal: Registry.Register({PORTAL_APP_ID}) failed: {err}");
    }
    let shortcuts = Proxy::new(connection, BUS, PATH, IFACE)?;
    // Without the portal this property read fails (no such interface).
    let _version: u32 = shortcuts.get_property("version")?;
    let unique = connection
        .unique_name()
        .map(|n| n.to_string())
        .unwrap_or_default();

    // One portal request: listen for its reply first, then make the call.
    let request = |token: &str,
                   call: &dyn Fn() -> zbus::Result<OwnedObjectPath>|
     -> zbus::Result<HashMap<String, OwnedValue>> {
        let path = request_path(&unique, token);
        let reply = Proxy::new(
            connection,
            BUS,
            ObjectPath::try_from(path)?,
            "org.freedesktop.portal.Request",
        )?;
        let mut responses = reply.receive_signal("Response")?;
        call()?;
        let message = responses
            .next()
            .ok_or_else(|| zbus::Error::Failure("no portal reply".into()))?;
        let (code, results): (u32, HashMap<String, OwnedValue>) = message.body().deserialize()?;
        if code != 0 {
            return Err(zbus::Error::Failure(format!("the portal said {code}")));
        }
        Ok(results)
    };

    let session_token = format!("morpheus_ptt_{}", std::process::id());
    let created = request("morpheus_ptt_create", &|| {
        let mut options: HashMap<&str, Value> = HashMap::new();
        options.insert("handle_token", Value::from("morpheus_ptt_create"));
        options.insert("session_handle_token", Value::from(session_token.as_str()));
        shortcuts.call("CreateSession", &(options,))
    })?;
    let session: String = created
        .get("session_handle")
        .and_then(|v| <&str>::try_from(v).ok().map(str::to_owned))
        .ok_or_else(|| zbus::Error::Failure("no session handle".into()))?;
    let session_path = ObjectPath::try_from(session.as_str())?;

    // Listen before binding, so the first press is not lost.
    let mut activated = shortcuts.receive_signal("Activated")?;
    let mut deactivated = shortcuts.receive_signal("Deactivated")?;

    request("morpheus_ptt_bind", &|| {
        let mut details: HashMap<&str, Value> = HashMap::new();
        details.insert("description", Value::from("Push to talk"));
        let list = vec![(SHORTCUT_ID, details)];
        let mut options: HashMap<&str, Value> = HashMap::new();
        options.insert("handle_token", Value::from("morpheus_ptt_bind"));
        shortcuts.call("BindShortcuts", &(&session_path, list, "", options))
    })?;
    tracing::info!(target: "morpheus", "global shortcut portal: {PORTAL_APP_ID}:{SHORTCUT_ID} bound");
    set_status(Portal::Registered);

    // Both signals on two threads; the proxy iterators block.
    std::thread::scope(|scope| {
        scope.spawn(|| {
            for message in deactivated.by_ref() {
                if let Ok((_, id, _, _)) = message
                    .body()
                    .deserialize::<(ObjectPath, String, u64, HashMap<String, OwnedValue>)>()
                    && let Some(action) = action_of_signal("Deactivated", &id)
                {
                    on_action(action);
                }
            }
        });
        for message in activated.by_ref() {
            if let Ok((_, id, _, _)) = message
                .body()
                .deserialize::<(ObjectPath, String, u64, HashMap<String, OwnedValue>)>()
                && let Some(action) = action_of_signal("Activated", &id)
            {
                on_action(action);
            }
        }
    });
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn the_portals_signals_are_press_and_release_of_our_shortcut() {
        assert_eq!(action_of_signal("Activated", SHORTCUT_ID), Some(Action::Press));
        assert_eq!(action_of_signal("Deactivated", SHORTCUT_ID), Some(Action::Release));
        assert_eq!(action_of_signal("Activated", "other"), None);
        assert_eq!(action_of_signal("ShortcutsChanged", SHORTCUT_ID), None);
    }

    #[test]
    fn the_request_path_follows_the_portal_rule() {
        assert_eq!(
            request_path(":1.234", "tok"),
            "/org/freedesktop/portal/desktop/request/1_234/tok"
        );
    }

    /// A fake portal on a private session bus (never the user's): it records
    /// each call the app makes, answers like the real one, and then presses and
    /// lets go of the shortcut.
    #[cfg(target_os = "linux")]
    mod fake {
        use super::*;
        use std::collections::HashMap;
        use zbus::{
            blocking::{Connection, MessageIterator, connection::Builder},
            zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value},
        };

        /// One call the app made: its name and what it carried.
        #[derive(Debug, Clone, Default)]
        pub struct Call {
            pub name: String,
            pub app_id: String,
            pub option_keys: Vec<String>,
            pub shortcut_ids: Vec<String>,
            pub descriptions: Vec<String>,
        }

        pub fn run(address: String, calls: std::sync::mpsc::Sender<Call>) {
            let conn = Builder::address(address.as_str())
                .unwrap()
                .name("org.freedesktop.portal.Desktop")
                .unwrap()
                .build()
                .unwrap();
            let keys = |o: &HashMap<String, OwnedValue>| {
                let mut k: Vec<String> = o.keys().cloned().collect();
                k.sort();
                k
            };
            for message in MessageIterator::from(&conn) {
                let Ok(message) = message else { continue };
                let header = message.header();
                if header.message_type() != zbus::message::Type::MethodCall {
                    continue;
                }
                let member = header.member().map(|m| m.to_string()).unwrap_or_default();
                let interface = header.interface().map(|i| i.to_string()).unwrap_or_default();
                let sender = header.sender().map(|s| s.to_string()).unwrap_or_default();
                drop(header);
                let respond = |token: &str, results: HashMap<&str, Value>| {
                    let path = request_path(&sender, token);
                    conn.reply(&message.header(), &ObjectPath::try_from(path.as_str()).unwrap())
                        .unwrap();
                    conn.emit_signal(
                        None::<&str>,
                        path.as_str(),
                        "org.freedesktop.portal.Request",
                        "Response",
                        &(0u32, results),
                    )
                    .unwrap();
                };
                match (interface.as_str(), member.as_str()) {
                    ("org.freedesktop.DBus.Properties", "GetAll") => {
                        let mut all: HashMap<&str, Value> = HashMap::new();
                        all.insert("version", Value::U32(1));
                        conn.reply(&message.header(), &all).unwrap();
                    }
                    ("org.freedesktop.DBus.Properties", "Get") => {
                        conn.reply(&message.header(), &Value::U32(1)).unwrap();
                    }
                    ("org.freedesktop.host.portal.Registry", "Register") => {
                        let (app_id, _): (String, HashMap<String, OwnedValue>) =
                            message.body().deserialize().unwrap();
                        calls
                            .send(Call { name: "Register".into(), app_id, ..Call::default() })
                            .unwrap();
                        conn.reply(&message.header(), &()).unwrap();
                    }
                    ("org.freedesktop.portal.GlobalShortcuts", "CreateSession") => {
                        let (options,): (HashMap<String, OwnedValue>,) =
                            message.body().deserialize().unwrap();
                        calls
                            .send(Call {
                                name: "CreateSession".into(),
                                option_keys: keys(&options),
                                ..Call::default()
                            })
                            .unwrap();
                        let token = <&str>::try_from(&options["handle_token"]).unwrap().to_owned();
                        let mut results = HashMap::new();
                        results.insert(
                            "session_handle",
                            Value::from("/org/freedesktop/portal/desktop/session/fake/ptt"),
                        );
                        respond(&token, results);
                    }
                    ("org.freedesktop.portal.GlobalShortcuts", "BindShortcuts") => {
                        let (_, list, _, options): (
                            OwnedObjectPath,
                            Vec<(String, HashMap<String, OwnedValue>)>,
                            String,
                            HashMap<String, OwnedValue>,
                        ) = message.body().deserialize().unwrap();
                        calls
                            .send(Call {
                                name: "BindShortcuts".into(),
                                option_keys: keys(&options),
                                shortcut_ids: list.iter().map(|(id, _)| id.clone()).collect(),
                                descriptions: list
                                    .iter()
                                    .filter_map(|(_, d)| {
                                        <&str>::try_from(d.get("description")?).ok().map(str::to_owned)
                                    })
                                    .collect(),
                                ..Call::default()
                            })
                            .unwrap();
                        let token = <&str>::try_from(&options["handle_token"]).unwrap().to_owned();
                        respond(&token, HashMap::new());
                        // The user presses and lets go of the key.
                        for signal in ["Activated", "Deactivated"] {
                            conn.emit_signal(
                                None::<&str>,
                                "/org/freedesktop/portal/desktop",
                                "org.freedesktop.portal.GlobalShortcuts",
                                signal,
                                &(
                                    ObjectPath::try_from(
                                        "/org/freedesktop/portal/desktop/session/fake/ptt",
                                    )
                                    .unwrap(),
                                    SHORTCUT_ID,
                                    0u64,
                                    HashMap::<&str, Value>::new(),
                                ),
                            )
                            .unwrap();
                        }
                    }
                    _ => {}
                }
            }
        }

        pub fn connect(address: &str) -> Connection {
            Builder::address(address).unwrap().build().unwrap()
        }
    }

    /// The app registers its id first, then creates a session and binds the
    /// push-to-talk shortcut with the options the portal's spec asks for, and
    /// hears a press and a release. Without the id (`Registry.Register`) the
    /// real portal has no app to bind the shortcut to (#804).
    #[cfg(target_os = "linux")]
    #[test]
    fn it_registers_its_app_id_then_binds_the_shortcut_and_hears_it() {
        let Ok(daemon) = std::process::Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address"])
            .stdout(std::process::Stdio::piped())
            .spawn()
        else {
            eprintln!("no dbus-daemon: skipping");
            return;
        };
        let mut daemon = daemon;
        let mut address = String::new();
        {
            use std::io::BufRead as _;
            let out = daemon.stdout.take().unwrap();
            std::io::BufReader::new(out).read_line(&mut address).unwrap();
        }
        let address = address.trim().to_owned();
        let (calls_tx, calls_rx) = std::sync::mpsc::channel();
        let fake_address = address.clone();
        std::thread::spawn(move || fake::run(fake_address, calls_tx));
        std::thread::sleep(std::time::Duration::from_millis(500));

        let (actions_tx, actions_rx) = std::sync::mpsc::channel();
        let (status_tx, status_rx) = std::sync::mpsc::channel();
        let client = fake::connect(&address);
        std::thread::spawn(move || {
            let actions = std::sync::Mutex::new(actions_tx);
            let status = std::sync::Mutex::new(status_tx);
            let result = portal_loop(
                &client,
                &move |a| {
                    let _ = actions.lock().unwrap().send(a);
                },
                &move |s| {
                    let _ = status.lock().unwrap().send(s);
                },
            );
            let _ = result;
        });
        let wait = std::time::Duration::from_secs(10);
        let got_status = status_rx.recv_timeout(wait);
        let press = actions_rx.recv_timeout(wait);
        let release = actions_rx.recv_timeout(wait);
        let calls: Vec<_> = calls_rx.try_iter().collect();
        let _ = daemon.kill();

        let names: Vec<_> = calls.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["Register", "CreateSession", "BindShortcuts"], "{calls:?}");
        let id = &calls[0].app_id;
        assert_eq!(id, PORTAL_APP_ID);
        assert!(id.contains('.'), "the portal wants a reverse-DNS app id");
        assert_eq!(calls[1].option_keys, ["handle_token", "session_handle_token"]);
        assert_eq!(calls[2].shortcut_ids, [SHORTCUT_ID]);
        assert_eq!(calls[2].descriptions, ["Push to talk"]);
        assert_eq!(calls[2].option_keys, ["handle_token"]);
        assert_eq!(got_status, Ok(Portal::Registered));
        assert_eq!(press, Ok(Action::Press));
        assert_eq!(release, Ok(Action::Release));
    }
}
