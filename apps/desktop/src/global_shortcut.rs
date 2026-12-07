//! The push-to-talk shortcut outside the app (#804). Where the platform lets an
//! app see key presses and releases globally, they become `ptt press` and
//! `ptt release`: on Wayland through the XDG GlobalShortcuts portal
//! (`Activated` and `Deactivated`), the compositor owning the binding (KDE and
//! GNOME ask the user in their own dialog; Hyprland binds it in
//! `hyprland.conf` as `global, morpheus:push-to-talk`). Anywhere else the
//! user binds `morpheus ptt press|release` themselves.

use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};

use crate::view_model::ptt::Action;

/// The portal's shortcut id (what `hyprland.conf` names after `morpheus:`).
pub const SHORTCUT_ID: &str = "push-to-talk";

/// What the app found out about the portal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Portal {
    /// Not looked yet.
    Unknown,
    /// No GlobalShortcuts portal (or no session bus).
    Missing,
    /// Registered: the compositor delivers the shortcut.
    Registered,
}

static PORTAL: AtomicU8 = AtomicU8::new(0);
/// When (ms on the push-to-talk clock, plus one) a press last arrived by any way.
static LAST_PRESS_MS: AtomicU64 = AtomicU64::new(0);

pub fn portal() -> Portal {
    match PORTAL.load(Ordering::Relaxed) {
        1 => Portal::Missing,
        2 => Portal::Registered,
        _ => Portal::Unknown,
    }
}

/// A press reached the app (the portal, the command, the button): the
/// settings page shows that the shortcut works.
pub fn note_press(now_ms: u64) {
    LAST_PRESS_MS.store(now_ms + 1, Ordering::Relaxed);
}

/// Whether any press has reached the app since it started.
pub fn press_seen() -> bool {
    LAST_PRESS_MS.load(Ordering::Relaxed) != 0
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

/// [`start`] with the app's own handling, once (a second call does nothing).
pub fn start_once() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        start(|action| crate::send_command(crate::Command::Ptt(action)));
    });
}

/// Start listening: on Linux, registers with the portal in the background.
/// `on_action` is called from the listener's thread.
#[cfg(target_os = "linux")]
pub fn start(on_action: impl Fn(Action) + Send + Sync + 'static) {
    std::thread::spawn(move || match portal_loop(&on_action) {
        Ok(()) => {}
        Err(err) => {
            if PORTAL.load(Ordering::Relaxed) != 2 {
                PORTAL.store(1, Ordering::Relaxed);
            }
            eprintln!("morpheus-desktop: global shortcut portal: {err}");
        }
    });
}

#[cfg(not(target_os = "linux"))]
pub fn start(_on_action: impl Fn(Action) + Send + 'static) {}

#[cfg(target_os = "linux")]
fn portal_loop(on_action: &(dyn Fn(Action) + Sync)) -> zbus::Result<()> {
    use std::collections::HashMap;
    use zbus::{
        blocking::{Connection, Proxy},
        zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value},
    };

    const BUS: &str = "org.freedesktop.portal.Desktop";
    const PATH: &str = "/org/freedesktop/portal/desktop";
    const IFACE: &str = "org.freedesktop.portal.GlobalShortcuts";

    let connection = Connection::session()?;
    let shortcuts = Proxy::new(&connection, BUS, PATH, IFACE)?;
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
            &connection,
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
    PORTAL.store(2, Ordering::Relaxed);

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
}
