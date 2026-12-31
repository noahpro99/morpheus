//! The settings window (`crates/ui/src/components/settings.rs`), with the
//! pages the locked-messages flow needs: My Account, and Security & Privacy
//! (encryption status, the recovery key form, Secure Backup, verifying with
//! another device, the device list). Its logic is in `view_model::keys` and
//! `view_model::verification`; this draws it and runs the core calls.
//!
//! One `SettingsView` lives as long as the shell, shown or not, so a
//! verification started here keeps running (and is still there) after the
//! window closes and opens again.

use crate::view_model::i18n::t;
use crate::view_model::i18n::ts;
use std::time::Duration;

use gpui::{
    Context, ElementId, Entity, EventEmitter, FocusHandle, FontWeight, IntoElement, MouseButton,
    Render, ScrollHandle, SharedString, Stateful, Subscription, Window, canvas, div, fill,
    prelude::*, px, relative, rgb, rgba,
};
use morpheus_core::{
    Device, EncryptionStatus, NotifyMode, QrImage, Session, VerificationActions,
    VerificationHandle, VerificationStep,
};

mod activity;
mod bridges;
pub(crate) mod colour_field;
pub(crate) mod pages;
mod ptt;
mod toggle_row;
mod video;

pub(super) use toggle_row::{toggle_row, toggle_row_ext, toggle_row_with_tip};

use crate::tab::Tabbable as _;
use crate::{
    call_ui::VideoFrame,
    e2e::E2eExt as _,
    icons::icon,
    input::{Changed, Submit, TextInput},
    theme,
    tooltip::TipExt as _,
    view_model::{
        keys::{
            self, RecoveryForm, RecoveryOffer, SecurityAction, SettingsFocus,
            recovery_key_ready, recovery_offer, security_actions, status_lines,
        },
        settings::{
            Autostart, NotificationContent, SettingEntry, SettingsPage, Theme, find_settings,
            message_sounds_enabled, notification_content, notifications_enabled, read_autostart,
        },
        verification::{self, Action, Kind, Tone, VERIFIED_NOTE_SECS},
    },
};

/// This device's keys may have changed (a recovery or a verification
/// finished): the shell reads them again at once.
pub struct KeysChanged;

/// The side padding of a settings section. The toggle rows' hover fill is
/// concentric with the card around them (#797), which needs this.
pub(super) const SECTION_PAD: f32 = 20.0;

impl EventEmitter<KeysChanged> for SettingsView {}

/// A theme was picked: the shell keeps it in the account's prefs.
pub struct ThemeChosen(pub Theme);

impl EventEmitter<ThemeChosen> for SettingsView {}

/// Frosted glass was switched or its strength changed: the shell applies and keeps it.
pub struct GlassChosen(pub crate::view_model::glass::Glass);

impl EventEmitter<GlassChosen> for SettingsView {}

/// A theme code was previewed and Apply was pressed: the shell applies and keeps it.
pub struct ThemeImported(pub crate::view_model::theme_share::SharedTheme);

impl EventEmitter<ThemeImported> for SettingsView {}

/// A custom theme colour (0xRRGGBB) was chosen: the shell applies and keeps it.
pub struct CustomColourChosen(pub u32);

impl EventEmitter<CustomColourChosen> for SettingsView {}

/// A custom colour is being dragged to: the shell shows it now and keeps it on release
/// (as [`CustomColourChosen`]).
pub struct CustomColourLive(pub u32);

impl EventEmitter<CustomColourLive> for SettingsView {}

/// A look from the theme history was clicked: the shell applies it.
pub struct HistoryRestore(pub crate::view_model::theme_history::Look);

impl EventEmitter<HistoryRestore> for SettingsView {}

/// The Share theme button put the theme code on the clipboard: the shell says so in a toast.
pub struct ThemeCodeCopied;

impl EventEmitter<ThemeCodeCopied> for SettingsView {}

/// A streamer mode choice was kept: the shell draws again.
pub struct StreamerChanged;

impl EventEmitter<StreamerChanged> for SettingsView {}

/// A call device was picked on the Voice & Video page (kept already): the
/// shell makes a call going now switch over.
pub struct DevicesChosen(pub crate::view_model::menu::DeviceKind);

impl EventEmitter<DevicesChosen> for SettingsView {}

/// Push to talk (#804): the mode or delay was changed on the Voice page (kept
/// already); the shell reads it again.
pub struct PttChanged;

impl EventEmitter<PttChanged> for SettingsView {}

/// The signed-in user's name or picture was changed on the Edit Profile page: the
/// shell reads it again and redraws what shows it.
pub struct OwnProfileChanged;

impl EventEmitter<OwnProfileChanged> for SettingsView {}

pub struct InputVolumeChanged(pub f32);

impl EventEmitter<InputVolumeChanged> for SettingsView {}

pub struct OutputVolumeChanged(pub f32);

impl EventEmitter<OutputVolumeChanged> for SettingsView {}

/// A noise suppression mode was picked on the Voice & Video page.
pub struct NoiseChosen(pub morpheus_call::NoiseSuppression);

impl EventEmitter<NoiseChosen> for SettingsView {}

/// A noise suppression model was picked on the Voice & Video page.
pub struct NoiseModelChosen(pub morpheus_call::NoiseModel);

impl EventEmitter<NoiseModelChosen> for SettingsView {}

/// The "What's new" button in Help was clicked: the shell opens the What's New modal.
pub struct WhatsNewRequested;

impl EventEmitter<WhatsNewRequested> for SettingsView {}

/// A link was clicked on a settings page (#795).
pub struct LinkClicked(pub String);

impl EventEmitter<LinkClicked> for SettingsView {}

/// The Voice & Video page's Mic Test was started (true) or stopped; it
/// also stops when the settings close.
pub struct MicTest(pub bool);

impl EventEmitter<MicTest> for SettingsView {}

/// The devices the Voice & Video page lists: (id, name).
pub struct VoiceLists {
    pub microphones: Vec<(String, String)>,
    pub speakers: Vec<(String, String)>,
    pub cameras: Vec<(String, String)>,
}

/// A verification flow as the window shows it: the core's steps, mirrored
/// as they come, and the actions that drive it.
pub struct Flow {
    actions: VerificationActions,
    step: VerificationStep,
    incoming: bool,
}

/// How often and how many times the status is read again while this device is not verified.
const STATUS_REREAD_SECS: u64 = 2;
const STATUS_REREADS: u32 = 15;

pub struct SettingsView {
    session: Option<Session>,
    /// The Diagnostics section redraws itself every second while shown.
    diag_timer: bool,
    /// "Show debug info" is open (kept while the dialog is open).
    diag_open: bool,
    open: bool,
    /// The first-run setup (#934) step on screen, if any. Its steps and the device's "seen" mark are
    /// `view_model::onboarding`'s, shared with the phone; each step draws the Settings rows.
    onboarding_step: Option<morpheus_view_model::onboarding::Step>,
    onboarding_scroll: ScrollHandle,
    page: SettingsPage,
    status: Option<Result<EncryptionStatus, String>>,
    /// Whether the friends, nicknames and notes are sealed, and what the buttons said.
    private_state: Option<morpheus_core::PrivateDataState>,
    /// Times the status was read again because this device was not verified yet.
    status_rereads: u32,
    devices: Option<Result<Vec<Device>, String>>,
    form: RecoveryForm,
    /// A new recovery key is asked about first (the old one stops working).
    confirming: bool,
    /// "Identity reset" is asked about first, in plain words (#837).
    resetting_identity: bool,
    password_input: Entity<TextInput>,
    key_input: Entity<TextInput>,
    flow: Option<Entity<Flow>>,
    flow_watch: Option<Subscription>,
    /// The note after a finished flow has been scheduled to go.
    done_handled: bool,
    focus: FocusHandle,
    pub(crate) scroll: ScrollHandle,
    /// The search results' list, when it has more rows than fit.
    results_scroll: ScrollHandle,
    pages_scroll: ScrollHandle,
    /// Take the keyboard (and the recovery key field, when asked) at the
    /// next frame, once the elements exist.
    take_focus: bool,
    focus_key: bool,
    /// Opened from the Secure Backup offer: set it up once the status is in.
    set_up_when_ready: bool,
    /// The search field, and the setting a search opened (flashing).
    search: Entity<TextInput>,
    highlight: Option<&'static str>,
    /// The result Enter opens: the first as you type, moved by Up/Down and by
    /// hovering a row (#830).
    result_cursor: usize,
    /// A setting the search opened is shown next: scroll its section into
    /// view (#800), and how many frames that has been trying.
    scroll_to_highlight: bool,
    scroll_attempts: u8,
    /// The page last drawn, and the page whose content is easing in (#1029): not the first page drawn when Settings opens.
    shown_page: Option<SettingsPage>,
    fading_page: Option<SettingsPage>,
    /// The page just left, drawn once more under the new one while it fades out (#1029): which, when it was left, a number for its animation.
    leaving_page: Option<(SettingsPage, Option<std::time::Instant>, u64)>,
    /// The defaults for direct messages (0) and group rooms (1), as the
    /// server has them, and what saving them said.
    notify_defaults: [Option<NotifyMode>; 2],
    notify_notes: [Option<Result<&'static str, String>>; 2],
    /// This device's notification settings, and the autostart entry.
    on_here: bool,
    sounds_here: bool,
    content: NotificationContent,
    autostart: Option<Autostart>,
    startup_note: Option<String>,
    /// The theme in the account's prefs (the shell tells us).
    pub theme: Theme,
    /// The custom colour in use, and the box it is typed in.
    pub custom: Option<u32>,
    /// The frosted-glass setting in the account's prefs (the shell tells us).
    pub glass: crate::view_model::glass::Glass,
    /// The looks used lately, as shown (the shell tells us).
    pub history: crate::view_model::theme_history::ThemeHistory,
    /// The custom colour as hue, saturation and value: kept apart so a grey keeps its hue
    /// while the sliders move.
    hsv: (f32, f32, f32),
    /// A slider is being dragged (the colour is shown, not yet kept).
    hsv_dragging: bool,
    colour_input: Entity<TextInput>,
    /// The colour picker's popover is open (#315), its focus (so Escape reaches it), the focus
    /// still to be given, and where the outside click that closed it was released (the button's own click
    /// follows that click and must not reopen it).
    colour_open: bool,
    colour_focus: FocusHandle,
    /// The colour wheel's own focus, so the arrow keys reach it (#923), and where it was
    /// laid out last frame, so a drag's place is read from its middle.
    wheel_focus: FocusHandle,
    wheel_bounds: std::rc::Rc<std::cell::Cell<gpui::Bounds<gpui::Pixels>>>,
    colour_focus_pending: bool,
    colour_closed_at: Option<gpui::Point<gpui::Pixels>>,
    colour_pressed_outside: std::rc::Rc<std::cell::Cell<bool>>,
    /// Appearance > Share: where a theme code is pasted, what it reads as (None until
    /// something is typed), and the note after saving or a failed file.
    import_input: Entity<TextInput>,
    pub import: Option<
        Result<
            crate::view_model::theme_share::SharedTheme,
            crate::view_model::theme_share::ThemeCodeError,
        >,
    >,
    share_note: Option<String>,
    /// The language chosen on this device (System by default).
    lang: crate::view_model::i18n::Choice,
    /// Locked chats > Custom: the typed number, its unit, whether the Custom choice is open
    /// and what is wrong with the time typed.
    lock_custom_input: Entity<TextInput>,
    lock_unit: crate::view_model::locks::TimeUnit,
    pub(crate) lock_custom_open: bool,
    lock_custom_error: Option<String>,
    data_dir: std::path::PathBuf,
    /// The devices to pick from (None while looking), what is chosen, and
    /// which list is open.
    voice: Option<VoiceLists>,
    voice_prefs: crate::view_model::calls::DevicePrefs,
    /// Voice & Video → Screen Share: Discord left out of shared sound.
    leave_out_discord: bool,
    picker_open: Option<&'static str>,
    /// Whether the devices section in Security is collapsed.
    pub(crate) devices_collapsed: bool,
    /// Whether locked chats dropdown opens upward.
    pub(crate) locked_chats_upward: bool,
    /// Whether the noise suppression page's Advanced section is open.
    noise_advanced: bool,
    /// The toggle row the pointer is over (its switch id), and each row's one
    /// keyboard focus stop (#797).
    toggle_hovered: Option<&'static str>,
    toggle_focus: std::cell::RefCell<std::collections::HashMap<&'static str, FocusHandle>>,
    /// Settings' camera preview: what it shows (under which key), its
    /// message, and whether the camera is opening.
    preview: Option<(&'static str, gpui::Entity<VideoFrame>)>,
    preview_message: Option<String>,
    preview_starting: bool,
    preview_watch: u64,
    /// The Edit Profile page: the name box, the picture picked (path and
    /// preview) and not yet set, what the last call said, and a call running.
    name_input: Entity<TextInput>,
    pub(crate) editing_name: bool,
    picked: Option<crate::crop_view::Picked>,
    profile_note: Option<Result<String, String>>,
    profile_busy: bool,
    /// Where the server lets the account be managed (its OIDC account page), if it says.
    pub(crate) manage_url: Option<String>,
    /// Your display name and current picture (the shell keeps them here).
    pub own: (String, Option<std::sync::Arc<gpui::Image>>),
    /// Settings > Bridges.
    bridges: bridges::Bridges,
    /// Settings > Voice Overlay.
    pub overlay_settings: morpheus_view_model::settings::OverlaySettings,
}

impl SettingsView {
    /// The colours changed: the boxes are views of their own and take the new text
    /// colour only when redrawn (a hex box kept the old theme's light text on a light
    /// colour).
    /// The custom lock time typed or its unit changed: kept when it is in range, else a message.
    pub(super) fn apply_lock_custom(&mut self, cx: &mut Context<Self>) {
        let typed = self.lock_custom_input.read(cx).value().to_owned();
        if typed.trim().is_empty() {
            self.lock_custom_error = None;
        } else {
            match crate::view_model::locks::parse_custom(&typed, self.lock_unit) {
                Ok(secs) => {
                    self.lock_custom_error = None;
                    crate::locks::set_auto_lock(crate::view_model::locks::AutoLock::After(secs));
                }
                Err(message) => self.lock_custom_error = Some(message),
            }
        }
        cx.notify();
    }

    fn redraw_inputs(&self, cx: &mut Context<Self>) {
        for input in [
            &self.key_input,
            &self.search,
            &self.colour_input,
            &self.name_input,
            &self.import_input,
        ] {
            input.update(cx, |_, cx| cx.notify());
        }
    }

    /// Open or close the colour picker's popover; an open one takes the focus.
    pub(crate) fn set_colour_open(&mut self, open: bool, cx: &mut Context<Self>) {
        if open == self.colour_open {
            return;
        }
        self.colour_open = open;
        self.colour_focus_pending = open;
        cx.notify();
    }

    /// Show the custom colour the account has (the shell tells us).
    pub fn set_custom_shown(&mut self, colour: Option<u32>, cx: &mut Context<Self>) {
        self.custom = colour;
        if let Some(colour) = colour {
            self.sync_hsv(colour);
        }
        let text = colour
            .map(crate::view_model::theme::hex)
            .unwrap_or_default();
        self.colour_input
            .update(cx, |input, cx| input.set_value(&text, cx));
        self.redraw_inputs(cx);
    }

    /// Keep the sliders' hue and saturation when `colour` is what they already make
    /// (a grey has no hue of its own), else read them from it.
    fn sync_hsv(&mut self, colour: u32) {
        use crate::view_model::theme::{from_hsv, to_hsv};
        let (h, s, v) = self.hsv;
        if from_hsv(h, s, v) != colour {
            self.hsv = to_hsv(colour);
        }
    }

    /// A slider (0 hue, 1 saturation, 2 value) dragged to `fraction` of its track: the
    /// colour shows at once, and is kept when `commit` (the button let go).
    pub(crate) fn drag_hsv(
        &mut self,
        which: usize,
        fraction: Option<f32>,
        commit: bool,
        cx: &mut Context<Self>,
    ) {
        use crate::view_model::theme::{DARK, from_hsv, hex, to_hsv};
        let fraction = fraction.map(|f| f.clamp(0.0, 1.0));
        let mut hsv = self.hsv;
        match (which, fraction) {
            (0, Some(f)) => hsv.0 = f * 360.0,
            (1, Some(f)) => hsv.1 = f,
            (_, Some(f)) => hsv.2 = f,
            // No position: back to the default theme's value for this slider.
            (0, None) => hsv.0 = to_hsv(DARK.bg_chat).0,
            (1, None) => hsv.1 = to_hsv(DARK.bg_chat).1,
            (_, None) => hsv.2 = to_hsv(DARK.bg_chat).2,
        }
        self.hsv = hsv;
        self.hsv_dragging = !commit;
        let colour = from_hsv(hsv.0, hsv.1, hsv.2);
        self.custom = Some(colour);
        let text = hex(colour);
        self.colour_input
            .update(cx, |input, cx| input.set_value(&text, cx));
        self.redraw_inputs(cx);
        if commit {
            cx.emit(CustomColourChosen(colour));
        } else {
            cx.emit(CustomColourLive(colour));
        }
        cx.notify();
    }

    /// The colour wheel picked at `at` (`dx`, `dy` from its middle) on a wheel of `radius`:
    /// its hue and saturation show at once, and the colour is kept when `commit` (the button
    /// let go). The brightness is left alone (#923).
    pub(crate) fn drag_wheel(
        &mut self,
        at: Option<(f32, f32)>,
        radius: f32,
        commit: bool,
        cx: &mut Context<Self>,
    ) {
        use crate::view_model::theme::{from_hsv, hex, wheel_pick};
        let mut hsv = self.hsv;
        if let Some((dx, dy)) = at {
            let (hue, saturation) = wheel_pick(dx, dy, radius);
            hsv.0 = hue;
            hsv.1 = saturation;
        }
        self.hsv = hsv;
        self.hsv_dragging = !commit;
        let colour = from_hsv(hsv.0, hsv.1, hsv.2);
        self.custom = Some(colour);
        let text = hex(colour);
        self.colour_input
            .update(cx, |input, cx| input.set_value(&text, cx));
        self.redraw_inputs(cx);
        if commit {
            cx.emit(CustomColourChosen(colour));
        } else {
            cx.emit(CustomColourLive(colour));
        }
        cx.notify();
    }

    /// The wheel's arrow keys (#923): left and right turn the hue four degrees, up and down
    /// the brightness two percent, the colour following at once and kept.
    pub(crate) fn nudge_wheel(&mut self, key: &str, cx: &mut Context<Self>) {
        use crate::view_model::theme::{from_hsv, hex};
        let mut hsv = self.hsv;
        match key {
            "left" => hsv.0 = (hsv.0 - 4.0).rem_euclid(360.0),
            "right" => hsv.0 = (hsv.0 + 4.0).rem_euclid(360.0),
            "up" => hsv.2 = (hsv.2 + 0.02).min(1.0),
            "down" => hsv.2 = (hsv.2 - 0.02).max(0.0),
            _ => return,
        }
        self.hsv = hsv;
        let colour = from_hsv(hsv.0, hsv.1, hsv.2);
        self.custom = Some(colour);
        let text = hex(colour);
        self.colour_input
            .update(cx, |input, cx| input.set_value(&text, cx));
        self.redraw_inputs(cx);
        cx.emit(CustomColourChosen(colour));
        cx.notify();
    }

    /// The button came up after a slider drag: keep the colour shown.
    pub(crate) fn keep_custom(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.hsv_dragging)
            && let Some(colour) = self.custom
        {
            cx.emit(CustomColourChosen(colour));
        }
    }

    /// A colour picked from the grid (or typed): apply it.
    pub(crate) fn pick_colour(&mut self, colour: u32, cx: &mut Context<Self>) {
        self.set_custom_shown(Some(colour), cx);
        cx.emit(CustomColourChosen(colour));
        cx.notify();
    }

    pub fn new(session: Option<Session>, cx: &mut Context<Self>) -> Self {
        let key_input =
            cx.new(|cx| TextInput::new("recovery-key", keys::RECOVERY_PLACEHOLDER, true, "", cx));
        cx.subscribe(&key_input, |this, _, _: &Submit, cx| this.submit_key(cx))
            .detach();
        let password_input =
            cx.new(|cx| TextInput::new("reset-password", "Account password", true, "", cx));
        let search = cx.new(|cx| {
            TextInput::new("settings-search", "Search settings", false, "", cx)
                .with_class("settings-search")
                .compact()
        });
        // The arrows and Enter pick a result, as in the command palette (#830).
        search.update(cx, |input, _| input.set_capture_nav(true));
        cx.subscribe(&search, |this, _, _: &Changed, cx| {
            this.result_cursor = 0;
            this.results_scroll.scroll_to_item(0);
            cx.notify();
        })
        .detach();
        cx.subscribe(&search, |this, _, nav: &crate::input::Nav, cx| match nav.0 {
            crate::input::NavKey::Down => {
                let count = this.result_count(cx);
                if count > 0 {
                    this.result_cursor = (this.result_cursor + 1).min(count - 1);
                    this.results_scroll.scroll_to_item(this.result_cursor);
                    cx.notify();
                }
            }
            crate::input::NavKey::Up => {
                this.result_cursor = this.result_cursor.saturating_sub(1);
                this.results_scroll.scroll_to_item(this.result_cursor);
                cx.notify();
            }
            crate::input::NavKey::Enter => this.open_result(this.result_cursor, cx),
            _ => {}
        })
        .detach();
        let name_input =
            cx.new(|cx| TextInput::new("displayname", "Display name", false, "", cx).framed());
        cx.subscribe(&name_input, |this, _, _: &Submit, cx| this.save_name(cx))
            .detach();
        cx.subscribe(&name_input, |this, _, crate::input::Nav(nav): &crate::input::Nav, cx| {
            if *nav == crate::input::NavKey::Escape && this.editing_name {
                this.editing_name = false;
                let own_name = this.own.0.clone();
                this.name_input.update(cx, |input, cx| input.set_value(&own_name, cx));
                cx.notify();
            }
        })
        .detach();
        let colour_input =
            cx.new(|cx| TextInput::new("custom-colour", "#rrggbb", false, "", cx).framed());
        cx.subscribe(&colour_input, |this, _, _: &Changed, cx| {
            let typed = this.colour_input.read(cx).value().to_owned();
            if let Some(colour) = crate::view_model::theme::parse_hex(&typed)
                && this.custom != Some(colour)
            {
                this.custom = Some(colour);
                this.sync_hsv(colour);
                cx.emit(CustomColourChosen(colour));
                this.redraw_inputs(cx);
                cx.notify();
            }
        })
        .detach();
        let import_input = cx
            .new(|cx| TextInput::new("theme-import", "Paste a theme code", false, "", cx).framed());
        cx.subscribe(&import_input, |this, _, _: &Changed, cx| {
            this.read_import(cx);
        })
        .detach();
        let lock_custom_input =
            cx.new(|cx| TextInput::new("lock-custom", "Time", false, "", cx).framed());
        cx.subscribe(&lock_custom_input, |this, _, _: &Changed, cx| {
            this.apply_lock_custom(cx)
        })
        .detach();
        let (lock_unit, lock_text) = match crate::locks::auto_lock() {
            auto @ crate::view_model::locks::AutoLock::After(secs) if auto.is_custom() => {
                use crate::view_model::locks::TimeUnit;
                let (unit, div) = if secs % 3600 == 0 {
                    (TimeUnit::Hours, 3600)
                } else if secs % 60 == 0 {
                    (TimeUnit::Minutes, 60)
                } else {
                    (TimeUnit::Seconds, 1)
                };
                (unit, (secs / div).to_string())
            }
            _ => (crate::view_model::locks::TimeUnit::Minutes, String::new()),
        };
        lock_custom_input.update(cx, |input, cx| input.set_value(&lock_text, cx));
        let data_dir = crate::data_dir();
        if let Some(session) = session.clone() {
            // Incoming requests from the user's other devices pop the window.
            let requests = session.verification_requests();
            cx.spawn(async move |this, cx| {
                let Ok(mut requests) = requests.await else {
                    return;
                };
                while let Some(handle) = requests.next().await {
                    let alive = this
                        .update(cx, |this, cx| {
                            this.track(handle, true, cx);
                            this.open(SettingsFocus::None, cx);
                        })
                        .is_ok();
                    if !alive {
                        break;
                    }
                }
            })
            .detach();
        }
        let overlay_settings = session
            .as_ref()
            .map(|s| morpheus_view_model::settings::load_overlay_settings(&s.dir))
            .unwrap_or_else(|| morpheus_view_model::settings::load_overlay_settings(&data_dir));
        let onboarding_step = if session.is_some() && onboarding_due(&data_dir) {
            Some(morpheus_view_model::onboarding::Step::Theme)
        } else {
            None
        };
        Self {
            session,
            diag_timer: false,
            diag_open: false,
            open: false,
            onboarding_step,
            onboarding_scroll: ScrollHandle::new(),
            page: SettingsPage::Account,
            status: None,
            private_state: None,
            status_rereads: 0,
            devices: None,
            form: RecoveryForm::default(),
            confirming: false,
            resetting_identity: false,
            password_input,
            key_input,
            flow: None,
            flow_watch: None,
            done_handled: false,
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            results_scroll: ScrollHandle::new(),
            pages_scroll: ScrollHandle::new(),
            take_focus: false,
            focus_key: false,
            set_up_when_ready: false,
            search,
            highlight: None,
            result_cursor: 0,
            scroll_to_highlight: false,
            scroll_attempts: 0,
            shown_page: None,
            fading_page: None,
            leaving_page: None,
            notify_defaults: [None, None],
            notify_notes: [None, None],
            on_here: true,
            sounds_here: true,
            content: NotificationContent::Full,
            autostart: None,
            startup_note: None,
            theme: Theme::Dark,
            custom: None,
            glass: Default::default(),
            history: Default::default(),
            hsv: crate::view_model::theme::to_hsv(crate::view_model::theme::DARK.bg_chat),
            hsv_dragging: false,
            colour_input,
            colour_open: false,
            colour_focus: cx.focus_handle(),
            wheel_focus: cx.focus_handle(),
            wheel_bounds: Default::default(),
            colour_focus_pending: false,
            colour_closed_at: None,
            colour_pressed_outside: Default::default(),
            import_input,
            import: None,
            share_note: None,
            lang: crate::view_model::i18n::load_choice(&crate::data_dir()),
            lock_custom_input,
            lock_unit,
            lock_custom_open: false,
            lock_custom_error: None,
            data_dir,
            voice: None,
            voice_prefs: Default::default(),
            leave_out_discord: true,
            picker_open: None,
            devices_collapsed: true,
            locked_chats_upward: true,
            noise_advanced: false,
            toggle_hovered: None,
            toggle_focus: std::cell::RefCell::new(std::collections::HashMap::new()),
            preview: None,
            preview_message: None,
            preview_starting: false,
            preview_watch: 0,
            name_input,
            editing_name: false,
            picked: None,
            profile_note: None,
            profile_busy: false,
            manage_url: None,
            own: (String::new(), None),
            bridges: bridges::Bridges::new(&crate::data_dir(), cx),
            overlay_settings,
        }
    }

    /// Whether the settings window is showing.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Show the window, on the page `focus` asks for.
    pub fn open(&mut self, focus: SettingsFocus, cx: &mut Context<Self>) {
        crate::motion::cancel("settings");
        self.open = true;
        self.confirming = false;
        self.resetting_identity = false;
        self.toggle_hovered = None;
        self.form = RecoveryForm::default();
        self.key_input
            .update(cx, |input, cx| input.set_value("", cx));
        self.page = SettingsPage::for_focus(focus).unwrap_or(if self.flow.is_some() {
            SettingsPage::Security
        } else {
            SettingsPage::Account
        });
        self.search.update(cx, |input, cx| input.set_value("", cx));
        self.highlight = None;
        self.result_cursor = 0;
        self.scroll_to_highlight = false;
        self.scroll_attempts = 0;
        self.import = None;
        self.share_note = None;
        self.import_input
            .update(cx, |input, cx| input.set_value("", cx));
        self.on_here = notifications_enabled(&self.data_dir);
        self.sounds_here = message_sounds_enabled(&self.data_dir);
        self.leave_out_discord = crate::view_model::settings::leaves_out_discord(&self.data_dir);
        self.content = notification_content(&self.data_dir);
        self.autostart = read_autostart();
        self.startup_note = None;
        self.load_notify_defaults(cx);
        self.load_own_name(cx);
        self.load_voice(cx);
        self.bridges.looked = false;
        self.take_focus = true;
        self.focus_key = focus == SettingsFocus::RecoveryKey;
        self.set_up_when_ready = focus == SettingsFocus::SetUpBackup;
        self.status_rereads = 0;
        if focus == SettingsFocus::NoiseSuppression {
            self.flash("noise-suppression", cx);
        }
        self.refresh(cx);
        cx.notify();
    }

    /// Closes the window: it fades out first (#1029), then goes.
    pub fn close(&mut self, cx: &mut Context<Self>) {
        if !self.open {
            return;
        }
        if crate::motion::reduced() {
            return self.close_now(cx);
        }
        let me = cx.entity();
        crate::motion::leave_app(cx, "settings", move |cx| {
            me.update(cx, |this, cx| this.close_now(cx));
        });
    }

    fn close_now(&mut self, cx: &mut Context<Self>) {
        if self.open {
            self.open = false;
            self.diag_open = false;
            self.toggle_hovered = None;
            if morpheus_call::mic_test_running() {
                cx.emit(MicTest(false));
            }
            self.stop_video(cx);
            self.set_up_when_ready = false;
            cx.notify();
        }
    }

    /// Settings > Help asks for the first-run setup again (#934): it opens over Settings, from the first step.
    pub(super) fn start_onboarding(&mut self, cx: &mut Context<Self>) {
        self.onboarding_step = Some(morpheus_view_model::onboarding::Step::Theme);
        self.colour_open = false;
        self.onboarding_scroll.set_offset(gpui::point(px(0.0), px(0.0)));
        cx.notify();
    }

    /// The setup's Next: the following step, or the end of the flow after the last one.
    pub(super) fn onboarding_next(&mut self, cx: &mut Context<Self>) {
        if self.colour_open {
            self.set_colour_open(false, cx);
        }
        let Some(step) = self.onboarding_step else {
            return;
        };
        match step.next() {
            Some(next) => {
                self.onboarding_step = Some(next);
                self.onboarding_scroll.set_offset(gpui::point(px(0.0), px(0.0)));
                cx.notify();
            }
            None => self.onboarding_finish(cx),
        }
    }

    /// The setup's Back: the step before this one (the caller draws Back only after the first).
    pub(super) fn onboarding_back(&mut self, cx: &mut Context<Self>) {
        if self.colour_open {
            self.set_colour_open(false, cx);
        }
        if let Some(previous) = self.onboarding_step.and_then(|step| step.previous()) {
            self.onboarding_step = Some(previous);
            self.onboarding_scroll.set_offset(gpui::point(px(0.0), px(0.0)));
            cx.notify();
        }
    }

    /// Skip / Set up later / Done / Escape on the first step: keep what was picked, land on the lists (or
    /// back on Settings when it was reopened from Help), and mark this device as set up.
    pub(super) fn onboarding_finish(&mut self, cx: &mut Context<Self>) {
        if self.onboarding_step.is_none() {
            return;
        }
        if let Err(err) = morpheus_view_model::onboarding::mark_seen(&self.data_dir) {
            eprintln!("morpheus-desktop: saving the first-run setup: {err}");
        }
        self.onboarding_step = None;
        self.colour_open = false;
        cx.notify();
    }

    fn onboarding_panel(
        &mut self,
        step: morpheus_view_model::onboarding::Step,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        use crate::view_model::i18n::ts;
        use morpheus_view_model::onboarding::Step;
        // The flow is a modal over the app (or over Settings when reopened from Help): it takes the focus
        // when nothing has it yet, so Escape and Tab reach it.
        if let Some(root) = cx
            .try_global::<crate::shell::RootFocus>()
            .map(|r| r.0.clone())
        {
            if window.focused(cx).is_none_or(|held| held == root) {
                window.focus(&self.focus);
            }
        }
        let step_key = step.index();
        let body: gpui::AnyElement = match step {
            Step::Theme => self.theme_section(cx),
            Step::Layout => div()
                .flex()
                .flex_col()
                .child(self.bubbles_section(cx))
                .child(self.zoom_section(cx))
                .into_any_element(),
            Step::Profile => self.profile_section(cx),
            Step::Notifications => self.notifications_device_section(cx),
        };
        // Each step's body fades in as the step changes (#1029).
        let body = crate::motion::fade_in(div().child(body), SharedString::from(format!("onboarding-step-{step_key}"))).into_any_element();
        let at = step.index();
        let last = step.next().is_none();
        let mut dots: Vec<gpui::AnyElement> = Vec::new();
        for dot in Step::ALL {
            let here = dot == step;
            let classes = if here {
                format!("onboarding-dot onboarding-dot-{} selected", dot.index())
            } else {
                format!("onboarding-dot onboarding-dot-{}", dot.index())
            };
            dots.push(
                div()
                    .size(px(8.0 + 2.0 * crate::motion::eased(&format!("onboarding-dot-size-{}", dot.index()), if here { 1.0 } else { 0.0 })))
                    .rounded_full()
                    .bg(crate::motion::eased_colour(
                        &format!("onboarding-dot-colour-{}", dot.index()),
                        here,
                        rgb(theme::bg_elevated()),
                        rgb(theme::accent_solid()),
                    ))
                    .e2e("div", &classes)
                    .attr("data-step", dot.key())
                    .into_any_element(),
            );
        }
        let title_text = ts("Set up Morpheus");
        let title = div()
            .text_size(px(1.15 * theme::REM))
            .font_weight(FontWeight::BOLD)
            .child(title_text)
            .e2e("h1", "onboarding-title")
            .text(title_text);
        let name_text = step.title();
        let name = div()
            .text_color(rgb(theme::text_muted()))
            .child(name_text)
            .e2e("span", "onboarding-step-name")
            .text(name_text);
        let skip_text = ts("Set up later");
        let skip = button("onboarding-skip", skip_text, Kind::Secondary, "onboarding-skip")
            .child(skip_text)
            .on_click(cx.listener(|this, _, _, cx| this.onboarding_finish(cx)))
            .e2e("button", "secondary onboarding-skip")
            .text(skip_text);
        let next_text = if last { ts("Done") } else { ts("Next") };
        let next = button("onboarding-next", next_text, Kind::Primary, "onboarding-next")
            .child(next_text)
            .on_click(cx.listener(|this, _, _, cx| this.onboarding_next(cx)))
            .e2e("button", "primary onboarding-next")
            .text(next_text);
        let back_text = ts("Back");
        let back = button("onboarding-back", back_text, Kind::Secondary, "onboarding-back")
            .child(back_text)
            .on_click(cx.listener(|this, _, _, cx| this.onboarding_back(cx)))
            .e2e("button", "secondary onboarding-back")
            .text(back_text);
        let footer = div()
            .flex()
            .w_full()
            .gap(px(8.0))
            .when(at > 0, |d| d.child(crate::motion::fade_in(div().flex_1().child(back), "onboarding-back-in")))
            .child(div().flex_1().child(next));
        let panel = div()
            .id("onboarding")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    if this.colour_open {
                        this.set_colour_open(false, cx);
                    } else {
                        // Escape closes the modal, like Set up later: keep what was picked and mark the device set up.
                        this.onboarding_finish(cx);
                    }
                }
            }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .w(px(720.0))
            .h_full()
            .max_h(px(720.0))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(theme::RADIUS_XL))
            .bg(theme::solid_chat())
            .border_1()
            .border_color(theme::fill_elevated())
            .shadow_lg()
            .child(
                div()
                    .flex()
                    .w_full()
                    .items_center()
                    .gap(px(12.0))
                    .px(px(24.0))
                    .pt(px(20.0))
                    .child(div().flex().flex_col().gap(px(2.0)).flex_1().child(title).child(name))
                    .child(skip),
            )
            .child(
                div()
                    .flex()
                    .w_full()
                    .items_center()
                    .justify_center()
                    .gap(px(6.0))
                    .py(px(12.0))
                    .children(dots),
            )
            .child(
                div()
                    .id("onboarding-body")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.onboarding_scroll)
                    .child(body)
                    .e2e("div", "onboarding-body"),
            )
            .child(div().p(px(20.0)).child(footer))
            .e2e("div", "onboarding")
            .attr("radius", theme::radius_attr(theme::RADIUS_XL));
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .p(px(24.0))
            .bg(rgba(0x0000008c))
            .occlude()
            .child(panel)
            .e2e("div", "onboarding-overlay")
            .into_any_element()
    }

    /// The status and the device list, read again.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        let status = session.encryption_status();
        let devices = session.own_devices();
        let private = session.private_data_state();
        cx.spawn(async move |this, cx| {
            let status = status.await.map_err(|e| e.to_string());
            let private = private.await.ok();
            this.update(cx, |this, cx| {
                this.private_state = private;
                this.status = Some(status);
                if this.set_up_when_ready
                    && matches!(&this.status, Some(Ok(s)) if recovery_offer(Some(s), false) == RecoveryOffer::SetUp)
                {
                    this.set_up_when_ready = false;
                    this.set_up_recovery(cx);
                }
                // A signed-in device is made the account's first verified one in the
                // background (a new account, or an old sign-in as the app starts): the
                // page, opened meanwhile, follows instead of staying "not verified".
                let unverified = matches!(&this.status, Some(Ok(s)) if !s.device_verified);
                if this.open && unverified && this.status_rereads < STATUS_REREADS {
                    this.status_rereads += 1;
                    cx.spawn(async move |this, cx| {
                        cx.background_executor()
                            .timer(Duration::from_secs(STATUS_REREAD_SECS))
                            .await;
                        this.update(cx, |this, cx| {
                            if this.open {
                                this.refresh(cx);
                            }
                        })
                        .ok();
                    })
                    .detach();
                }
                cx.notify();
            })
            .ok();
            let devices = devices.await.map_err(|e| e.to_string());
            this.update(cx, |this, cx| {
                this.devices = Some(devices);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn keys_changed(&mut self, cx: &mut Context<Self>) {
        self.refresh(cx);
        cx.emit(KeysChanged);
    }

    /// "Set up recovery": key backup and a recovery key to keep.
    fn set_up_recovery(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        if !self.form.begin() {
            return;
        }
        let making = session.enable_recovery();
        cx.spawn(async move |this, cx| {
            let made = making.await;
            this.update(cx, |this, cx| {
                match made {
                    Ok(key) => {
                        this.confirming = false;
                        this.form.made(key);
                        this.keys_changed(cx);
                    }
                    Err(err) => this.form.failed(err.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// "Change recovery key" and "Reset recovery key" ask first (the old key
    /// stops working).
    fn ask_new_key(&mut self, cx: &mut Context<Self>) {
        if self.form.busy {
            return;
        }
        self.resetting_identity = false;
        self.confirming = true;
        self.form.message = None;
        self.password_input
            .update(cx, |input, cx| input.set_value("", cx));
        cx.notify();
    }

    fn cancel_new_key(&mut self, cx: &mut Context<Self>) {
        self.confirming = false;
        cx.notify();
    }

    /// Confirmed: a new key; the old one stops working.
    fn change_key(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        if !self.confirming {
            return;
        }
        if !self.form.begin() {
            return;
        }
        self.confirming = false;
        let making = session.change_recovery_key();
        cx.spawn(async move |this, cx| {
            let made = making.await;
            this.update(cx, |this, cx| {
                match made {
                    Ok(key) => {
                        this.form.made(key);
                        this.refresh(cx);
                    }
                    Err(err) => this.form.failed(err.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// "Identity reset" asks first, in plain words: it cannot be undone
    /// (#837).
    fn ask_identity_reset(&mut self, cx: &mut Context<Self>) {
        if self.form.busy {
            return;
        }
        self.confirming = false;
        self.resetting_identity = true;
        self.form.message = None;
        self.password_input
            .update(cx, |input, cx| input.set_value("", cx));
        cx.notify();
    }

    fn cancel_identity_reset(&mut self, cx: &mut Context<Self>) {
        if self.form.busy {
            return;
        }
        self.resetting_identity = false;
        cx.notify();
    }

    /// Confirmed: throw away the encryption identity and make a new one, with
    /// a new recovery key. A single-sign-on server asks the person to approve
    /// in the browser, so its approval page is opened as it comes.
    fn reset_identity(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        if !self.form.begin() {
            return;
        }
        self.resetting_identity = false;
        let password = self.password_input.read(cx).value().to_owned();
        // The browser's approval page, opened from wherever the core asks
        // for it: the URL is brought back to the window's thread.
        let (urls_tx, mut urls_rx) = futures::channel::mpsc::unbounded::<String>();
        cx.spawn(async move |_, cx| {
            use futures::StreamExt;
            while let Some(url) = urls_rx.next().await {
                let _ = cx.update(|cx| crate::shell::open_external(&url, cx));
            }
        })
        .detach();
        let opener: morpheus_core::UrlOpener = std::sync::Arc::new(move |url| {
            urls_tx
                .unbounded_send(url.to_owned())
                .map_err(|_| std::io::Error::other("Settings was closed"))
        });
        let making = session.reset_identity((!password.is_empty()).then_some(password), Some(opener));
        cx.spawn(async move |this, cx| {
            let made = making.await;
            this.update(cx, |this, cx| {
                match made {
                    Ok(key) => {
                        this.form.made(key);
                        this.keys_changed(cx);
                    }
                    Err(err) => this.form.failed(err.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// "Restore from backup": the typed recovery key.
    fn submit_key(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        let typed = self.key_input.read(cx).value().to_owned();
        if !self.form.begin_submit(&typed) {
            return;
        }
        let restoring = session.recover(typed);
        cx.spawn(async move |this, cx| {
            let result = restoring.await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(()) => {
                        this.key_input
                            .update(cx, |input, cx| input.set_value("", cx));
                        this.form.restored();
                        this.keys_changed(cx);
                    }
                    Err(err) => this.form.failed(err.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// "Verify with another signed-in device".
    fn start_verification(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        if !self.form.begin() {
            return;
        }
        let requesting = session.request_self_verification();
        cx.spawn(async move |this, cx| {
            let result = requesting.await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(handle) => {
                        this.form.busy = false;
                        this.track(handle, false, cx);
                    }
                    Err(err) => this.form.failed(err.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Mirror a flow's steps from now on.
    fn track(&mut self, mut handle: VerificationHandle, incoming: bool, cx: &mut Context<Self>) {
        let actions = handle.actions();
        let flow = cx.new(|_| Flow {
            actions,
            step: VerificationStep::Requested,
            incoming,
        });
        let weak = flow.downgrade();
        cx.spawn(async move |_, cx| {
            while let Some(step) = handle.next().await {
                if weak
                    .update(cx, |flow, cx| {
                        flow.step = step;
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        self.flow_watch = Some(cx.observe(&flow, |this, flow, cx| {
            let done = verification::is_done(&flow.read(cx).step);
            if done && !this.done_handled {
                this.done_handled = true;
                this.keys_changed(cx);
                // The success shows for a moment, then makes way for the
                // settings (which now list the device as verified).
                cx.spawn(async move |this, cx| {
                    cx.background_executor()
                        .timer(Duration::from_secs(VERIFIED_NOTE_SECS))
                        .await;
                    this.update(cx, |this, cx| {
                        if this
                            .flow
                            .as_ref()
                            .is_some_and(|f| verification::is_done(&f.read(cx).step))
                        {
                            this.end_flow(cx);
                        }
                    })
                    .ok();
                })
                .detach();
            }
            cx.notify();
        }));
        self.done_handled = false;
        self.flow = Some(flow);
        self.page = SettingsPage::Security;
        cx.notify();
    }

    fn end_flow(&mut self, cx: &mut Context<Self>) {
        self.flow = None;
        self.flow_watch = None;
        // The other device's trust has settled by now.
        self.refresh(cx);
        cx.notify();
    }

    /// A button of the verification panel.
    fn flow_action(&mut self, action: Action, cx: &mut Context<Self>) {
        let Some(flow) = self.flow.clone() else {
            return;
        };
        if action == Action::Dismiss {
            self.end_flow(cx);
            return;
        }
        let actions = flow.read(cx).actions.clone();
        let running = match action {
            Action::Accept => actions.accept(),
            Action::Cancel => actions.cancel(),
            Action::UseEmoji => actions.use_emoji(),
            Action::ConfirmScanned => actions.confirm_scanned(),
            Action::ConfirmMatch => actions.confirm_match(),
            Action::Mismatch => actions.mismatch(),
            Action::Dismiss => return,
        };
        cx.spawn(async move |_, _| {
            if let Err(err) = running.await {
                eprintln!("morpheus-desktop: verification action: {err}");
            }
        })
        .detach();
    }
}

/// The shared button: filled by kind, padded, with hover and press states and a tab stop.
pub(crate) fn button(
    id: impl Into<SharedString>,
    _label: &str,
    kind: Kind,
    _classes: &str,
) -> Stateful<gpui::Div> {
    let id: SharedString = id.into();
    let (bg, fg) = match kind {
        Kind::Primary => (rgb(theme::accent_solid()), rgb(theme::on_accent_solid())),
        Kind::Secondary => (theme::fill_elevated(), rgb(theme::text())),
        Kind::Danger => (
            rgba(theme::alpha(theme::danger(), 0x26)),
            rgb(theme::danger()),
        ),
    };
    div()
        .id(ElementId::from(id))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .px(px(14.0))
        .py(px(10.0))
        .rounded(px(theme::RADIUS))
        .hover(|s| s.opacity(0.9))
        .active(|s| s.opacity(0.75))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .bg(bg)
        .text_color(fg)
        .tabbable()
}

fn kind_class(kind: Kind) -> &'static str {
    match kind {
        Kind::Primary => "primary",
        Kind::Secondary => "secondary",
        Kind::Danger => "danger",
    }
}

fn muted(text: &str, class: &str) -> impl IntoElement {
    let text = t(text);
    let text = text.as_str();
    div()
        .text_color(rgb(theme::text_muted()))
        .child(text.to_owned())
        .e2e("p", class)
        .text(text)
        .attr("data-color", format!("{:06x}", theme::text_muted()))
        .attr("data-bg", format!("{:06x}", theme::bg_chat()))
}

/// A result or error line under a control: it fades in when it shows up (#1029).
fn note(text: &str, class: &'static str, color: u32) -> impl IntoElement {
    let text = t(text);
    let text = text.as_str();
    crate::motion::fade_in(
        div().text_color(rgb(color)).child(text.to_owned()),
        SharedString::from(format!("settings-note-in-{class}-{text}")),
    )
        .e2e("p", class)
        .text(text)
}

thread_local! {
    /// The section whose place the search's scroll is waiting for (#800), and
    /// the top it was laid out at last frame, so the next frame can scroll the
    /// page to it.
    static WANTED: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
    static HIGHLIGHT_TOP: std::cell::Cell<Option<gpui::Pixels>> = const { std::cell::Cell::new(None) };
}

pub(super) fn section(
    title: &str,
    anchor: &'static str,
    children: Vec<gpui::AnyElement>,
    highlighted: bool,
) -> impl IntoElement {
    section_classed_with_tip(title, anchor, None, children, highlighted, "")
}

pub(super) fn section_with_tip(
    title: &str,
    anchor: &'static str,
    tip: Option<&str>,
    children: Vec<gpui::AnyElement>,
    highlighted: bool,
) -> impl IntoElement {
    section_classed_with_tip(title, anchor, tip, children, highlighted, "")
}

/// [`section`] with more classes for the test bridge (`voice-devices`).
#[allow(dead_code)]
pub(super) fn section_classed(
    title: &str,
    anchor: &'static str,
    children: Vec<gpui::AnyElement>,
    highlighted: bool,
    extra: &str,
) -> impl IntoElement {
    section_classed_with_tip(title, anchor, None, children, highlighted, extra)
}

pub(super) fn section_classed_with_tip(
    title: &str,
    anchor: &'static str,
    tip: Option<&str>,
    children: Vec<gpui::AnyElement>,
    highlighted: bool,
    extra: &str,
) -> impl IntoElement {
    let title = t(title);
    let title = title.as_str();
    // The section the search's scroll is waiting for (#800): its header is its
    // first child, so its top less the padding is where the section starts.
    let measured = WANTED.with(|wanted| wanted.get() == Some(anchor));
    let classes = match (highlighted, extra.is_empty()) {
        (true, true) => "settings-section setting-highlight".to_owned(),
        (true, false) => format!("settings-section setting-highlight {extra}"),
        (false, true) => "settings-section".to_owned(),
        (false, false) => format!("settings-section {extra}"),
    };
    let mut header = div()
        .mb(px(8.0))
        .flex()
        .items_center()
        .gap(px(6.0))
        .child(
            div()
                .text_size(px(0.75 * theme::REM))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(theme::text_muted()))
                .child(title.to_uppercase())
                .e2e("h3", "")
                .text(title)
                .attr("data-color", format!("{:06x}", theme::text_muted()))
                .attr("data-bg", format!("{:06x}", theme::bg_chat())),
        );
    if let Some(tip_text) = tip {
        let text = t(tip_text);
        header = header.child(
            div()
                .id(ElementId::from(SharedString::from(format!("tip-{anchor}"))))
                .flex()
                .items_center()
                .cursor_default()
                .child(
                    crate::icons::icon("info", 14.0)
                        .text_color(rgb(theme::text_muted())),
                )
                .tip(text.clone())
                .e2e("span", "info-icon")
                .attr("title", text),
        );
    }
    div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .px(px(SECTION_PAD))
        .py(px(16.0))
        .border_b_1()
        .border_color(theme::fill_elevated())
        .when(highlighted, |d| d.bg(rgba(theme::accent_tint())))
        .child(header)
        .children(children)
        .when(measured, |d| {
            d.on_children_prepainted(|bounds, _, _| {
                if let Some(first) = bounds.first() {
                    HIGHLIGHT_TOP.with(|top| top.set(Some(first.top() - px(16.0))));
                }
            })
        })
        .e2e("section", &classes)
        .attr("data-setting", anchor)
}

/// A verification code drawn as dark modules on white.
fn qr_el(code: &QrImage) -> impl IntoElement {
    let (size, modules) = verification::qr_modules(code);
    #[allow(unused_mut)]
    let mut shown = div()
        .size(px(240.0))
        .my(px(8.0))
        .mx_auto()
        .rounded(px(theme::RADIUS))
        .overflow_hidden()
        .bg(rgb(0xffffff)) // fixed: a QR code is black on white
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    let cell = f32::from(bounds.size.width) / size as f32;
                    for (index, dark) in modules.iter().enumerate() {
                        if !dark {
                            continue;
                        }
                        let (x, y) = (index % size, index / size);
                        window.paint_quad(fill(
                            gpui::Bounds::new(
                                gpui::point(
                                    bounds.origin.x + px(x as f32 * cell),
                                    bounds.origin.y + px(y as f32 * cell),
                                ),
                                gpui::size(px(cell.ceil()), px(cell.ceil())),
                            ),
                            rgb(0x000000), // fixed: a QR code is black on white
                        ));
                    }
                },
            )
            .size_full(),
        );
    shown
        .e2e("div", "verification-qr")
        .attr("value", qr_data(code))
}

/// What the code holds (its bytes, comma separated), for test runs to scan it.
fn qr_data(code: &QrImage) -> String {
    code.data
        .iter()
        .map(|byte| byte.to_string())
        .collect::<Vec<_>>()
        .join(",")
}

impl SettingsView {
    fn flow_panel(&self, flow: &Entity<Flow>, cx: &mut Context<Self>) -> gpui::AnyElement {
        let f = flow.read(cx);
        let panel = verification::panel(&f.step, f.incoming);
        let mut column = div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .p(px(12.0))
            .rounded(px(theme::RADIUS))
            .bg(theme::fill_elevated());
        column = column.child(note(
            &panel.text,
            match panel.tone {
                Tone::Plain => "",
                Tone::Ok => "ok",
                Tone::Error => "error",
            },
            match panel.tone {
                Tone::Plain => theme::text(),
                Tone::Ok => theme::ok(),
                Tone::Error => theme::danger(),
            },
        ));
        if let Some(code) = &panel.qr {
            column = column.child(crate::motion::fade_in(div().child(qr_el(code)), "flow-qr-in"));
        }
        if !panel.emojis.is_empty() {
            column = column.child(
                crate::motion::fade_in(
                div()
                    .flex()
                    .flex_wrap()
                    .my(px(12.0))
                    .children(
                        panel
                            .emojis
                            .iter()
                            .enumerate()
                            .map(|(index, (symbol, name))| {
                                div()
                                    .w(relative(0.25))
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .gap(px(4.0))
                                    .py(px(4.0))
                                    .child(
                                        div()
                                            .text_size(px(2.0 * theme::REM))
                                            .child(symbol.clone())
                                            .e2e("span", "emoji")
                                            .text(symbol.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(0.75 * theme::REM))
                                            .text_color(rgb(theme::text_muted()))
                                            .child(name.clone())
                                            .e2e("span", "emoji-name")
                                            .text(name.clone()),
                                    )
                                    .e2e("li", "")
                                    .attr("data-index", index.to_string())
                            }),
                    )
                    , "flow-emoji-in")
                    .e2e("ul", "emoji-grid"),
            );
        }
        if !panel.buttons.is_empty() {
            column = column.child(crate::motion::fade_in(div().flex().gap(px(8.0)).children(panel.buttons.iter().map(
                |b| {
                    let action = b.action;
                    button(format!("flow-{}", b.label), b.label, b.kind, b.class)
                        .child(t(b.label))
                        .on_click(cx.listener(move |this, _, _, cx| this.flow_action(action, cx)))
                        .e2e("button", &format!("{} {}", kind_class(b.kind), b.class))
                        .text(t(b.label))
                },
            )), "flow-buttons-in"));
        }
        column.e2e("div", "verification").into_any_element()
    }

    fn security_page(&mut self, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let busy = self.form.busy;
        let mut encryption: Vec<gpui::AnyElement> = Vec::new();
        match &self.status {
            None => encryption.push(muted("Checking…", "muted").into_any_element()),
            Some(Err(err)) => {
                encryption.push(note(err, "error", theme::danger()).into_any_element())
            }
            Some(Ok(status)) => encryption.push(fade_any(
                "security-status",
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .children(status_lines(status).into_iter().map(|line| {
                        let color = match line.class {
                            "ok" => theme::ok(),
                            "warn" => theme::warn(),
                            _ => theme::text_muted(),
                        };
                        let text = format!("● {}", line.text);
                        div()
                            .text_color(rgb(color))
                            .child(text.clone())
                            .e2e("li", line.class)
                            .text(text)
                    }))
                    .e2e("ul", "status-list")
                    .into_any_element()),
            ),
        }

        // The actions the page offers, from the one shared list in the
        // view-model (#837 round 3); a key just made is shown instead, until
        // Settings closes.
        let actions = self
            .status
            .as_ref()
            .and_then(|s| s.as_ref().ok())
            .map(security_actions)
            .unwrap_or(&[] as &[SecurityAction]);
        if self.form.new_key.is_some() {
                let key = self.form.new_key.clone().unwrap_or_default();
                let copied = key.clone();
                encryption.push(fade_any(
                    "security-new-key",
                    div()
                        .flex()
                        .flex_col()
                        .items_start()
                        .gap(px(8.0))
                        .my(px(12.0))
                        .p(px(12.0))
                        .rounded(px(theme::RADIUS_LG))
                        .bg(theme::fill_elevated())
                        .child(
                            div()
                                .font_weight(FontWeight::BOLD)
                                .child(t("Your recovery key"))
                                .e2e("strong", "")
                                .text(t("Your recovery key")),
                        )
                        .child(muted(keys::RECOVERY_SAVE_NOTE, "muted"))
                        .child(
                            div()
                                .font_family(theme::MONO)
                                .text_size(px(0.95 * theme::REM))
                                .child(key.clone())
                                .e2e("code", "")
                                .text(key),
                        )
                        .child(
                            button("copy-key", "Copy", Kind::Secondary, "")
                                .child(icon("copy", 16.0).text_color(rgb(theme::text())))
                                .child(t("Copy"))
                                .on_click(move |_, _, cx| {
                                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                        copied.clone(),
                                    ))
                                })
                                .e2e("button", "secondary")
                                .text(t("Copy")),
                        )
                        .child(
                            button("key-saved", "I have saved it", Kind::Primary, "")
                                .child(t("I have saved it"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.form.dismissed();
                                    cx.notify();
                                }))
                                .e2e("button", "primary key-saved")
                                .text(t("I have saved it")),
                        )
                        .e2e("div", "recovery-key-new")
                        .into_any_element()),
                );
        } else if self.confirming {
            encryption.push(fade_any(
                "security-confirming",
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(8.0))
                    .my(px(12.0))
                    .p(px(12.0))
                    .rounded(px(theme::RADIUS_LG))
                    .bg(theme::fill_elevated())
                    .child(muted(keys::CONFIRM_CHANGE_WARNING, "muted"))
                    .child(
                        div()
                            .flex()
                            .gap(px(8.0))
                            .child(
                                button("confirm-new-key", "Create new key", Kind::Primary, "")
                                    .when(busy, |d| d.opacity(0.6))
                                    .child(t("Create new key"))
                                    .on_click(cx.listener(|this, _, _, cx| this.change_key(cx)))
                                    .e2e("button", "primary confirm-new-key")
                                    .text(t("Create new key")),
                            )
                            .child(
                                button("cancel-new-key", "Cancel", Kind::Secondary, "")
                                    .child(t("Cancel"))
                                    .on_click(cx.listener(|this, _, _, cx| this.cancel_new_key(cx)))
                                    .e2e("button", "secondary cancel-key-reset")
                                    .text(t("Cancel")),
                            ),
                    )
                    .e2e("div", "confirm-key-reset")
                    .into_any_element()),
            );
        } else if self.resetting_identity {
            encryption.push(fade_any(
                "security-resetting",
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(8.0))
                    .my(px(12.0))
                    .p(px(12.0))
                    .rounded(px(theme::RADIUS_LG))
                    .bg(theme::fill_elevated())
                    .child(muted(keys::CONFIRM_IDENTITY_RESET_WARNING, "muted"))
                    .child(
                        div()
                            .w_full()
                            .text_size(px(theme::REM))
                            .text_color(rgb(theme::text()))
                            .child(self.password_input.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(8.0))
                            .child(
                                button(
                                    "reset-my-identity",
                                    keys::CONFIRM_IDENTITY_RESET_BUTTON,
                                    Kind::Danger,
                                    "",
                                )
                                .when(busy, |d| d.opacity(0.6))
                                .child(t(keys::CONFIRM_IDENTITY_RESET_BUTTON))
                                .on_click(cx.listener(|this, _, _, cx| this.reset_identity(cx)))
                                .e2e("button", "danger reset-my-identity")
                                .text(t(keys::CONFIRM_IDENTITY_RESET_BUTTON)),
                            )
                            .child(
                                button("cancel-identity-reset", "Cancel", Kind::Secondary, "")
                                    .child(t("Cancel"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.cancel_identity_reset(cx)
                                    }))
                                    .e2e("button", "secondary cancel-identity-reset")
                                    .text(t("Cancel")),
                            ),
                    )
                    .e2e("div", "confirm-identity-reset")
                    .into_any_element()),
            );
        } else if let Some(flow) = self.flow.clone() {
            encryption.push(self.flow_panel(&flow, cx));
        } else if !actions.is_empty() {
            // Why this device is stuck, in plain words, and the ways out —
            // in the order the one shared list in the view-model keeps. The
            // recovery key field is the "enter the key" action, not a button.
            if actions.contains(&SecurityAction::Verify) {
                encryption
                    .push(muted(keys::UNVERIFIED_EXPLANATION, "muted").into_any_element());
            }
            let mut offered = div()
                .flex()
                .flex_col()
                .items_start()
                .gap(px(12.0))
                .my(px(12.0));
            for action in actions {
                let made = match action {
                    SecurityAction::Verify => {
                        button("verify-device", keys::ACTION_VERIFY, Kind::Primary, "")
                            .when(busy, |d| d.opacity(0.6))
                            .child(
                                icon("shield-check", 16.0)
                                    .text_color(rgb(theme::on_accent_solid())),
                            )
                            .child(t(keys::ACTION_VERIFY))
                            .on_click(
                                cx.listener(|this, _, _, cx| this.start_verification(cx)),
                            )
                            .e2e("button", "primary verify-device")
                            .text(t(keys::ACTION_VERIFY))
                    }
                    // The form below the actions is this action.
                    SecurityAction::EnterKey => continue,
                    SecurityAction::NewKey => {
                        button("new-recovery-key", keys::ACTION_NEW_KEY, Kind::Secondary, "")
                            .when(busy, |d| d.opacity(0.6))
                            .child(icon("refresh-cw", 16.0).text_color(rgb(theme::text())))
                            .child(t(keys::ACTION_NEW_KEY))
                            .on_click(cx.listener(|this, _, _, cx| this.ask_new_key(cx)))
                            .e2e("button", "secondary new-recovery-key")
                            .text(t(keys::ACTION_NEW_KEY))
                    }
                    SecurityAction::IdentityReset => {
                        button(
                            "identity-reset",
                            keys::ACTION_IDENTITY_RESET,
                            Kind::Danger,
                            "",
                        )
                        .when(busy, |d| d.opacity(0.6))
                        .child(icon("refresh-cw", 16.0).text_color(rgb(theme::danger())))
                        .child(t(keys::ACTION_IDENTITY_RESET))
                        .on_click(cx.listener(|this, _, _, cx| this.ask_identity_reset(cx)))
                        .e2e("button", "danger identity-reset")
                        .text(t(keys::ACTION_IDENTITY_RESET))
                    }
                    SecurityAction::SetUp => {
                        button("setup-recovery", keys::ACTION_SET_UP, Kind::Primary, "")
                            .when(busy, |d| d.opacity(0.6))
                            .child(
                                icon("shield", 16.0)
                                    .text_color(rgb(theme::on_accent_solid())),
                            )
                            .child(t(keys::ACTION_SET_UP))
                            .on_click(cx.listener(|this, _, _, cx| this.set_up_recovery(cx)))
                            .e2e("button", "primary setup-recovery")
                            .text(t(keys::ACTION_SET_UP))
                    }
                };
                let note = match action {
                    SecurityAction::Verify => keys::ACTION_VERIFY_NOTE,
                    SecurityAction::EnterKey => keys::ACTION_ENTER_KEY_NOTE,
                    SecurityAction::NewKey => keys::ACTION_NEW_KEY_NOTE,
                    SecurityAction::IdentityReset => keys::ACTION_IDENTITY_RESET_NOTE,
                    SecurityAction::SetUp => keys::ACTION_SET_UP_NOTE,
                };
                offered = offered.child(
                    div()
                        .flex()
                        .flex_col()
                        .items_start()
                        .gap(px(8.0))
                        .child(made)
                        .child(muted(note, "muted")),
                );
            }
            encryption.push(fade_any("security-actions", offered.e2e("div", "settings-actions").into_any_element()));
            if actions.contains(&SecurityAction::EnterKey) {
                let typed = self.key_input.read(cx).value().to_owned();
                let _ = recovery_key_ready(&typed);
                encryption.push(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(6.0))
                                .text_size(px(0.75 * theme::REM))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(theme::text_muted()))
                                .child(t(keys::ACTION_ENTER_KEY))
                                .child(
                                    div()
                                        .text_size(px(theme::REM))
                                        .text_color(rgb(theme::text()))
                                        .child(self.key_input.clone()),
                                )
                                .e2e("label", "")
                                .text(t(keys::ACTION_ENTER_KEY)),
                        )
                        .child(
                            div().flex().child(
                                button("restore-backup", "Restore from backup", Kind::Secondary, "")
                                    .when(busy, |d| d.opacity(0.6))
                                    .child(icon("key", 16.0).text_color(rgb(theme::text())))
                                    .child(t("Restore from backup"))
                                    .on_click(cx.listener(|this, _, _, cx| this.submit_key(cx)))
                                    .e2e("button", "secondary")
                                    .attr("type", "submit")
                                    .text(t("Restore from backup")),
                            ),
                        )
                        .e2e("form", "recovery-form")
                        .into_any_element(),
                );
            }
        }
        match &self.form.message {
            Some(Ok(message)) => {
                encryption.push(note(message, "ok", theme::ok()).into_any_element())
            }
            Some(Err(message)) => {
                encryption.push(note(message, "error", theme::danger()).into_any_element())
            }
            None => {}
        }

        // The friends, nicknames and notes, sealed so the homeserver cannot read them.
        if let Some(state) = self.private_state {
            let (headline, about) = if state.sealed && state.unlocked {
                (
                    ts("Friends, nicknames and notes are encrypted"),
                    ts("Only your devices with the recovery key can read them."),
                )
            } else if state.sealed {
                (
                    ts("Friends, nicknames and notes are encrypted"),
                    ts(
                        "This device does not have the key yet: type your recovery key above and press Restore from backup to read and change them here.",
                    ),
                )
            } else {
                (
                    ts("Friends, nicknames and notes are not encrypted yet"),
                    ts(
                        "They are encrypted by themselves once this device has your recovery key: set up recovery above, or type your recovery key above and press Restore from backup.",
                    ),
                )
            };
            let block = div()
                .flex()
                .flex_col()
                .items_start()
                .gap(px(8.0))
                .my(px(12.0))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(headline)
                        .e2e("div", "private-data-headline")
                        .text(headline),
                )
                .child(muted(about, "muted"));
            encryption.push(fade_any("security-private-data", block.e2e("div", "private-data").into_any_element()));
        }

        // Devices section: "Devices signed into Matrix", shows current device + first 2 other devices (up to 3)
        // when collapsed, with an expand/collapse toggle if there are more devices.
        let devices_section = match &self.devices {
            None => {
                let skeleton = div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .children([60.0, 85.0, 45.0].map(|width| {
                        div()
                            .h(px(14.0))
                            .w(gpui::relative(width / 100.0))
                            .rounded(px(7.0))
                            .bg(theme::fill_elevated())
                            .e2e("div", "skeleton skeleton-line")
                    }))
                    .e2e("div", "skeleton-block")
                    .into_any_element();
                section_with_tip(
                    "Devices signed into Matrix",
                    "sessions",
                    Some("Other devices signed in to your account. You can verify unverified sessions or sign out devices you no longer use."),
                    vec![skeleton],
                    self.hl("sessions"),
                )
                .into_any_element()
            }
            Some(Err(err)) => {
                section_with_tip(
                    "Devices signed into Matrix",
                    "sessions",
                    Some("Other devices signed in to your account. You can verify unverified sessions or sign out devices you no longer use."),
                    vec![note(err, "error", theme::danger()).into_any_element()],
                    self.hl("sessions"),
                )
                .into_any_element()
            }
            Some(Ok(list)) => {
                const COLLAPSED_LIMIT: usize = 3;
                let has_more = list.len() > COLLAPSED_LIMIT;
                let mut section_children = Vec::new();

                let visible_devices: Vec<_> = if self.devices_collapsed && has_more {
                    list.iter().take(COLLAPSED_LIMIT).collect()
                } else {
                    list.iter().collect()
                };

                section_children.push(fade_any(
                    "device-list-in",
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .children(visible_devices.into_iter().map(device_row))
                        .e2e("ul", "device-list")
                        .into_any_element()),
                );

                if has_more {
                    if self.devices_collapsed {
                        let expand_btn = div()
                            .id("expand-devices")
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .px(px(12.0))
                            .py(px(8.0))
                            .rounded(px(theme::RADIUS_SM))
                            .bg(theme::fill_input())
                            .cursor_pointer()
                            .on_mouse_down(
                                gpui::MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.devices_collapsed = false;
                                    cx.notify();
                                }),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.devices_collapsed = false;
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .text_size(px(0.85 * theme::REM))
                                            .text_color(rgb(theme::text_muted()))
                                            .child(t("Show all devices")),
                                    )
                                    .child(
                                        div().child(
                                            icon("chevron-down", 16.0)
                                                .text_color(rgb(theme::text_muted())),
                                        ),
                                    ),
                            )
                            .e2e("button", "expand-devices")
                            .attr("id", "expand-devices")
                            .text(t("Show all devices"));
                        section_children.push(fade_any("devices-expand-in", expand_btn.into_any_element()));
                    } else {
                        let collapse_btn = div()
                            .id("collapse-devices")
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .px(px(12.0))
                            .py(px(8.0))
                            .rounded(px(theme::RADIUS_SM))
                            .bg(theme::fill_input())
                            .cursor_pointer()
                            .on_mouse_down(
                                gpui::MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.devices_collapsed = true;
                                    cx.notify();
                                }),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.devices_collapsed = true;
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .text_size(px(0.85 * theme::REM))
                                            .text_color(rgb(theme::text_muted()))
                                            .child(t("Show fewer")),
                                    )
                                    .child(
                                        div().child(
                                            icon("chevron-up", 16.0)
                                                .text_color(rgb(theme::text_muted())),
                                        ),
                                    ),
                            )
                            .e2e("button", "collapse-devices")
                            .attr("id", "collapse-devices")
                            .text(t("Show fewer"));
                        section_children.push(fade_any("devices-collapse-in", collapse_btn.into_any_element()));
                    }
                }

                section_with_tip(
                    "Devices signed into Matrix",
                    "sessions",
                    Some("Other devices signed in to your account. You can verify unverified sessions or sign out devices you no longer use."),
                    section_children,
                    self.hl("sessions"),
                )
                .into_any_element()
            }
        };
        vec![
            section_with_tip(
                "Encryption",
                "encryption",
                Some("End-to-end encryption ensures messages and calls can only be read or heard by participants. Manage your recovery key and cross-signing status."),
                encryption,
                self.hl("encryption"),
            )
            .into_any_element(),
            devices_section,
            self.locked_chats_section(cx),
        ]
    }

    fn account_page(&self, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let user = self
            .session
            .as_ref()
            .and_then(|s| s.user_id())
            .map(|id| id.to_string())
            .unwrap_or_default();
        let user_el = div()
            .font_weight(FontWeight::SEMIBOLD)
            .child(crate::streamer::id(&user))
            .e2e("p", "settings-user")
            .text(crate::streamer::id(&user));
        let device_el: Option<gpui::AnyElement> = self.status.as_ref().and_then(|st| {
            let status = st.as_ref().ok()?;
            let device = status
                .device_id
                .as_ref()
                .map(|d| d.to_string())
                .unwrap_or_default();
            let text = crate::view_model::i18n::tf(
                "This device: %{id}",
                &[("id", &crate::streamer::id(&device).to_string())],
            );
            let device_tip = t("Unique cryptographic identifier for this device session used for encryption and verification.");
            Some(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(muted(&text, "muted"))
                    .child(
                        div()
                            .id("device-id-tip")
                            .flex()
                            .items_center()
                            .cursor_default()
                            .child(
                                crate::icons::icon("info", 14.0)
                                    .text_color(rgb(theme::text_muted())),
                            )
                            .tip(device_tip.clone())
                            .e2e("span", "info-icon")
                            .attr("title", device_tip),
                    )
                    .into_any_element(),
            )
        });
        let info = div()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(user_el)
            .children(device_el);
        let manage = self.manage_url.clone().map(|url| {
            let manage_tip = t("Opens your homeserver account management page to update password, email, and authentication.");
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    button("manage-account", "Manage account", Kind::Secondary, "")
                        .flex_none()
                        .child(icon("link", 16.0).text_color(rgb(theme::text())))
                        .child(t("Manage account"))
                        .on_click(cx.listener(move |_, _, _, cx| crate::shell::open_external(&url, cx)))
                        .e2e("button", "secondary manage-account")
                        .text(t("Manage account")),
                )
                .child(
                    div()
                        .id("manage-account-tip")
                        .flex()
                        .items_center()
                        .cursor_default()
                        .child(
                            crate::icons::icon("info", 14.0)
                                .text_color(rgb(theme::text_muted())),
                        )
                        .tip(manage_tip.clone())
                        .e2e("span", "info-icon")
                        .attr("title", manage_tip),
                )
        });
        let row = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(info)
            .children(manage);
        let mut page = vec![section_with_tip(
            "Account",
            "account",
            Some("Your Matrix account identity and device details. Manage account opens your profile settings on your homeserver."),
            vec![row.into_any_element()],
            self.hl("account"),
        )
        .into_any_element()];
        page.extend(self.edit_profile_page(cx));
        page
    }
}

fn device_row(device: &Device) -> impl IntoElement {
    let tag = |text: &str, class: &str, bg: u32| {
        div()
            .px(px(8.0))
            .py(px(1.0))
            .rounded(px(10.0))
            .bg(rgba(bg))
            .text_size(px(0.7 * theme::REM))
            .font_weight(FontWeight::BOLD)
            .child(text.to_uppercase())
            .e2e("span", class)
            .text(text)
    };
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .child(device.name.clone())
                .e2e("span", "device-name")
                .text(device.name.clone()),
        )
        .child(
            div()
                .font_family(theme::MONO)
                .text_size(px(0.75 * theme::REM))
                .text_color(rgb(theme::text_muted()))
                .child(device.id.to_string())
                .e2e("span", "device-id muted")
                .text(device.id.to_string()),
        )
        .children(device.is_current.then(|| {
            div().ml_auto().child(tag(
                "this device",
                "tag",
                theme::alpha(theme::bg_elevated(), 0xff),
            ))
        }))
        .child(if device.verified {
            tag("verified", "tag ok", theme::alpha(theme::ok(), 0x26))
        } else {
            tag("unverified", "tag warn", theme::alpha(theme::warn(), 0x26))
        })
        .e2e("li", "device")
}

/// Whether this device shows the first-run setup after this sign-in (#934). A test harness marks the
/// device set up with `MORPHEUS_E2E_SKIP_ONBOARDING=1`; the setup's own e2e turns that off again.
fn onboarding_due(dir: &std::path::Path) -> bool {
    #[cfg(feature = "e2e")]
    if std::env::var("MORPHEUS_E2E_SKIP_ONBOARDING").is_ok_and(|v| v == "1" || v == "true") {
        return false;
    }
    morpheus_view_model::onboarding::due(dir)
}

impl SettingsView {
    /// The body of `page`.
    fn page_body(&mut self, page: SettingsPage, window: &mut Window, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        match page {
            SettingsPage::Account => self.account_page(cx),
            SettingsPage::Security => self.security_page(cx),
            SettingsPage::Notifications => self.notifications_page(cx),
            SettingsPage::Appearance => self.appearance_page(cx),
            SettingsPage::VoiceVideo => self.voice_page(cx),
            SettingsPage::StreamerMode => self.streamer_page(cx),
            SettingsPage::Bridges => self.bridges_page(cx),
            SettingsPage::Startup => self.startup_page(cx),
            SettingsPage::Help => self.help_page(window, cx),
        }
    }

    /// The page just left, a kept picture over the whole page area that fades out under the new page (#1029). Not for the pages
    /// whose builders change state (Security, Bridges): they go at once.
    fn leaving_page_element(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let (was, drawn, number) = self.leaving_page?;
        if self.scroll_to_highlight || matches!(was, SettingsPage::Security | SettingsPage::Bridges) {
            self.leaving_page = None;
            return None;
        }
        // The fade runs from the first frame the picture is drawn, not from the click: a slow first frame (it builds both pages) must not
        // use the fade up before anything is seen. The picture is taken down once its own fade is over.
        if drawn.is_none() {
            self.leaving_page = Some((was, Some(std::time::Instant::now()), number));
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(crate::motion::EXIT + std::time::Duration::from_millis(90))
                    .await;
                this.update(cx, |_, cx| cx.notify()).ok();
            })
            .detach();
        }
        let body = self.page_body(was, window, cx);
        let column = div()
            .flex_1()
            .min_w_0()
            .max_w(px(1120.0))
            .h_full()
            .flex()
            .flex_col()
            .id("settings-page-ghost")
            .overflow_y_scroll()
            .child(page_header(was))
            .children(body);
        let picture = div().absolute().inset_0().flex().justify_center().child(column);
        Some(
            crate::e2e::ghost(crate::motion::fade_out(
                picture,
                gpui::SharedString::from(format!("settings-page-out-{number}")),
            ))
            .into_any_element(),
        )
    }
}

/// The header of a page: its icon and name.
fn page_header(page: SettingsPage) -> impl IntoElement {
    div()
        .flex()
        .flex_none()
            .items_center()
            .gap(px(8.0))
            .px(px(20.0))
            .py(px(16.0))
            .border_b_1()
            .border_color(theme::fill_elevated())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(icon(page.glyph(), 20.0).text_color(rgb(theme::text())))
                    .child(
                        div()
                            .text_size(px(1.1 * theme::REM))
                            .font_weight(FontWeight::BOLD)
                            .child(t(page.label()))
                            .e2e("h2", "")
                            .text(t(page.label())),
                    ),
            )
            .e2e("header", "settings-header")
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(step) = self.onboarding_step {
            return self.onboarding_panel(step, window, cx);
        }
        if !self.open {
            self.shown_page = None;
            self.fading_page = None;
            self.leaving_page = None;
            return div().into_any_element();
        }
        // Whatever holds the focus has gone from the window (a page switched away from a
        // box that was focused, a popover or menu closed): the focus is then on a handle
        // that is no longer drawn, or on the shell's root, and no key reaches Settings'
        // own Escape. Settings takes it back, for every input and popup at once
        // (#371, #374). Something else drawn (a dialog) keeps the focus it has.
        if let Some(root) = cx
            .try_global::<crate::shell::RootFocus>()
            .map(|r| r.0.clone())
        {
            if window.focused(cx).is_none_or(|held| held == root) {
                window.focus(&self.focus);
            }
            // Once this frame is drawn (not before: it still has what is going): what was
            // focused may be gone from it.
            let mine = self.focus.clone();
            window.defer(cx, move |window, cx| {
                if window
                    .focused(cx)
                    .is_some_and(|held| !root.contains(&held, window))
                {
                    window.focus(&mine);
                }
            });
        }
        if std::mem::take(&mut self.colour_focus_pending) {
            window.focus(&self.colour_focus);
        }
        if self.take_focus {
            self.take_focus = false;
            if self.focus_key || self.flow.is_some() {
                window.focus(&self.focus);
            } else {
                // Settings opens with the search bar ready to type in.
                self.search.read(cx).focus(window);
            }
        }
        if self.focus_key && self.page == SettingsPage::Security && self.flow.is_none() {
            self.focus_key = false;
            self.key_input.read(cx).focus(window);
        }
        let page = self.page;
        if let Some(was) = self.shown_page.filter(|p| *p != page) {
            self.fading_page = Some(page);
            if !crate::motion::reduced() {
                static NUMBER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                self.leaving_page = Some((was, None, NUMBER.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
            }
        }
        if self.leaving_page.is_some_and(|(_, since, _)| since.is_some_and(|since| since.elapsed() > crate::motion::EXIT + std::time::Duration::from_millis(60))) {
            self.leaving_page = None;
        }
        self.shown_page = Some(page);
        let query = self.search.read(cx).value().to_owned();
        let searching = !query.trim().is_empty();
        let found = find_settings(&query, true);
        let cursor = self.result_cursor.min(found.len().saturating_sub(1));
        // The selected row's fill over the sidebar, for text that reads on it.
        let selected_fill =
            crate::view_model::theme::over(theme::bg_selected(), theme::bg_sidebar());
        let mut results: Vec<gpui::AnyElement> = found
            .into_iter()
            .enumerate()
            .map(|(index, entry): (usize, &'static SettingEntry)| {
                let selected = index == cursor;
                let label_colour = if selected {
                    crate::view_model::theme::readable_on(theme::text(), selected_fill)
                } else {
                    theme::text()
                };
                let page_colour = if selected {
                    crate::view_model::theme::readable_on(theme::text_muted(), selected_fill)
                } else {
                    theme::text_muted()
                };
                div()
                    .id(ElementId::from(SharedString::from(format!(
                        "result-{}",
                        entry.anchor
                    ))))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .w_full()
                    .px(px(10.0))
                    .py(px(8.0))
                    .rounded(px(theme::RADIUS_SM))
                    .cursor_pointer()
                    .when(selected, |d| d.bg(rgba(theme::bg_selected())))
                    .when(!selected, |d| d.hover(|s| s.bg(rgba(theme::bg_hover()))))
                    .overflow_hidden()
                    .child(
                        icon(entry.page.glyph(), 18.0)
                            .flex_none()
                            .text_color(rgb(label_colour)),
                    )
                    // The title and the page it is on stack in the rest of the row and wrap
                    // there: a long name never runs past the column.
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .min_w_0()
                                    .text_color(rgb(label_colour))
                                    .child(t(entry.label))
                                    .e2e("span", "settings-result-label")
                                    .attr("title", t(entry.label))
                                    .text(t(entry.label)),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .text_size(px(0.75 * theme::REM))
                                    .text_color(rgb(page_colour))
                                    .child(t(entry.page.label()))
                                    .e2e("span", "settings-result-page muted")
                                    .attr("title", t(entry.page.label()))
                                    .text(t(entry.page.label())),
                            ),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.show_setting(entry, cx)))
                    .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                        if *hovered && this.result_cursor != index {
                            this.result_cursor = index;
                            cx.notify();
                        }
                    }))
                    .e2e(
                        "button",
                        if selected {
                            "settings-result selected"
                        } else {
                            "settings-result"
                        },
                    )
                    .into_any_element()
            })
            .collect();
        if searching && results.is_empty() {
            results
                .push(muted("No setting matches.", "muted settings-no-result").into_any_element());
        }
        let nav = div()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .w(px(220.0))
            .flex_none()
            .h_full()
            .px(px(8.0))
            .py(px(12.0))
            .rounded_tl(px(theme::RADIUS_XL))
            .rounded_bl(px(theme::RADIUS_XL))
            .bg(theme::solid_sidebar())
            .child({
                let (name, image) = self.own.clone();
                let name = if name.is_empty() {
                    self.session
                        .as_ref()
                        .and_then(|s| s.user_id())
                        .map(|id| id.localpart().to_owned())
                        .unwrap_or_default()
                } else {
                    name
                };
                let name = crate::streamer::name(&name);
                div()
                    .id("settings-profile")
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .px(px(10.0))
                    .pt(px(6.0))
                    .pb(px(10.0))
                    .rounded(px(theme::RADIUS_SM))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgba(theme::bg_hover())))
                    .child(crate::media::avatar(image, &name, 40.0, None))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(name.clone())
                                    .e2e("span", "settings-profile-name")
                                    .text(name.clone()),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .text_size(px(0.75 * theme::REM))
                                    .text_color(rgb(theme::text_muted()))
                                    .child(
                                        icon("pencil", 12.0).text_color(rgb(theme::text_muted())),
                                    )
                                    .child(t("Edit profile"))
                                    .e2e("span", "settings-profile-edit")
                                    .text(t("Edit profile")),
                            ),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.stop_video(cx);
                        this.page = SettingsPage::Account;
                        cx.notify();
                    }))
                    .e2e("button", "settings-profile")
            })
            .child(div().mb(px(8.0)).child(self.search.clone()))
            // Rows keep their height; a long list scrolls in the room the sidebar has.
            .when(searching, |nav| {
                nav.child(
                    crate::motion::fade_in(
                    div()
                        .id("settings-results")
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .overflow_y_scroll()
                        .track_scroll(&self.results_scroll)
                        .children(results),
                        "settings-results-in",
                    )
                        .e2e("div", "settings-results")
                        .scrollable(std::rc::Rc::new(crate::e2e::HandleProbe(
                            self.results_scroll.clone(),
                        ))),
                )
            })
            .child(
                div()
                    .id("settings-pages")
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .overflow_y_scroll()
                    .track_scroll(&self.pages_scroll)
                    .children(
                        SettingsPage::listed(true)
                            .into_iter()
                            .filter(|item| !searching && *item != SettingsPage::Account)
                            .map(|item| {
                                let selected = item == page;
                                div()
                                    .id(ElementId::from(SharedString::from(format!(
                                        "nav-{}",
                                        item.label()
                                    ))))
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .w_full()
                                    .px(px(10.0))
                                    .py(px(6.5))
                                    .rounded(px(theme::RADIUS_SM))
                                    .cursor_pointer()
                                    .text_color(crate::motion::eased_colour(
                                        &format!("nav-text-{}", item.label()),
                                        selected,
                                        rgb(theme::text_muted()),
                                        rgb(theme::text()),
                                    ))
                                    .when(selected, |d| d.bg(rgba(theme::bg_selected())))
                                    .hover(|s| {
                                        s.bg(rgba(theme::bg_hover())).text_color(rgb(theme::text()))
                                    })
                                    .child(icon(item.glyph(), 18.0).text_color(crate::motion::eased_colour(
                                        &format!("nav-text-{}", item.label()),
                                        selected,
                                        rgb(theme::text_muted()),
                                        rgb(theme::text()),
                                    )))
                                    .child(t(item.label()))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if item != SettingsPage::VoiceVideo {
                                            this.stop_video(cx);
                                        }
                                        this.page = item;
                                        // A row can't stay hovered when its page goes.
                                        this.toggle_hovered = None;
                                        cx.notify();
                                    }))
                                    .e2e(
                                        "button",
                                        if selected {
                                            "settings-nav-item selected"
                                        } else {
                                            "settings-nav-item"
                                        },
                                    )
                                    .text(t(item.label()))
                            }),
                    )
                    .e2e("div", "settings-pages")
                    .scrollable(std::rc::Rc::new(crate::e2e::HandleProbe(
                        self.pages_scroll.clone(),
                    ))),
            )
            .e2e("nav", "settings-nav");

        if self.scroll_to_highlight {
            if self.scroll_attempts == 0 {
                HIGHLIGHT_TOP.with(|top| top.set(None));
            }
            if let Some(top) = HIGHLIGHT_TOP.with(|top| top.take()) {
                // The section's place is known from the last frame: put it at
                // the top of the page before this one is laid out. The offset
                // is absolute, so the scroll's current one is added back.
                let offset = self.scroll.offset().y + self.scroll.bounds().top() - top;
                self.scroll.set_offset(gpui::point(px(0.0), offset));
                self.scroll_to_highlight = false;
            } else if self.scroll_attempts < 3 {
                // The section will be laid out this frame: draw another to
                // use its place.
                self.scroll_attempts += 1;
                let id = cx.entity().entity_id();
                window.defer(cx, move |_, cx| cx.notify(id));
            } else {
                self.scroll_to_highlight = false;
            }
        }
        WANTED.with(|wanted| {
            wanted.set(if self.scroll_to_highlight {
                self.highlight
            } else {
                None
            })
        });
        let body = self.page_body(page, window, cx);
        let header = page_header(page);
        let ghost = self.leaving_page_element(window, cx);
        let content = div()
            .id("settings-page")
            .flex_1()
            .min_w_0()
            .max_w(px(1120.0))
            .h_full()
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            // A click elsewhere on the page closes an open device list.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.picker_open.take().is_some() {
                        cx.notify();
                    }
                }),
            )
            .child(header)
            .children(body)
            .when(ghost.is_some(), |d| d.occlude());
        // Only the new page fades in: the old page's picture beside it fades out on its own, and must start at the opacity the live
        // page had (a fade over both would start it at nothing and bring it up as it goes, #1029).
        let probe = std::rc::Rc::new(crate::e2e::HandleProbe(self.scroll.clone()));
        let content = if self.fading_page == Some(page) {
            crate::motion::fade_in(content, gpui::SharedString::from(format!("settings-page-in-{page:?}")))
                .e2e("section", "settings-page")
                .scrollable(probe)
                .into_any_element()
        } else {
            content.e2e("section", "settings-page").scrollable(probe).into_any_element()
        };
        let content_area = div()
            .relative()
            .flex_1()
            .min_w_0()
            .flex()
            .justify_center()
            .children(ghost)
            .child(content);
        let this = cx.entity();
        let close_button = crate::dialogs::modal_close(move |_, _, cx| {
            this.update(cx, |this, cx| this.close(cx))
        });
        let panel = div()
            .id("settings")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    if this.colour_open {
                        this.set_colour_open(false, cx);
                    } else if this.resetting_identity {
                        this.cancel_identity_reset(cx);
                    } else if this.confirming {
                        this.cancel_new_key(cx);
                    } else {
                        this.close(cx);
                    }
                }
            }))
            // While it fades out the panel lets clicks through to what is under it (#1029, #1031).
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                if crate::motion::leaving("settings").is_none() {
                    cx.stop_propagation();
                }
            })
            .flex()
            .w_full()
            .h_full()
            .overflow_hidden()
            .rounded(px(theme::RADIUS_XL))
            .bg(theme::solid_chat())
            .relative()
            .shadow_lg()
            .child(nav)
            .child(content_area)
            .child(close_button)
            .e2e("div", "settings")
            .attr("radius", theme::radius_attr(theme::RADIUS_XL));
        crate::motion::fade_in_leaving(
            div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .p(px(24.0))
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x0000008c))
            .when(crate::motion::leaving("settings").is_none(), |d| {
                d.occlude().on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| this.close(cx)),
                )
            })
            .child(panel)
            ,
            "settings-in",
            "settings",
        )
        .e2e("div", "overlay settings-overlay")
        .into_any_element()
    }
}

/// `el` in a box that fades in when it first appears under `key` (a card or a block that shows up after the page was drawn, #1029).
fn fade_any(key: &str, el: gpui::AnyElement) -> gpui::AnyElement {
    crate::motion::fade_in(div().child(el), SharedString::from(key.to_owned())).into_any_element()
}
