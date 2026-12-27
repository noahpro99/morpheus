//! The sign-in screen (`crates/ui/src/components/login.rs`): homeserver,
//! username and password, the error and status lines, the single sign-on
//! button and the way back to a stored account. Signs in through
//! `morpheus_core`; the root view takes the [`Session`] from [`SignedIn`].

use crate::view_model::i18n::t;
use crate::view_model::i18n::ts;
use std::time::Duration;

use gpui::{
    Context, Entity, EventEmitter, FontWeight, IntoElement, Render, SharedString, Task, Window,
    div, prelude::*, px, rgb, svg,
};
use morpheus_core::{Core, DesktopQrState, LoginFlows, LoginRequest, Session};

use crate::e2e::E2eExt as _;
use crate::input::{Changed, Submit, TextInput};
use crate::tab::Tabbable as _;
use crate::icons;
use crate::theme;

/// Quiet time after the last keystroke in the homeserver field before asking
/// that server for its sign-in options.
const PROBE_DEBOUNCE: Duration = Duration::from_millis(600);

/// Signing in worked.
pub struct SignedIn(pub Session);

impl EventEmitter<SignedIn> for Login {}

pub struct Login {
    core: Core,
    homeserver: Entity<TextInput>,
    username: Entity<TextInput>,
    password: Entity<TextInput>,
    /// Newest typing in the homeserver field, to settle its probe.
    typed: u64,
    probed: String,
    flows: Option<Result<LoginFlows, String>>,
    error: Option<String>,
    busy: Option<&'static str>,
    /// An account already on this device (added another from its menu).
    stored: Option<String>,
    scroll: gpui::ScrollHandle,
    qr_state: Option<DesktopQrState>,
    qr_task: Option<Task<()>>,
    /// Where the typed check code (MSC4108) goes while a QR sign-in waits for it.
    qr_check_tx: Option<tokio::sync::mpsc::UnboundedSender<u8>>,
    check_code: Entity<TextInput>,
    /// The "Use username and password" row is open (#768); only matters when the server also offers single sign-on.
    password_open: bool,
    /// Each server pill's own picture (its favicon), once fetched (#818).
    favicons: std::collections::HashMap<String, std::sync::Arc<gpui::Image>>,
    /// The picture the typed server's single sign-on provider lists, with the server it came from (#818).
    sso_icon: Option<(String, std::sync::Arc<gpui::Image>)>,
}

impl Login {
    pub fn new(
        core: Core,
        default_homeserver: &str,
        restore_error: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let homeserver =
            cx.new(|cx| TextInput::new("homeserver", "matrix.org", false, default_homeserver, cx));
        let username = cx.new(|cx| TextInput::new("username", "", false, "", cx));
        let password = cx.new(|cx| TextInput::new("password", "", true, "", cx));
        let check_code = cx.new(|cx| TextInput::new("check-code", "", false, "", cx));
        username.read(cx).focus(window);
        cx.subscribe(&homeserver, |this, _, _: &Changed, cx| {
            this.homeserver_typed(cx)
        })
        .detach();
        for input in [&homeserver, &username, &password] {
            cx.subscribe(input, |this, _, _: &Submit, cx| this.submit(cx))
                .detach();
        }
        cx.subscribe(&check_code, |this, _, _: &Submit, cx| this.submit_check_code(cx))
            .detach();
        let mut this = Self {
            core,
            homeserver,
            username,
            password,
            typed: 0,
            probed: default_homeserver.to_owned(),
            flows: None,
            error: restore_error,
            busy: None,
            stored: None,
            scroll: gpui::ScrollHandle::new(),
            qr_state: None,
            qr_task: None,
            qr_check_tx: None,
            check_code,
            password_open: false,
            favicons: std::collections::HashMap::new(),
            sso_icon: None,
        };
        this.fetch_favicons(cx);
        this.probe(cx);
        this.start_qr(cx);
        this.load_stored(cx);
        this
    }

    /// The person typed the check code the other device shows: it goes to the waiting QR sign-in.
    fn submit_check_code(&mut self, cx: &mut Context<Self>) {
        let typed = self.check_code.read(cx).value().trim().to_owned();
        match (typed.parse::<u8>(), &self.qr_check_tx) {
            (Ok(code), Some(tx)) => {
                let _ = tx.send(code);
                self.qr_state = Some(DesktopQrState::EstablishingSecureChannel { check_code: String::new() });
            }
            _ => self.error = Some(t("Enter the code shown on your other device")),
        }
        cx.notify();
    }

    /// Show the QR code for the typed homeserver (#745, #812): always, beside the form. A server that cannot do it (no OAuth) leaves a note instead.
    pub fn start_qr(&mut self, cx: &mut Context<Self>) {
        self.qr_state = None;
        self.qr_task = None;
        if self.homeserver.read(cx).text().trim().is_empty() {
            self.qr_state = Some(DesktopQrState::Error(String::new()));
            cx.notify();
            return;
        }
        let (future, mut rx, check_tx) = self
            .core
            .start_desktop_qr_login(self.homeserver.read(cx).text());
        self.qr_check_tx = Some(check_tx);
        self.qr_task = Some(cx.spawn(async move |this, cx| {
            let mut future = std::pin::pin!(future);
            let mut rx_open = true;
            loop {
                tokio::select! {
                    msg = rx.recv(), if rx_open => {
                        match msg {
                            Some(state) => {
                                let alive = this.update(cx, |this, cx| {
                                    this.qr_state = Some(state);
                                    cx.notify();
                                }).is_ok();
                                if !alive {
                                    break;
                                }
                            }
                            None => {
                                rx_open = false;
                            }
                        }
                    }
                    res = &mut future => {
                        this.update(cx, |this, cx| {
                            match res {
                                Ok(session) => {
                                    this.busy = None;
                                    cx.emit(SignedIn(session));
                                }
                                Err(err) => {
                                    if !matches!(this.qr_state, Some(DesktopQrState::Error(_))) {
                                        this.qr_state = Some(DesktopQrState::Error(err.to_string()));
                                    }
                                }
                            }
                            cx.notify();
                        }).ok();
                        break;
                    }
                }
            }
        }));
        cx.notify();
    }

    fn load_stored(&mut self, cx: &mut Context<Self>) {
        let accounts = self.core.accounts();
        cx.spawn(async move |this, cx| {
            let accounts = accounts.await.unwrap_or_default();
            let stored = accounts
                .into_iter()
                .find(|account| account.active)
                .map(|account| account.user_id.to_string());
            this.update(cx, |this, cx| {
                this.stored = stored;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The pills' own pictures: each server's favicon, when it has one (#818).
    fn fetch_favicons(&mut self, cx: &mut Context<Self>) {
        for server in crate::view_model::sign_in::SERVERS.iter().copied() {
            let fetching = self.core.server_favicon(server.to_owned());
            cx.spawn(async move |this, cx| {
                let image = fetching.await.ok().flatten().and_then(|bytes| picture_of(&bytes));
                if let Some(image) = image {
                    this.update(cx, |this, cx| {
                        this.favicons.insert(server.to_owned(), image);
                        cx.notify();
                    })
                    .ok();
                }
            })
            .detach();
        }
    }

    /// The typed server's single sign-on provider's picture, when it lists one (#818).
    fn fetch_sso_icon(&mut self, server: String, cx: &mut Context<Self>) {
        let fetching = self.core.login_provider_icon(server.clone());
        cx.spawn(async move |this, cx| {
            let image = fetching.await.ok().flatten().and_then(|bytes| picture_of(&bytes));
            this.update(cx, |this, cx| {
                if this.probed == server {
                    this.sso_icon = image.map(|image| (server, image));
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Ask the server what it supports.
    fn probe(&mut self, cx: &mut Context<Self>) {
        let server = self.probed.clone();
        self.flows = None;
        let core = self.core.clone();
        cx.spawn(async move |this, cx| {
            let found = if server.trim().is_empty() {
                Ok(LoginFlows::default())
            } else {
                core.login_flows(server.clone()).await.map_err(|err| {
                    crate::view_model::i18n::tf(
                        "Could not reach %{server}: %{err}",
                        &[("server", server.trim()), ("err", &err.to_string())],
                    )
                })
            };
            this.update(cx, |this, cx| {
                if this.probed == server {
                    let sso = matches!(&found, Ok(flows) if flows.sso);
                    this.flows = Some(found);
                    this.sso_icon = None;
                    if sso {
                        this.fetch_sso_icon(server.clone(), cx);
                    }
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn homeserver_typed(&mut self, cx: &mut Context<Self>) {
        self.typed += 1;
        // A different server: its flows are unknown until it answers, and the screen shows the single sign-on layout meanwhile (#812),
        // not the previous server's fields.
        if self.homeserver.read(cx).value() != self.probed {
            self.flows = None;
            cx.notify();
        }
        let stamp = self.typed;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PROBE_DEBOUNCE).await;
            this.update(cx, |this, cx| {
                let value = this.homeserver.read(cx).value().to_owned();
                if this.typed == stamp && (this.probed != value || this.flows.is_none()) {
                    let changed = this.probed != value;
                    this.probed = value;
                    this.probe(cx);
                    if changed {
                        this.start_qr(cx);
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    fn finish(&mut self, result: Result<Session, String>, cx: &mut Context<Self>) {
        self.busy = None;
        match result {
            Ok(session) => cx.emit(SignedIn(session)),
            Err(message) => self.error = Some(message),
        }
        cx.notify();
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        if self.busy.is_some() {
            return;
        }
        self.busy = Some(ts("Signing in…"));
        self.error = None;
        let request = LoginRequest {
            homeserver: self.homeserver.read(cx).value().to_owned(),
            username: self.username.read(cx).value().to_owned(),
            password: self.password.read(cx).value().to_owned(),
        };
        let signing_in = self.core.login(request);
        cx.spawn(async move |this, cx| {
            let result = signing_in.await.map_err(|err| err.to_string());
            this.update(cx, |this, cx| this.finish(result, cx)).ok();
        })
        .detach();
        cx.notify();
    }

    /// A server with single sign-on that turned out not to support it: say so and open the username and password section.
    fn finish_sso(&mut self, result: Result<Session, String>, cx: &mut Context<Self>) {
        if let Err(message) = &result
            && crate::view_model::sign_in::is_sso_unsupported(message)
        {
            self.password_open = true;
        }
        self.finish(result, cx);
    }

    /// Pick a server pill: it fills the homeserver input and the server is asked for its sign-in options.
    fn pick_server(&mut self, server: &str, cx: &mut Context<Self>) {
        // Clicking the selected pill again deselects it (#812).
        let value = crate::view_model::sign_in::pill_clicked(self.homeserver.read(cx).value(), server);
        self.homeserver.update(cx, |input, cx| input.set_value(&value, cx));
        self.password_open = false;
        self.error = None;
        self.homeserver_typed(cx);
        cx.notify();
    }

    /// Create an account with the typed username and password.
    fn create_account(&mut self, cx: &mut Context<Self>) {
        if self.busy.is_some() {
            return;
        }
        let username = self.username.read(cx).value().to_owned();
        let password = self.password.read(cx).value().to_owned();
        if username.trim().is_empty() || password.is_empty() {
            self.error = Some(ts("Type a username and password to create an account.").to_owned());
            cx.notify();
            return;
        }
        self.busy = Some(ts("Creating your account…"));
        self.error = None;
        let creating = self.core.register(LoginRequest {
            homeserver: self.homeserver.read(cx).value().to_owned(),
            username,
            password,
        });
        cx.spawn(async move |this, cx| {
            let result = creating.await.map_err(|err| err.to_string());
            this.update(cx, |this, cx| this.finish(result, cx)).ok();
        })
        .detach();
        cx.notify();
    }

    fn sso(&mut self, cx: &mut Context<Self>) {
        if self.busy.is_some() || self.flows.is_none() {
            return;
        }
        self.busy = Some(ts("Finish signing in in your browser…"));
        self.error = None;
        let signing_in = self
            .core
            .login_sso(self.homeserver.read(cx).value().to_owned(), None);
        cx.spawn(async move |this, cx| {
            let result = signing_in.await.map_err(|err| err.to_string());
            this.update(cx, |this, cx| this.finish_sso(result, cx)).ok();
        })
        .detach();
        cx.notify();
    }

    fn back(&mut self, cx: &mut Context<Self>) {
        let restoring = self.core.restore_session();
        cx.spawn(async move |this, cx| {
            let result = restoring.await;
            this.update(cx, |this, cx| match result {
                Ok(Some(session)) => cx.emit(SignedIn(session)),
                Ok(None) => {}
                Err(err) => {
                    this.error = Some(err.to_string());
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }
}

fn button(label: impl Into<SharedString>, primary: bool, busy: bool) -> gpui::Stateful<gpui::Div> {
    button_with_icon(label, None, primary, busy)
}

/// [`button`] with a glyph (a name of `icons`) before its label (#812); it takes the label's colour, so it keeps its contrast on the fill.
fn button_with_icon(label: impl Into<SharedString>, glyph: Option<&str>, primary: bool, busy: bool) -> gpui::Stateful<gpui::Div> {
    button_with_picture(label, glyph, None, primary, busy)
}

/// [`button_with_icon`] wearing a picture in place of the glyph when it has one (#818).
fn button_with_picture(
    label: impl Into<SharedString>,
    glyph: Option<&str>,
    picture: Option<std::sync::Arc<gpui::Image>>,
    primary: bool,
    busy: bool,
) -> gpui::Stateful<gpui::Div> {
    let label: SharedString = label.into();
    let shown: SharedString = t(&label).into();
    div()
        .id(label.clone())
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .p(px(12.0))
        .rounded(px(theme::RADIUS))
        .font_weight(FontWeight::SEMIBOLD)
        .when(busy, |d| d.opacity(0.6))
        .when(!busy, |d| d.cursor_pointer())
        .bg(rgb(if primary {
            theme::accent_solid()
        } else {
            theme::bg_input()
        }))
        .children(match picture {
            Some(picture) => Some(gpui::img(picture).size(px(16.0)).flex_none().opacity(crate::motion::arrived(&format!("login-button-picture-{shown}"))).into_any_element()),
            None => glyph.map(|glyph| icons::icon_inherit(glyph, 16.0).into_any_element()),
        })
        .child(shown)
        .tabbable()
}

/// The server pills under the homeserver input (#768): the shared list, the one that is typed selected.
fn server_pills(
    selected: Option<usize>,
    favicons: &std::collections::HashMap<String, std::sync::Arc<gpui::Image>>,
    cx: &mut Context<Login>,
) -> impl IntoElement {
    let mut row = div().w_full().flex().flex_row().flex_wrap().gap(px(8.0));
    for (i, server) in crate::view_model::sign_in::SERVERS.iter().enumerate() {
        let chosen = selected == Some(i);
        let pill = div()
            .id(("server-pill", i))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .px(px(12.0))
            .py(px(6.0))
            .rounded_full()
            .text_size(px(0.8125 * theme::REM))
            .font_weight(FontWeight::SEMIBOLD)
            .cursor_pointer()
            .bg(rgb(if chosen { theme::accent_solid() } else { theme::bg_input() }))
            .text_color(rgb(if chosen { theme::on_accent_solid() } else { theme::text_muted() }))
            .child(match favicons.get(*server) {
                Some(picture) => gpui::img(picture.clone()).size(px(14.0)).flex_none().opacity(crate::motion::arrived(&format!("login-favicon-{server}"))).into_any_element(),
                None => icons::icon_inherit("globe", 14.0).into_any_element(),
            })
            .child(*server)
            .on_click(cx.listener(move |this, _, _, cx| this.pick_server(server, cx)))
            .tabbable()
            .e2e("button", if chosen { "server-pill selected" } else { "server-pill" })
            .attr("aria-pressed", chosen.to_string())
            .attr("data-picture", favicons.contains_key(*server).to_string())
            .text(*server);
        row = row.child(pill);
    }
    row
}

/// The caption under the QR code, with the QR glyph (#812).
fn qr_caption() -> impl IntoElement {
    let text = t("Scan with your Morpheus phone app");
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .text_color(rgb(theme::text_muted()))
        .text_size(px(0.9 * theme::REM))
        .child(icons::icon("qr-code", 18.0))
        .child(text.clone())
        .e2e("p", "qr-caption")
        .text(text)
}

/// A labelled field with its glyph (#812) before the box; `class` tags the row for tests.
fn label(text: &str, glyph: &str, class: &str, field: Entity<TextInput>) -> impl IntoElement {
    label_at(text, glyph, class, field, 1.0)
}

/// [`label`] drawn at `alpha` (fields that arrive late fade in, #1029).
fn label_at(text: &str, glyph: &str, class: &str, field: Entity<TextInput>, alpha: f32) -> impl IntoElement {
    let text = t(text);
    let text = text.as_str();
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .text_size(px(0.75 * theme::REM))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(theme::text_muted()))
        .opacity(alpha)
        .child(text.to_uppercase())
        .child(
            div()
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .text_size(px(theme::REM))
                .text_color(rgb(theme::text()))
                .child(icons::icon(glyph, 18.0))
                .child(div().flex_1().child(field)),
        )
        .e2e("label", class)
        .text(text)
}

impl Render for Login {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let fallback = LoginFlows {
            password: true,
            sso: false,
        };
        let (flows, probe_error) = match &self.flows {
            Some(Ok(found)) => (found.clone(), None),
            Some(Err(err)) => (fallback, Some(err.clone())),
            None => (fallback, None),
        };
        let probing = self.flows.is_none();
        let busy = self.busy.is_some();
        let mut form = div()
            .w(px(420.0))
            .p(px(32.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .rounded(px(16.0))
            .bg(theme::fill_sidebar())
            // The Morpheus mark (#768): the app's own logo, not a generic icon.
            .child(
                div()
                    .child(
                        svg()
                            .path("logo.svg")
                            .size(px(48.0))
                            .text_color(rgb(theme::accent())),
                    )
                    .e2e("img", "logo")
                    .attr("data-asset", "logo.svg"),
            )
            .child(
                div()
                    .font_family("Unbounded")
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(1.5 * theme::REM))
                    .child(t("Welcome back"))
                    .e2e("h1", "")
                    .attr("data-font", "Unbounded")
                    .text(t("Welcome back")),
            )
            .child(
                div()
                    .text_color(rgb(theme::text_muted()))
                    .child(t("Sign in to your Matrix account"))
                    .e2e("p", "muted")
                    .text(t("Sign in to your Matrix account")),
            )
            .child(label("Homeserver", "globe", "field-homeserver", self.homeserver.clone()))
            .child(server_pills(
                crate::view_model::sign_in::selected_server(self.homeserver.read(cx).value()),
                &self.favicons.clone(),
                cx,
            ));
        // Until the server's flows are known the single sign-on layout shows, never the password fields (#812).
        let known = self.flows.as_ref().map(|found| match found {
            Ok(found) => (found.password, found.sso),
            Err(_) => (true, false),
        });
        let server = self.homeserver.read(cx).value().to_owned();
        let shown = crate::view_model::sign_in::flows_layout(&server, known, self.password_open);
        // What the server's flows add arrives with a fade once they are known (#1029).
        let flows_in = crate::motion::arrives_late("login-password-fields", shown.password_fields);
        let sso_in = crate::motion::arrives_late("login-sso-button", shown.sso_button);
        let toggle_in = crate::motion::arrives_late("login-password-toggle", shown.password_toggle);
        let back_in = crate::motion::arrives_late("login-back-to-account", self.stored.is_some());
        if shown.password_fields {
            form = form
                .child(label_at("Username or email", "user", "field-username", self.username.clone(), flows_in))
                .child(label_at("Password", "lock", "field-password", self.password.clone(), flows_in));
        }
        // The QR code (#745), always beside the form (below it when the window is narrow); a server without QR sign-in says so.
        let mut qr_card = div()
            .w(px(320.0))
            .p(px(32.0))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(16.0))
            .rounded(px(16.0))
            .bg(theme::fill_sidebar());
        {
            let qr_section = match &self.qr_state {
                Some(DesktopQrState::QrReady {
                    width,
                    dark,
                    check_code,
                    data,
                }) => {
                    let w = *width;
                    let qr_hex: String = data.iter().map(|b| format!("{b:02x}")).collect(); // what the test scans
                    let dark_cells = dark.clone();
                    let mut section = div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(12.0))
                        .my(px(8.0))
                        .child(
                            div()
                                .size(px(200.0))
                                .rounded(px(theme::RADIUS))
                                .bg(rgb(0xffffff)) // fixed: QR background
                                .overflow_hidden()
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    gpui::canvas(
                                        |_, _, _| {},
                                        move |bounds, _, window, _| {
                                            window.paint_quad(gpui::fill(
                                                bounds,
                                                gpui::rgb(0xffffff), // fixed: QR canvas background
                                            ));
                                            if w == 0 {
                                                return;
                                            }
                                            let cell_w = bounds.size.width / (w as f32);
                                            let cell_h = bounds.size.height / (w as f32);
                                            for y in 0..w {
                                                for x in 0..w {
                                                    if dark_cells
                                                        .get(y * w + x)
                                                        .copied()
                                                        .unwrap_or(false)
                                                    {
                                                        let cell_bounds = gpui::Bounds::new(
                                                            gpui::point(
                                                                bounds.origin.x + cell_w * (x as f32),
                                                                bounds.origin.y + cell_h * (y as f32),
                                                            ),
                                                            gpui::size(cell_w, cell_h),
                                                        );
                                                        window.paint_quad(gpui::fill(
                                                            cell_bounds,
                                                            gpui::rgb(0x000000), // fixed: QR cell
                                                        ));
                                                    }
                                                }
                                            }
                                        },
                                    )
                                    .size_full(),
                                )
                                .e2e("card", "qr-code")
                                .attr("data-bytes", qr_hex),
                        )
                        .child(
                            qr_caption(),
                        );
                    if !check_code.is_empty() {
                        section = section.child(
                            crate::motion::fade_in(
                            div()
                                .text_color(rgb(theme::text()))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(1.0 * theme::REM))
                                .child(crate::view_model::i18n::tf(
                                    "Confirm code on your phone: %{code}",
                                    &[("code", check_code)],
                                )),
                            "login-qr-check-code-in",
                            )
                                .e2e("p", "qr-check-code")
                                .text(crate::view_model::i18n::tf(
                                    "Confirm code on your phone: %{code}",
                                    &[("code", check_code)],
                                )),
                        );
                    }
                    section.into_any_element()
                }
                Some(DesktopQrState::EstablishingSecureChannel { check_code }) => {
                    let text = if check_code.is_empty() {
                        t("Confirm code on your phone…")
                    } else {
                        crate::view_model::i18n::tf(
                            "Confirm code on your phone: %{code}",
                            &[("code", check_code)],
                        )
                    };
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(12.0))
                        .my(px(16.0))
                        .child(
                            div()
                                .text_color(rgb(theme::text()))
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(1.1 * theme::REM))
                                .child(text.clone())
                                .e2e("p", "qr-check-code")
                                .text(text),
                        )
                        .into_any_element()
                }
                Some(DesktopQrState::CheckCodeNeeded) => div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(12.0))
                    .my(px(16.0))
                    .child(label("Enter the code shown on your other device", "key", "field-check-code", self.check_code.clone()))
                    .e2e("div", "qr-check-code-entry")
                    .into_any_element(),
                Some(DesktopQrState::Done) => div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(8.0))
                    .my(px(16.0))
                    .child(
                        div()
                            .text_color(rgb(theme::text_muted()))
                            .text_size(px(0.9 * theme::REM))
                            .child(t("Signing in…"))
                            .e2e("p", "muted status")
                            .text(t("Signing in…")),
                    )
                    .into_any_element(),
                Some(DesktopQrState::Error(_)) => div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(8.0))
                    .my(px(12.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .text_color(rgb(theme::text_muted()))
                            .text_size(px(0.9 * theme::REM))
                            .child(icons::icon("qr-code", 18.0))
                            .child(t("QR sign-in is not available on this server"))
                            .e2e("p", "qr-unavailable")
                            .text(t("QR sign-in is not available on this server")),
                    )
                    .child(
                        button("Try again", true, false)
                            .on_click(cx.listener(|this, _, _, cx| this.start_qr(cx)))
                            .e2e("button", "retry")
                            .attr("type", "button")
                            .text(t("Try again")),
                    )
                    .into_any_element(),
                None => div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(12.0))
                    .my(px(8.0))
                    .child(
                        div()
                            .size(px(200.0))
                            .rounded(px(theme::RADIUS))
                            .bg(rgb(theme::bg_input()))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                div()
                                    .text_color(rgb(theme::text_muted()))
                                    .text_size(px(0.9 * theme::REM))
                                    .child(t("Generating QR code…")),
                            )
                            .e2e("card", "qr-code-placeholder"),
                    )
                    .child(
                        qr_caption(),
                    )
                    .into_any_element(),
            };
            // Each state of the QR section fades in as the state changes (#1029).
            let state_name = match &self.qr_state {
                Some(DesktopQrState::QrReady { .. }) => "ready",
                Some(DesktopQrState::EstablishingSecureChannel { .. }) => "establishing",
                Some(DesktopQrState::CheckCodeNeeded) => "check-code",
                Some(DesktopQrState::Done) => "done",
                Some(DesktopQrState::Error(_)) => "error",
                None => "none",
            };
            qr_card = qr_card.child(crate::motion::fade_in(
                div().w_full().flex().flex_col().items_center().child(qr_section),
                gpui::SharedString::from(format!("login-qr-{state_name}")),
            ));
        }
        let message = self.error.clone().or(probe_error).map(|m| t(&m));
        if let Some(message) = message {
            form = form.child(
                crate::motion::fade_in(
                    div()
                        .text_color(rgb(theme::danger()))
                        .text_size(px(0.9 * theme::REM))
                        .child(message.clone()),
                    "login-error-in",
                )
                    .e2e("p", "error")
                    .text(message),
            );
        }
        if let Some(status) = self.busy {
            let status = t(status);
            form = form.child(
                crate::motion::fade_in(
                    div()
                        .text_color(rgb(theme::text_muted()))
                        .child(status.clone()),
                    "login-busy-in",
                )
                    .e2e("p", "muted status")
                    .text(status),
            );
        }
        // Single sign-on is the one primary button when the server offers it (#768); the password row and fields follow it.
        if shown.sso_button {
            form = form.child(
                button_with_picture(
                    "Single sign-on",
                    Some("key"),
                    self.sso_icon.as_ref().filter(|(server, _)| *server == self.probed).map(|(_, picture)| picture.clone()),
                    true,
                    busy || shown.sso_loading,
                )
                    .opacity(sso_in)
                    .on_click(cx.listener(|this, _, _, cx| this.sso(cx)))
                    .e2e("button", "primary sso")
                    .attr("type", "button")
                    .attr("data-picture", self.sso_icon.as_ref().is_some_and(|(server, _)| *server == self.probed).to_string())
                    .attr("disabled", (busy || shown.sso_loading).to_string())
                    .text(t("Single sign-on")),
            );
        }
        if shown.password_toggle {
            let open = self.password_open;
            form = form.child(
                div()
                    .id("password-toggle")
                    .opacity(toggle_in)
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_center()
                    .gap(px(6.0))
                    .py(px(6.0))
                    .cursor_pointer()
                    .text_color(rgb(theme::text_muted()))
                    .child(icons::icon("user", 14.0))
                    .child(t("Use username and password"))
                    .child(icons::icon(if open { "chevron-up" } else { "chevron-down" }, 14.0))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.password_open = !this.password_open;
                        cx.notify();
                    }))
                    .tabbable()
                    .e2e("button", "password-toggle")
                    .attr("aria-expanded", open.to_string())
                    .text(t("Use username and password")),
            );
        }
        if shown.password_fields {
            form = form.child(
                button("Sign in", !shown.sso_button, busy)
                    .opacity(flows_in)
                    .mt(px(8.0))
                    .on_click(cx.listener(|this, _, _, cx| this.submit(cx)))
                    .e2e("button", if shown.sso_button { "secondary" } else { "" })
                    .attr("type", "submit")
                    .attr("disabled", busy.to_string())
                    .text(t("Sign in")),
            );
            // Registration on this server (#768); a server with it off says so when this is pressed.
            form = form.child(
                button_with_icon("Create account", Some("user-plus"), false, busy)
                    .opacity(flows_in)
                    .on_click(cx.listener(|this, _, _, cx| this.create_account(cx)))
                    .e2e("button", "secondary create-account")
                    .attr("type", "button")
                    .text(t("Create account")),
            );
        }
        if let Some(account) = self.stored.clone() {
            let text = crate::view_model::i18n::tf("Back to %{account}", &[("account", &account)]);
            form = form.child(
                button(text.clone(), false, busy)
                    .opacity(back_in)
                    .on_click(cx.listener(|this, _, _, cx| this.back(cx)))
                    .e2e("button", "secondary back-to-account")
                    .attr("type", "button")
                    .text(text),
            );
        }
        if probing {
            form = form.child(
                crate::motion::fade_in(
                    div()
                        .text_color(rgb(theme::text_muted()))
                        .child(t("Checking sign-in options…")),
                    "login-probing-in",
                )
                    .e2e("p", "muted status")
                    .text(t("Checking sign-in options…")),
            );
        }
        if !probing && !flows.password && !flows.sso && !server.trim().is_empty() {
            let text = t("This server offers no sign-in method Morpheus supports yet.");
            form = form.child(
                crate::motion::fade_in(
                    div()
                        .text_color(rgb(theme::danger()))
                        .child(text.clone()),
                    "login-no-method-in",
                )
                    .e2e("p", "error")
                    .text(text),
            );
        }
        // Scrolls when the card is taller than the window; the inner box centres it
        // while it fits and grows with it when it does not.
        div()
            .id("login-scroll")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .bg(theme::fill_rail())
            .child(
                div()
                    .min_h_full()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .py(px(16.0))
                    .flex_row()
                    .flex_wrap()
                    .gap(px(16.0))
                    .child(form.flex_none().e2e("form", "card login"))
                    .child(qr_card.flex_none().e2e("div", "qr-card")),
            )
            .e2e("main", "centered")
            .scrollable(std::rc::Rc::new(crate::e2e::HandleProbe(
                self.scroll.clone(),
            )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{TestAppContext, point, size};

    #[gpui::test]
    fn login_qr_state_transitions_and_modes(cx: &mut TestAppContext) {
        let test_dir = std::env::temp_dir().join(format!("morpheus-login-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&test_dir);
        let core = Core::new(&test_dir).unwrap();
        let (login, cx) = cx.add_window_view(|window, cx| {
            Login::new(core, "matrix.org", None, window, cx)
        });
        cx.run_until_parked();

        // 1. The QR code is always on (#812): it starts with the screen.
        login.read_with(cx, |this, _| {
            assert!(this.qr_task.is_some());
        });

        // 3. Test QrReady state
        login.update(cx, |this, cx| {
            this.qr_state = Some(DesktopQrState::QrReady {
                width: 21,
                dark: vec![true; 21 * 21],
                data: vec![0; 10],
                check_code: String::new(),
            });
            cx.notify();
        });

        cx.draw(
            point(px(0.0), px(0.0)),
            size(px(800.0), px(600.0)),
            |_, _| div(),
        );

        // 4. Test EstablishingSecureChannel state
        login.update(cx, |this, cx| {
            this.qr_state = Some(DesktopQrState::EstablishingSecureChannel {
                check_code: "123-456".to_string(),
            });
            cx.notify();
        });

        cx.draw(
            point(px(0.0), px(0.0)),
            size(px(800.0), px(600.0)),
            |_, _| div(),
        );

        // 5. Test Done state
        login.update(cx, |this, cx| {
            this.qr_state = Some(DesktopQrState::Done);
            cx.notify();
        });

        cx.draw(
            point(px(0.0), px(0.0)),
            size(px(800.0), px(600.0)),
            |_, _| div(),
        );

        // 6. Test Error state
        login.update(cx, |this, cx| {
            this.qr_state = Some(DesktopQrState::Error("QR login failed".to_string()));
            cx.notify();
        });

        cx.draw(
            point(px(0.0), px(0.0)),
            size(px(800.0), px(600.0)),
            |_, _| div(),
        );

        let _ = std::fs::remove_dir_all(&test_dir);
    }
}

/// A picture the server gave (a PNG, an icon, a JPEG...), ready to draw; none when it is not one gpui can show.
fn picture_of(bytes: &[u8]) -> Option<std::sync::Arc<gpui::Image>> {
    let format = match image::guess_format(bytes).ok()? {
        image::ImageFormat::Png => gpui::ImageFormat::Png,
        image::ImageFormat::Jpeg => gpui::ImageFormat::Jpeg,
        image::ImageFormat::Gif => gpui::ImageFormat::Gif,
        image::ImageFormat::WebP => gpui::ImageFormat::Webp,
        _ => return None,
    };
    Some(std::sync::Arc::new(gpui::Image::from_bytes(format, bytes.to_vec())))
}
