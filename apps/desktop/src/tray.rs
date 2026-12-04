//! The system tray icon (`apps/desktop/src/tray.rs`): left click opens
//! Morpheus, right click offers Discord's menu (open, check for updates,
//! acknowledgements, quit). StatusNotifierItem through `ksni`.
//!
//! Closing the window hides it: the app (sync, notifications, rings) keeps
//! running, and the tray brings it back.

use crate::view_model::i18n::ts;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

/// What the user asked for from the tray.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    Open,
    CheckForUpdates,
    Acknowledgements,
    Quit,
}

impl TrayAction {
    /// Menu order, Discord's.
    pub const MENU: [TrayAction; 4] = [
        TrayAction::Open,
        TrayAction::CheckForUpdates,
        TrayAction::Acknowledgements,
        TrayAction::Quit,
    ];

    pub fn label(self) -> &'static str {
        match self {
            TrayAction::Open => ts("Open Morpheus"),
            TrayAction::CheckForUpdates => ts("Check for Updates…"),
            TrayAction::Acknowledgements => ts("Acknowledgements"),
            TrayAction::Quit => ts("Quit Morpheus"),
        }
    }
}

/// Runs on whatever thread the tray reports on.
pub type Handler = Arc<dyn Fn(TrayAction) + Send + Sync>;

/// Whether closing the window may hide it: there is a tray to bring it back
/// (or this is a test run, which closes windows to see what keeps running).
static HIDES_ON_CLOSE: AtomicBool = AtomicBool::new(false);

pub fn hides_on_close() -> bool {
    HIDES_ON_CLOSE.load(Ordering::Relaxed) && keeps_running()
}

/// The "Keep running in the background" setting (on unless turned off): when
/// off, closing the window quits even with a tray.
static KEEP_RUNNING: AtomicBool = AtomicBool::new(true);

pub fn keeps_running() -> bool {
    KEEP_RUNNING.load(Ordering::Relaxed)
}

/// Turn the setting on or off and keep the choice with the device's settings.
/// The window system's own closes (Alt+F4, the taskbar) follow it at once.
pub fn set_keep_running(dir: &std::path::Path, on: bool) {
    KEEP_RUNNING.store(on, Ordering::Relaxed);
    gpui::KEEP_RUNNING_WITHOUT_WINDOWS.store(hides_on_close(), Ordering::Relaxed);
    if let Err(err) = crate::view_model::settings::save_keep_running(dir, on) {
        eprintln!("morpheus-desktop: saving the keep-running setting: {err}");
    }
}

/// Whether this run puts up a tray icon: always, except that test runs (which
/// open many windows) ask for it with `MORPHEUS_E2E_TRAY`.
pub fn wanted() -> bool {
    std::env::var_os("MORPHEUS_E2E_PORT").is_none()
        || std::env::var_os("MORPHEUS_E2E_TRAY").is_some()
}

/// The windows taskbar theme (`SystemUsesLightTheme`) to the icon it needs:
/// a light taskbar wants the dark logo; a dark one, or no answer, the white.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn dark_icon_wanted(system_uses_light_theme: Option<u32>) -> bool {
    system_uses_light_theme == Some(1)
}

/// The logo as 64x64 RGBA: white (`apps/desktop/assets/tray.png`) or, for a
/// light taskbar, dark (`tray-dark.png`, the same shape in near black).
fn logo_rgba(dark: bool) -> Result<(Vec<u8>, u32, u32), String> {
    let bytes: &[u8] = if dark {
        include_bytes!("../assets/tray-dark.png")
    } else {
        include_bytes!("../assets/tray.png")
    };
    let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
    match info.color_type {
        png::ColorType::Rgba => Ok((buf[..info.buffer_size()].to_vec(), info.width, info.height)),
        png::ColorType::Rgb => Ok((
            buf[..info.buffer_size()]
                .chunks(3)
                .flat_map(|p| [p[0], p[1], p[2], 255])
                .collect(),
            info.width,
            info.height,
        )),
        other => Err(format!("unsupported tray png colour type {other:?}")),
    }
}

/// The icon to show: the logo for the taskbar (`dark`) with the unread dot
/// for `count` (the plain logo at 0).
#[cfg_attr(target_os = "linux", allow(dead_code))]
fn badged_logo(dark: bool, count: usize) -> Result<(Vec<u8>, u32, u32), String> {
    let (rgba, w, h) = logo_rgba(dark)?;
    Ok((crate::badge::tray_icon(&rgba, w, h, count), w, h))
}

/// Recolour every pixel of `rgba` to `tint`, keeping the alpha channel (the
/// logo's shape and antialiased edges): a clear pixel stays clear, a solid
/// one becomes solid `tint`. The base artwork's own colour is irrelevant.
pub fn tint_icon(rgba: &[u8], tint: [u8; 3]) -> Vec<u8> {
    let mut out = rgba.to_vec();
    for px in out.chunks_mut(4) {
        if px.len() < 4 || px[3] == 0 {
            continue;
        }
        px[0] = tint[0];
        px[1] = tint[1];
        px[2] = tint[2];
    }
    out
}

/// The tray icon for `count` with its base logo tinted `tint`, the unread
/// badge drawn *after* tinting so its dot stays vivid red over any tint.
/// `rgba` is `width` x `height`.
pub fn tinted_tray_icon(
    rgba: &[u8],
    width: u32,
    height: u32,
    tint: [u8; 3],
    count: usize,
) -> Vec<u8> {
    crate::badge::tray_icon(&tint_icon(rgba, tint), width, height, count)
}

/// The real logo (`apps/desktop/assets/tray.png`, white shape) tinted
/// `tint`, with the unread dot for `count`. Shape comes from the artwork;
/// colour from `tint`.
pub fn tinted_logo(tint: [u8; 3], count: usize) -> Result<(Vec<u8>, u32, u32), String> {
    let (rgba, w, h) = logo_rgba(false)?;
    Ok((tinted_tray_icon(&rgba, w, h, tint, count), w, h))
}

/// What the system says about light vs dark panels (XDG desktop portal
/// `org.freedesktop.appearance.color-scheme`, GNOME `color-scheme`).
/// Values per the portal spec: 0 no preference, 1 prefer dark, 2 prefer light.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColorScheme {
    /// No preference, or no answer: the bar's own default (a dark bar on
    /// Waybar/Hyprland/GNOME/KDE); the icon stays light as it always was.
    #[default]
    NoPreference,
    /// Prefer dark panels: a light icon reads cleanly.
    PreferDark,
    /// Prefer light panels: a dark icon reads cleanly.
    PreferLight,
}

impl ColorScheme {
    /// The portal's numeric scheme (0 no preference, 1 dark, 2 light);
    /// anything else is no preference.
    pub fn from_u32(scheme: u32) -> Self {
        match scheme {
            1 => ColorScheme::PreferDark,
            2 => ColorScheme::PreferLight,
            _ => ColorScheme::NoPreference,
        }
    }

    /// The string form (`org.freedesktop.appearance.color-scheme` on GNOME:
    /// `prefer-dark`, `prefer-light`, `default`; KDE's `kdeglobals` words).
    pub fn from_str(scheme: &str) -> Self {
        let scheme = scheme.trim().trim_matches('"').to_ascii_lowercase();
        match scheme.as_str() {
            "prefer-dark" | "dark" | "prefers-dark" => ColorScheme::PreferDark,
            "prefer-light" | "light" | "prefers-light" => ColorScheme::PreferLight,
            _ => ColorScheme::NoPreference,
        }
    }

    /// Whether a light (foreground) icon is wanted on this panel.
    pub fn prefers_dark_panel(self) -> bool {
        !matches!(self, ColorScheme::PreferLight)
    }
}

/// Icon tint for a dark panel: light, readable.
pub const TINT_DARK_PANEL: [u8; 3] = [0xff, 0xff, 0xff];
/// Icon tint for a light panel: near-black, readable (`tray-dark.png`'s
/// colour, applied dynamically instead of a second artwork).
pub const TINT_LIGHT_PANEL: [u8; 3] = [0x1c, 0x1c, 0x1c];

/// The tint the icon is painted with for `scheme` (no accent anywhere).
pub fn tint_for_scheme(scheme: ColorScheme) -> [u8; 3] {
    if scheme.prefers_dark_panel() {
        TINT_DARK_PANEL
    } else {
        TINT_LIGHT_PANEL
    }
}

/// The tint actually used: an accent colour advertised by the system
/// (portal `org.freedesktop.appearance.accent-color`, Waybar palette,
/// app theme accent) wins when present; otherwise match dark/light panels.
pub fn tray_tint(scheme: ColorScheme, accent: Option<[u8; 3]>) -> [u8; 3] {
    accent.unwrap_or_else(|| tint_for_scheme(scheme))
}

/// `0xRRGGBB` to RGB.
#[allow(dead_code)]
pub fn rgb_of(colour: u32) -> [u8; 3] {
    [
        ((colour >> 16) & 0xff) as u8,
        ((colour >> 8) & 0xff) as u8,
        (colour & 0xff) as u8,
    ]
}

/// The app's own theme accent (`theme::accent`) as a tint: callers may
/// `tray_tint(scheme, app_accent().into())` to match the app palette.
#[allow(dead_code)]
pub fn app_accent() -> [u8; 3] {
    rgb_of(crate::theme::accent())
}

/// `#rgb`, `#rrggbb`, `#rrggbbaa`, `rgb(..)`, `rgba(..)`, plain names
/// (CSS subset) to RGB. `None` for anything unrecognised.
pub fn parse_css_color(text: &str) -> Option<[u8; 3]> {
    let text = text
        .trim()
        .trim_end_matches(';')
        .trim()
        .trim_matches('"')
        .trim_matches('\'');
    if text.is_empty() {
        return None;
    }
    if let Some(hex) = text.strip_prefix('#') {
        return parse_hex_color(hex);
    }
    let lower = text.to_ascii_lowercase();
    if let Some(inner) = lower
        .strip_prefix("rgba(")
        .or_else(|| lower.strip_prefix("rgb("))
        .and_then(|s| s.strip_suffix(')'))
    {
        let parts: Vec<&str> = inner.split([',', '/']).map(str::trim).collect();
        if parts.len() >= 3 {
            let channel = |s: &str| -> Option<u8> {
                if let Some(pct) = s.strip_suffix('%') {
                    let v: f32 = pct.trim().parse().ok()?;
                    Some((v.clamp(0.0, 100.0) * 255.0 / 100.0).round() as u8)
                } else {
                    let v: f32 = s.parse().ok()?;
                    Some(v.clamp(0.0, 255.0).round() as u8)
                }
            };
            return Some([channel(parts[0])?, channel(parts[1])?, channel(parts[2])?]);
        }
        return None;
    }
    named_color(&lower)
}

fn parse_hex_color(hex: &str) -> Option<[u8; 3]> {
    let nib = |c: u8| -> Option<u8> {
        match c {
            b'0'..=b'9' => Some(c - b'0'),
            b'a'..=b'f' => Some(c - b'a' + 10),
            b'A'..=b'F' => Some(c - b'A' + 10),
            _ => None,
        }
    };
    let bytes = hex.as_bytes();
    match bytes.len() {
        3 | 4 => {
            let r = nib(bytes[0])?;
            let g = nib(bytes[1])?;
            let b = nib(bytes[2])?;
            Some([r * 17, g * 17, b * 17])
        }
        6 | 8 => {
            let byte = |i: usize| -> Option<u8> { Some(nib(bytes[i])? << 4 | nib(bytes[i + 1])?) };
            Some([byte(0)?, byte(2)?, byte(4)?])
        }
        _ => None,
    }
}

/// Common CSS/Waybar colour names (the ones a bar palette realistically uses).
fn named_color(name: &str) -> Option<[u8; 3]> {
    Some(match name {
        "black" => [0, 0, 0],
        "white" => [255, 255, 255],
        "red" => [255, 0, 0],
        "green" => [0, 128, 0],
        "lime" => [0, 255, 0],
        "blue" => [0, 0, 255],
        "yellow" => [255, 255, 0],
        "orange" => [255, 165, 0],
        "purple" => [128, 0, 128],
        "pink" => [255, 192, 203],
        "gray" | "grey" => [128, 128, 128],
        "silver" => [192, 192, 192],
        "teal" => [0, 128, 128],
        "transparent" => return None,
        _ => return None,
    })
}

/// Waybar palette matching (issue #675): read the bar's own foreground
/// colour out of a Waybar `style.css`. `@define-color name value;` aliases
/// are honoured; the `window#waybar` block wins, then `*`, then `bar`.
/// Returns the colour the icon should be tinted with on that bar.
pub fn waybar_tint(css: &str) -> Option<[u8; 3]> {
    let css = strip_css_comments(css);
    // @define-color aliases, resolved one level deep.
    let mut defines: Vec<(String, String)> = Vec::new();
    for line in css.split([';', '}']) {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("@define-color") {
            let mut parts = rest.split_whitespace();
            if let (Some(name), Some(value)) = (parts.next(), parts.next()) {
                defines.push((name.to_string(), value.to_string()));
            }
        }
    }
    let resolve = |value: &str| -> Option<[u8; 3]> { resolve_css_value(&defines, value) };
    // Blocks, in priority order: `window#waybar`, then `*`, then `bar`.
    // `@define-color` directives sit between blocks; drop them first.
    let css = strip_define_color(&css);
    let blocks: Vec<(String, String)> = css
        .split('}')
        .filter_map(|chunk| {
            let (selector, body) = chunk.split_once('{')?;
            Some((selector.trim().to_string(), body.to_string()))
        })
        .collect();
    for wanted in ["window#waybar", "*", "bar"] {
        for (selector, body) in &blocks {
            if selector != wanted {
                continue;
            }
            for decl in body.split(';') {
                let Some((prop, value)) = decl.split_once(':') else {
                    continue;
                };
                if (prop.trim().eq_ignore_ascii_case("color") || prop.trim() == "--foreground")
                    && let Some(colour) = resolve(value.trim())
                {
                    return Some(colour);
                }
            }
        }
    }
    None
}

/// A CSS value to RGB: a colour token, or a `@define-color` alias.
fn resolve_css_value(defines: &[(String, String)], value: &str) -> Option<[u8; 3]> {
    let value = value.trim().trim_end_matches(';').trim();
    if let Some(name) = value.strip_prefix('@') {
        let name = name.trim();
        let target = defines
            .iter()
            .find(|(n, _)| n == name)?
            .1
            .trim_end_matches(';')
            .trim();
        return parse_css_color(target);
    }
    parse_css_color(value)
}

/// Remove `@define-color name value;` directives (collected beforehand).
fn strip_define_color(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(start) = rest.find("@define-color") {
        out.push_str(&rest[..start]);
        match rest[start..].find(';') {
            Some(end) => rest = &rest[start + end + 1..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

fn strip_css_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        match rest[start + 2..].find("*/") {
            Some(end) => rest = &rest[start + 2 + end + 2..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

/// The count the tray icon carries, kept for the theme refresh and for an
/// icon made later.
static BADGE: AtomicUsize = AtomicUsize::new(0);

fn badge_now() -> usize {
    BADGE.load(Ordering::Relaxed)
}

/// Put the unread dot for `count` on the tray icon (none at 0). Main thread.
pub fn show_badge(count: usize) {
    BADGE.store(count, Ordering::Relaxed);
    #[cfg(target_os = "linux")]
    linux::show_badge(count);
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    native::show_badge(count);
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
    let _ = count;
}

/// Linux panel theme reading (XDG desktop portal + Waybar), used by
/// [`current_tray_tint`]. Kept off the pure tinting above so tests need no
/// session bus.
#[cfg(target_os = "linux")]
mod linux_theme {
    use super::ColorScheme;

    /// The portal's settings object on the session bus.
    const PORTAL_BUS: &str = "org.freedesktop.portal.Desktop";
    const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
    const PORTAL_SETTINGS: &str = "org.freedesktop.portal.Settings";
    /// XDG `org.freedesktop.appearance` namespace keys.
    const APPEARANCE_NS: &str = "org.freedesktop.appearance";
    /// GNOME fallback namespace (the portal usually bridges it).
    const GNOME_NS: &str = "org.gnome.desktop.interface";

    /// One portal setting as a raw variant, `None` without a portal.
    fn portal_setting(namespace: &str, key: &str) -> Option<zbus::zvariant::OwnedValue> {
        let connection = zbus::blocking::Connection::session().ok()?;
        let proxy =
            zbus::blocking::Proxy::new(&connection, PORTAL_BUS, PORTAL_PATH, PORTAL_SETTINGS)
                .ok()?;
        // Portals 1.15+ `ReadOne`; older ones expose `Read`.
        if let Ok(value) =
            proxy.call::<_, _, zbus::zvariant::OwnedValue>("ReadOne", &(namespace, key))
        {
            return Some(value);
        }
        proxy
            .call::<_, _, zbus::zvariant::OwnedValue>("Read", &(namespace, key))
            .ok()
    }

    /// `org.freedesktop.appearance.color-scheme` (0 no preference, 1 dark,
    /// 2 light), GNOME `color-scheme` fallback, no preference without either.
    pub fn system_color_scheme() -> ColorScheme {
        if let Some(value) = portal_setting(APPEARANCE_NS, "color-scheme")
            && let Some(scheme) = scheme_of_value(&value)
        {
            return scheme;
        }
        if let Some(value) = portal_setting(GNOME_NS, "color-scheme")
            && let Some(scheme) = scheme_of_value(&value)
        {
            return scheme;
        }
        ColorScheme::NoPreference
    }

    /// `org.freedesktop.appearance.accent-color` as RGB, when advertised.
    pub fn system_accent_color() -> Option<[u8; 3]> {
        let value = portal_setting(APPEARANCE_NS, "accent-color")?;
        accent_of_value(&value)
    }

    fn scheme_of_value(value: &zbus::zvariant::Value) -> Option<ColorScheme> {
        use zbus::zvariant::Value;
        match value {
            Value::U32(n) => Some(ColorScheme::from_u32(*n)),
            Value::I32(n) if *n >= 0 => Some(ColorScheme::from_u32(*n as u32)),
            Value::Str(s) => Some(ColorScheme::from_str(s)),
            Value::Value(inner) => scheme_of_value(inner),
            _ => None,
        }
    }

    /// `(ddd)` accent triple, channels 0..1, to RGB.
    fn accent_of_value(value: &zbus::zvariant::Value) -> Option<[u8; 3]> {
        use zbus::zvariant::Value;
        match value {
            Value::Structure(s) => {
                let fields = s.fields();
                let f = |i: usize| match fields.get(i) {
                    Some(Value::F64(v)) => Some(*v),
                    _ => None,
                };
                Some(triple_to_rgb(f(0)?, f(1)?, f(2)?))
            }
            Value::Value(inner) => accent_of_value(inner),
            _ => None,
        }
    }

    fn triple_to_rgb(r: f64, g: f64, b: f64) -> [u8; 3] {
        let chan = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        [chan(r), chan(g), chan(b)]
    }

    /// Waybar palette matching: the bar's foreground colour from its
    /// `style.css`, so the icon tints to match Waybar cleanly. Checks
    /// `$XDG_CONFIG_HOME/waybar`, `~/.config/waybar`, `/etc/xdg/waybar`.
    pub fn waybar_foreground() -> Option<[u8; 3]> {
        for dir in waybar_config_dirs() {
            for name in ["style.css", "style"] {
                if let Ok(css) = std::fs::read_to_string(dir.join(name))
                    && let Some(tint) = super::waybar_tint(&css)
                {
                    return Some(tint);
                }
            }
        }
        None
    }

    fn waybar_config_dirs() -> Vec<std::path::PathBuf> {
        let mut dirs = Vec::new();
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME").filter(|s| !s.is_empty()) {
            dirs.push(std::path::PathBuf::from(xdg).join("waybar"));
        }
        if let Some(home) = std::env::var_os("HOME").filter(|s| !s.is_empty()) {
            dirs.push(
                std::path::PathBuf::from(home)
                    .join(".config")
                    .join("waybar"),
            );
        }
        dirs.push(std::path::PathBuf::from("/etc/xdg/waybar"));
        dirs
    }
}

/// Linux: the colour the tray icon is tinted with right now, re-read live
/// from the system so it tracks the panel theme. Waybar palette matching
/// wins, then a portal accent, then dark/light panel matching.
/// Linux: the system's panel colour scheme (XDG portal
/// `org.freedesktop.appearance.color-scheme`, GNOME fallback, no preference
/// without a portal).
#[cfg(target_os = "linux")]
pub use linux_theme::system_color_scheme;

/// Linux: an accent colour advertised by the system (portal
/// `org.freedesktop.appearance.accent-color`), if any.
#[cfg(target_os = "linux")]
pub use linux_theme::system_accent_color;

/// Linux: the Waybar bar's own foreground colour from its `style.css`, if
/// readable (Waybar palette matching).
#[cfg(target_os = "linux")]
pub use linux_theme::waybar_foreground;

#[cfg(target_os = "linux")]
pub fn current_tray_tint() -> [u8; 3] {
    let scheme = system_color_scheme();
    let accent = waybar_foreground().or_else(system_accent_color);
    tray_tint(scheme, accent)
}

#[cfg(target_os = "linux")]
mod linux {
    use ksni::blocking::{Handle, TrayMethods};
    use std::sync::OnceLock;

    use super::{Handler, TrayAction, badge_now};

    static HANDLE: OnceLock<Handle<MorpheusTray>> = OnceLock::new();

    /// StatusNotifierItem wants ARGB in network byte order.
    fn pixmap(count: usize) -> Vec<ksni::Icon> {
        pixmap_tinted(super::current_tray_tint(), count)
    }

    /// `pixmap` with an explicit tint (the base logo is white; colour is
    /// dynamic). Used by the theme-change watcher.
    fn pixmap_tinted(tint: [u8; 3], count: usize) -> Vec<ksni::Icon> {
        match super::tinted_logo(tint, count) {
            Ok((rgba, width, height)) => vec![ksni::Icon {
                width: width as i32,
                height: height as i32,
                data: rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .flat_map(|p| [p[3], p[0], p[1], p[2]])
                    .collect(),
            }],
            Err(err) => {
                eprintln!("morpheus-desktop: tray icon image failed, using none: {err}");
                Vec::new()
            }
        }
    }

    pub fn show_badge(count: usize) {
        if let Some(handle) = HANDLE.get() {
            let icon = pixmap(count);
            let _ = handle.update(move |tray| tray.icon = icon);
        }
    }

    struct MorpheusTray {
        handler: Handler,
        icon: Vec<ksni::Icon>,
    }

    impl ksni::Tray for MorpheusTray {
        fn id(&self) -> String {
            "morpheus".into()
        }

        fn title(&self) -> String {
            "Morpheus".into()
        }

        fn icon_pixmap(&self) -> Vec<ksni::Icon> {
            self.icon.clone()
        }

        fn tool_tip(&self) -> ksni::ToolTip {
            ksni::ToolTip {
                title: "Morpheus".into(),
                ..Default::default()
            }
        }

        /// Left click.
        fn activate(&mut self, _x: i32, _y: i32) {
            (self.handler)(TrayAction::Open);
        }

        fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
            let mut items = Vec::new();
            for action in TrayAction::MENU {
                if action == TrayAction::Quit {
                    items.push(ksni::MenuItem::Separator);
                }
                items.push(
                    ksni::menu::StandardItem {
                        label: action.label().into(),
                        activate: Box::new(move |tray: &mut Self| (tray.handler)(action)),
                        ..Default::default()
                    }
                    .into(),
                );
            }
            items
        }
    }

    /// Register with the desktop's tray host; `false` without one (no
    /// StatusNotifierWatcher on the session bus).
    pub fn install(handler: Handler) -> bool {
        let icon = pixmap(badge_now());
        match (MorpheusTray { handler, icon }).spawn() {
            // The service stops when its last handle goes; keep it for good.
            Ok(handle) => {
                let _ = HANDLE.set(handle);
                watch_theme();
                true
            }
            Err(err) => {
                eprintln!("morpheus-desktop: no tray icon: {err}");
                false
            }
        }
    }

    /// Follow panel-theme changes live (Wayland has no push to us, so a
    /// cheap re-read): when the system colour scheme, accent or Waybar
    /// palette changes, re-tint the icon. Unread badge kept. Polls every 3s
    /// like the Windows taskbar watcher. Failures are silent (no portal).
    fn watch_theme() {
        std::thread::spawn(move || {
            let mut shown = super::current_tray_tint();
            loop {
                std::thread::sleep(std::time::Duration::from_secs(3));
                let tint = super::current_tray_tint();
                if tint == shown {
                    continue;
                }
                shown = tint;
                if let Some(handle) = HANDLE.get() {
                    let icon = pixmap_tinted(tint, badge_now());
                    let _ = handle.update(move |tray| tray.icon = icon);
                }
            }
        });
    }
}

/// Windows (the notification area) and macOS (the menu bar), through the
/// `tray-icon` crate. It needs an event loop on the thread that creates the
/// icon: GPUI's main thread has one (the Win32 message pump, or the
/// NSApplication run loop), so it is created from inside `Application::run`,
/// where the loop is already going (macOS wants that), and its events come
/// back on that thread through handlers, not a polled channel.
#[cfg(any(target_os = "windows", target_os = "macos"))]
mod native {
    use tray_icon::{
        Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
        menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
    };

    use std::cell::RefCell;

    use super::{Handler, TrayAction, badge_now, badged_logo, dark_icon_wanted};

    thread_local! {
        /// The icon and whether it is the dark one: kept (dropping removes the
        /// icon) on the main thread, where it was made and where it is changed.
        static ICON: RefCell<Option<(TrayIcon, bool)>> = const { RefCell::new(None) };
    }

    /// Whether the taskbar is light (Windows; the menu bar on macOS adapts to
    /// the template on its own).
    pub(super) fn taskbar_is_light() -> bool {
        #[cfg(target_os = "windows")]
        {
            let value = windows_registry::CURRENT_USER
                .open(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
                .and_then(|key| key.get_u32("SystemUsesLightTheme"))
                .ok();
            dark_icon_wanted(value)
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = dark_icon_wanted;
            false
        }
    }

    /// Show the icon that fits the taskbar now; called every few seconds on
    /// Windows (the theme can change while running: WM_SETTINGCHANGE reaches
    /// the window GPUI owns, not this crate, so it is polled instead).
    pub fn refresh_theme() {
        let dark = taskbar_is_light();
        ICON.with_borrow_mut(|slot| {
            if let Some((icon, shown_dark)) = slot
                && *shown_dark != dark
                && let Ok((rgba, w, h)) = badged_logo(dark, badge_now())
                && let Ok(new) = Icon::from_rgba(rgba, w, h)
                && icon.set_icon(Some(new)).is_ok()
            {
                *shown_dark = dark;
            }
        });
    }

    /// The icon with the unread dot for `count`. On macOS the plain logo is a
    /// template (tinted for the menu bar); a red dot would lose its colour as
    /// one, so a badged icon is a plain picture.
    pub fn show_badge(count: usize) {
        ICON.with_borrow_mut(|slot| {
            if let Some((icon, dark)) = slot
                && let Ok((rgba, w, h)) = badged_logo(*dark, count)
                && let Ok(new) = Icon::from_rgba(rgba, w, h)
                && icon.set_icon(Some(new)).is_ok()
            {
                #[cfg(target_os = "macos")]
                icon.set_icon_as_template(count == 0);
            }
        });
    }

    /// The menu item id of an action: its place in the menu order.
    fn id_of(action: TrayAction) -> String {
        TrayAction::MENU
            .iter()
            .position(|a| *a == action)
            .map_or_else(String::new, |i| i.to_string())
    }

    fn action_of(id: &str) -> Option<TrayAction> {
        TrayAction::MENU.get(id.parse::<usize>().ok()?).copied()
    }

    /// Whether this click on the icon opens the window: the left button,
    /// released (the right one opens the menu on its own).
    pub(super) fn is_open_click(event: &TrayIconEvent) -> bool {
        matches!(
            event,
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            }
        )
    }

    /// Must run on the main thread with the event loop going. `false` if the
    /// system would not give an icon.
    pub fn install(handler: Handler) -> bool {
        let menu = Menu::new();
        for action in TrayAction::MENU {
            if action == TrayAction::Quit {
                let _ = menu.append(&PredefinedMenuItem::separator());
            }
            let item = MenuItem::with_id(id_of(action), action.label(), true, None);
            if let Err(err) = menu.append(&item) {
                eprintln!("morpheus-desktop: tray menu failed: {err}");
                return false;
            }
        }
        let mut builder = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            // Left click opens Morpheus (as Discord's does), right click the menu.
            .with_menu_on_left_click(false)
            .with_tooltip("Morpheus");
        let dark = taskbar_is_light();
        match badged_logo(dark, badge_now())
            .and_then(|(rgba, w, h)| Icon::from_rgba(rgba, w, h).map_err(|e| e.to_string()))
        {
            // macOS tints a template (the white logo's shape) for a light or dark menu bar.
            Ok(icon) => builder = builder.with_icon(icon).with_icon_as_template(true),
            Err(err) => eprintln!("morpheus-desktop: tray icon image failed, using none: {err}"),
        }
        let open = handler.clone();
        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
            if is_open_click(&event) {
                open(TrayAction::Open);
            }
        }));
        MenuEvent::set_event_handler(Some(move |event: tray_icon::menu::MenuEvent| {
            if let Some(action) = action_of(&event.id().0) {
                handler(action);
            }
        }));
        match builder.build() {
            // Dropping the icon removes it: it stays for the life of the app.
            Ok(icon) => {
                ICON.with_borrow_mut(|slot| *slot = Some((icon, dark)));
                true
            }
            Err(err) => {
                eprintln!("morpheus-desktop: no tray icon: {err}");
                false
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn menu_ids_map_back_to_their_actions() {
            for action in TrayAction::MENU {
                assert_eq!(action_of(&id_of(action)), Some(action));
            }
            assert_eq!(action_of("9"), None);
            assert_eq!(action_of("x"), None);
        }
    }
}

/// Put up the tray icon, if this run wants one. Without a tray host the
/// window's close button ends the app instead of hiding it for good.
pub fn install(handler: Handler) {
    KEEP_RUNNING.store(
        crate::view_model::settings::load_keep_running(&crate::data_dir()),
        Ordering::Relaxed,
    );
    if !wanted() {
        // A test run closes the window to see what keeps running.
        HIDES_ON_CLOSE.store(
            std::env::var_os("MORPHEUS_E2E_PORT").is_some(),
            Ordering::Relaxed,
        );
        return;
    }
    #[cfg(target_os = "linux")]
    {
        let up = linux::install(handler);
        HIDES_ON_CLOSE.store(
            up || std::env::var_os("MORPHEUS_E2E_PORT").is_some(),
            Ordering::Relaxed,
        );
    }
    // Windows and macOS: the icon is made by `install_native` once the event
    // loop runs; until then it is expected to work.
    #[cfg(not(target_os = "linux"))]
    {
        let _ = handler;
        HIDES_ON_CLOSE.store(true, Ordering::Relaxed);
    }
}

/// Windows and macOS: create the icon, from inside `Application::run` (on the
/// main thread, with the event loop going). Without one the close button ends
/// the app again. Elsewhere does nothing.
pub fn install_native(handler: Handler, cx: &mut gpui::App) {
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    if wanted() {
        if native::install(handler) {
            // Windows: follow the taskbar between light and dark.
            #[cfg(target_os = "windows")]
            cx.spawn(async move |cx| {
                loop {
                    cx.background_executor()
                        .timer(std::time::Duration::from_secs(3))
                        .await;
                    native::refresh_theme();
                    cx.update(crate::badge::tick).ok();
                }
            })
            .detach();
        } else {
            HIDES_ON_CLOSE.store(
                std::env::var_os("MORPHEUS_E2E_PORT").is_some(),
                Ordering::Relaxed,
            );
        }
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let _ = handler;
    let _ = cx;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_light_taskbar_gets_the_dark_icon() {
        assert!(dark_icon_wanted(Some(1)));
        assert!(!dark_icon_wanted(Some(0)));
        // Older Windows has no such value: the taskbar is dark.
        assert!(!dark_icon_wanted(None));
    }

    #[test]
    fn both_icons_decode_and_the_dark_one_is_the_same_shape() {
        let (white, w, h) = logo_rgba(false).unwrap();
        let (dark, dw, dh) = logo_rgba(true).unwrap();
        assert_eq!((w, h), (dw, dh));
        for (a, b) in white.chunks(4).zip(dark.chunks(4)) {
            assert_eq!(a[3], b[3], "alpha (the shape) is shared");
            if a[3] > 0 {
                assert!(a[0] > 200, "the white logo is light");
                assert!(b[0] < 60, "the dark logo is dark");
            }
        }
    }

    /// A 8x8 stand-in logo: opaque white square inset in transparency.
    fn tint_base() -> Vec<u8> {
        let mut rgba = vec![0u8; 8 * 8 * 4];
        for y in 2..6 {
            for x in 2..6 {
                let at = (y * 8 + x) * 4;
                rgba[at..at + 4].copy_from_slice(&[255, 255, 255, 255]);
            }
        }
        rgba
    }

    /// Mandatory (issue #675): dynamic tinting of the tray icon. Red first,
    /// then green: every opaque pixel is recoloured, alpha shape is kept,
    /// transparent pixels stay clear, and re-tinting recolours again.
    #[test]
    fn dynamic_tinting_recolours_the_tray_icon_red_then_green() {
        let base = tint_base();

        // Red first...
        let red = tinted_tray_icon(&base, 8, 8, [255, 0, 0], 0);
        for px in red.chunks(4) {
            if px[3] == 0 {
                continue;
            }
            assert_eq!(&px[..3], &[255, 0, 0], "opaque pixel tinted red");
        }
        assert!(red.chunks(4).any(|p| p[3] == 0), "shape: clear stays clear");
        assert!(
            red.chunks(4).any(|p| p[3] == 255),
            "shape: solid stays solid"
        );
        assert_ne!(red, base);

        // ...then green.
        let green = tinted_tray_icon(&base, 8, 8, [0, 200, 0], 0);
        for px in green.chunks(4) {
            if px[3] == 0 {
                continue;
            }
            assert_eq!(&px[..3], &[0, 200, 0], "opaque pixel tinted green");
        }
        assert_ne!(green, red, "a different tint is a different icon");
        assert_ne!(green, base);
    }

    /// Tinting must not swallow the unread badge: the red dot stays vivid
    /// over a red- or green-tinted base.
    #[test]
    fn tinted_tray_icon_keeps_the_badge_vivid_red() {
        let base = tint_base();
        let is_badge_red = |px: &[u8]| px[3] == 255 && px[0] > 200 && px[1] < 90 && px[2] < 90;
        for tint in [
            [255, 0, 0],
            [0, 200, 0],
            [255, 255, 255],
            [0x1c, 0x1c, 0x1c],
        ] {
            let icon = tinted_tray_icon(&base, 8, 8, tint, 3);
            assert!(
                icon.chunks(4).any(|p| is_badge_red(p)),
                "badge dot stays vivid red over tint {tint:?}"
            );
        }
    }

    #[test]
    fn color_scheme_reads_the_freedesktop_values() {
        // XDG `org.freedesktop.appearance.color-scheme`: 0, 1, 2.
        assert_eq!(ColorScheme::from_u32(0), ColorScheme::NoPreference);
        assert_eq!(ColorScheme::from_u32(1), ColorScheme::PreferDark);
        assert_eq!(ColorScheme::from_u32(2), ColorScheme::PreferLight);
        assert_eq!(ColorScheme::from_u32(99), ColorScheme::NoPreference);
        // GNOME `color-scheme` string form.
        assert_eq!(
            ColorScheme::from_str("prefer-dark"),
            ColorScheme::PreferDark
        );
        assert_eq!(
            ColorScheme::from_str("prefer-light"),
            ColorScheme::PreferLight
        );
        assert_eq!(ColorScheme::from_str("default"), ColorScheme::NoPreference);
        assert_eq!(
            ColorScheme::from_str("prefer-dark "),
            ColorScheme::PreferDark
        );
    }

    #[test]
    fn a_dark_panel_gets_a_light_icon_a_light_panel_a_dark_one() {
        assert_eq!(tint_for_scheme(ColorScheme::PreferDark), TINT_DARK_PANEL);
        assert_eq!(tint_for_scheme(ColorScheme::PreferLight), TINT_LIGHT_PANEL);
        // No preference keeps the historical white icon on a dark bar.
        assert_eq!(tint_for_scheme(ColorScheme::NoPreference), TINT_DARK_PANEL);
        // A dark icon is not just black-on-white inverted noise.
        assert!(TINT_LIGHT_PANEL.iter().all(|c| *c < 0x40));
    }

    #[test]
    fn an_advertised_accent_wins_over_scheme_matching() {
        let accent = [0x35, 0x84, 0xe4];
        assert_eq!(tray_tint(ColorScheme::PreferDark, Some(accent)), accent);
        assert_eq!(tray_tint(ColorScheme::PreferLight, Some(accent)), accent);
        assert_eq!(tray_tint(ColorScheme::PreferDark, None), TINT_DARK_PANEL);
    }

    #[test]
    fn rgb_splits_a_packed_colour() {
        assert_eq!(rgb_of(0x3584e4), [0x35, 0x84, 0xe4]);
        assert_eq!(rgb_of(0x000000), [0, 0, 0]);
        assert_eq!(rgb_of(0xffffff), [255, 255, 255]);
        // App accent can feed tray_tint.
        assert_eq!(
            tray_tint(ColorScheme::PreferDark, Some(rgb_of(0x3584e4))),
            [0x35, 0x84, 0xe4]
        );
    }

    #[test]
    fn css_colours_parse_the_way_waybar_writes_them() {
        assert_eq!(parse_css_color("#cdd6f4"), Some([0xcd, 0xd6, 0xf4]));
        assert_eq!(parse_css_color("#cd6"), Some([0xcc, 0xdd, 0x66]));
        assert_eq!(parse_css_color("#cdd6f4ff"), Some([0xcd, 0xd6, 0xf4]));
        assert_eq!(parse_css_color("rgb(205, 214, 244)"), Some([205, 214, 244]));
        assert_eq!(
            parse_css_color("rgba(205, 214, 244, 0.5)"),
            Some([205, 214, 244])
        );
        assert_eq!(parse_css_color("white"), Some([255, 255, 255]));
        assert_eq!(parse_css_color("nonsense"), None);
        assert_eq!(parse_css_color(""), None);
    }

    #[test]
    fn waybar_palette_tints_from_style_css() {
        let css = r#"
            /* Catppuccin Mocha */
            @define-color base #1e1e2e;
            @define-color text #cdd6f4;
            window#waybar {
                background-color: @base;
                color: @text;
            }
            #workspaces button { color: #ff0000; }
        "#;
        // The bar's own foreground wins, not inner widgets; alias resolved.
        assert_eq!(waybar_tint(css), Some([0xcd, 0xd6, 0xf4]));
        // Plain `*`/`bar`, direct colours, no aliases.
        assert_eq!(
            waybar_tint("window#waybar { color: #a6e3a1; }"),
            Some([0xa6, 0xe3, 0xa1])
        );
        assert_eq!(waybar_tint("* { color: #ffffff; }"), Some([255, 255, 255]));
        // Background-only bar: no foreground, no tint.
        assert_eq!(waybar_tint("window#waybar { background: #000; }"), None);
        assert_eq!(waybar_tint(""), None);
    }
}
