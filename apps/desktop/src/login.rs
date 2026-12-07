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
    qr_mode: bool,
    qr_state: Option<DesktopQrState>,
    qr_task: Option<Task<()>>,
    /// Where the typed check code (MSC4108) goes while a QR sign-in waits for it.
    qr_check_tx: Option<tokio::sync::mpsc::UnboundedSender<u8>>,
    check_code: Entity<TextInput>,
    /// The "Use username and password" row is open (#768); only matters when the server also offers single sign-on.
    password_open: bool,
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
            qr_mode: false,
            qr_state: None,
            qr_task: None,
            qr_check_tx: None,
            check_code,
            password_open: false,
        };
        this.probe(cx);
        this.load_stored(cx);
        this
    }

    pub fn set_qr_mode(&mut self, qr_mode: bool, cx: &mut Context<Self>) {
        if self.qr_mode == qr_mode {
            return;
        }
        self.qr_mode = qr_mode;
        if qr_mode {
            self.start_qr(cx);
        } else {
            self.qr_task = None;
            self.qr_state = None;
        }
        cx.notify();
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

    pub fn start_qr(&mut self, cx: &mut Context<Self>) {
        self.qr_state = None;
        self.error = None;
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
                                    if let DesktopQrState::Error(err) = &state {
                                        this.error = Some(err.clone());
                                    }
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
                                    this.error = Some(err.to_string());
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
                    this.flows = Some(found);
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
        let stamp = self.typed;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PROBE_DEBOUNCE).await;
            this.update(cx, |this, cx| {
                let value = this.homeserver.read(cx).value().to_owned();
                if this.typed == stamp && this.probed != value {
                    this.probed = value;
                    this.probe(cx);
                    if this.qr_mode {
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
        self.homeserver.update(cx, |input, cx| input.set_value(server, cx));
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
        if self.busy.is_some() {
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
    let label: SharedString = label.into();
    let shown: SharedString = t(&label).into();
    div()
        .id(label.clone())
        .flex()
        .justify_center()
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
        .child(shown)
        .tabbable()
}

/// The server pills under the homeserver input (#768): the shared list, the one that is typed selected.
fn server_pills(selected: Option<usize>, cx: &mut Context<Login>) -> impl IntoElement {
    let mut row = div().w_full().flex().flex_row().flex_wrap().gap(px(8.0));
    for (i, server) in crate::view_model::sign_in::SERVERS.iter().enumerate() {
        let chosen = selected == Some(i);
        let pill = div()
            .id(("server-pill", i))
            .px(px(12.0))
            .py(px(6.0))
            .rounded_full()
            .text_size(px(0.8125 * theme::REM))
            .font_weight(FontWeight::SEMIBOLD)
            .cursor_pointer()
            .bg(rgb(if chosen { theme::accent_solid() } else { theme::bg_input() }))
            .text_color(rgb(if chosen { theme::on_accent_solid() } else { theme::text_muted() }))
            .child(*server)
            .on_click(cx.listener(move |this, _, _, cx| this.pick_server(server, cx)))
            .tabbable()
            .e2e("button", if chosen { "server-pill selected" } else { "server-pill" })
            .attr("aria-pressed", chosen.to_string())
            .text(*server);
        row = row.child(pill);
    }
    row
}

fn label(text: &str, field: Entity<TextInput>) -> impl IntoElement {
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
        .child(text.to_uppercase())
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .text_size(px(theme::REM))
                .text_color(rgb(theme::text()))
                .child(field),
        )
        .e2e("label", "")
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

        let mode_tab = |label: String, active: bool, id: &'static str| {
            div()
                .id(id)
                .flex_1()
                .flex()
                .justify_center()
                .py(px(8.0))
                .rounded(px(theme::RADIUS))
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(0.875 * theme::REM))
                .cursor_pointer()
                .when(active, |d| {
                    d.bg(rgb(theme::accent_solid()))
                        .text_color(rgb(theme::on_accent_solid()))
                })
                .when(!active, |d| {
                    d.bg(rgb(theme::bg_input()))
                        .text_color(rgb(theme::text_muted()))
                })
                .tabbable()
                .child(label)
        };

        let mode_toggle = div()
            .flex()
            .flex_row()
            .gap(px(8.0))
            .w_full()
            .child(
                mode_tab(t("Password"), !self.qr_mode, "tab-password")
                    .on_click(cx.listener(|this, _, _, cx| this.set_qr_mode(false, cx)))
                    .e2e("button", "tab tab-password")
                    .text(t("Password")),
            )
            .child(
                mode_tab(t("QR Code"), self.qr_mode, "tab-qr")
                    .on_click(cx.listener(|this, _, _, cx| this.set_qr_mode(true, cx)))
                    .e2e("button", "tab tab-qr")
                    .text(t("QR Code")),
            );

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
            .child(mode_toggle)
            .child(label("Homeserver", self.homeserver.clone()))
            .child(server_pills(
                crate::view_model::sign_in::selected_server(self.homeserver.read(cx).value()),
                cx,
            ));
        let shown = crate::view_model::sign_in::layout(flows.password, flows.sso, self.password_open);
        if shown.password_fields && !self.qr_mode {
            form = form
                .child(label("Username or email", self.username.clone()))
                .child(label("Password", self.password.clone()));
        }
        if self.qr_mode {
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
                            div()
                                .text_color(rgb(theme::text_muted()))
                                .text_size(px(0.9 * theme::REM))
                                .child(t("Scan with your Morpheus phone app"))
                                .e2e("p", "qr-caption")
                                .text(t("Scan with your Morpheus phone app")),
                        );
                    if !check_code.is_empty() {
                        section = section.child(
                            div()
                                .text_color(rgb(theme::text()))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(1.0 * theme::REM))
                                .child(crate::view_model::i18n::tf(
                                    "Confirm code on your phone: %{code}",
                                    &[("code", check_code)],
                                ))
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
                    .child(label("Enter the code shown on your other device", self.check_code.clone()))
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
                        div()
                            .text_color(rgb(theme::text_muted()))
                            .text_size(px(0.9 * theme::REM))
                            .child(t("Scan with your Morpheus phone app"))
                            .e2e("p", "qr-caption")
                            .text(t("Scan with your Morpheus phone app")),
                    )
                    .into_any_element(),
            };
            form = form.child(qr_section);
        }
        let message = self.error.clone().or(probe_error).map(|m| t(&m));
        if let Some(message) = message {
            form = form.child(
                div()
                    .text_color(rgb(theme::danger()))
                    .text_size(px(0.9 * theme::REM))
                    .child(message.clone())
                    .e2e("p", "error")
                    .text(message),
            );
        }
        if let Some(status) = self.busy {
            let status = t(status);
            form = form.child(
                div()
                    .text_color(rgb(theme::text_muted()))
                    .child(status.clone())
                    .e2e("p", "muted status")
                    .text(status),
            );
        }
        // Single sign-on is the one primary button when the server offers it (#768); the password row and fields follow it.
        if shown.sso_button && !self.qr_mode {
            form = form.child(
                button("Single sign-on", true, busy)
                    .on_click(cx.listener(|this, _, _, cx| this.sso(cx)))
                    .e2e("button", "primary sso")
                    .attr("type", "button")
                    .text(t("Single sign-on")),
            );
        }
        if shown.password_toggle && !self.qr_mode {
            let open = self.password_open;
            form = form.child(
                div()
                    .id("password-toggle")
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_center()
                    .gap(px(6.0))
                    .py(px(6.0))
                    .cursor_pointer()
                    .text_color(rgb(theme::text_muted()))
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
        if shown.password_fields && !self.qr_mode {
            form = form.child(
                button("Sign in", !shown.sso_button, busy)
                    .mt(px(8.0))
                    .on_click(cx.listener(|this, _, _, cx| this.submit(cx)))
                    .e2e("button", if shown.sso_button { "secondary" } else { "" })
                    .attr("type", "submit")
                    .attr("disabled", busy.to_string())
                    .text(t("Sign in")),
            );
            // Registration on this server (#768); a server with it off says so when this is pressed.
            form = form.child(
                button("Create account", false, busy)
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
                    .on_click(cx.listener(|this, _, _, cx| this.back(cx)))
                    .e2e("button", "secondary back-to-account")
                    .attr("type", "button")
                    .text(text),
            );
        }
        if probing && !self.qr_mode {
            form = form.child(
                div()
                    .text_color(rgb(theme::text_muted()))
                    .child(t("Checking sign-in options…"))
                    .e2e("p", "muted status")
                    .text(t("Checking sign-in options…")),
            );
        }
        if !probing && !flows.password && !flows.sso && !self.qr_mode {
            let text = t("This server offers no sign-in method Morpheus supports yet.");
            form = form.child(
                div()
                    .text_color(rgb(theme::danger()))
                    .child(text.clone())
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
                    .child(form.flex_none().e2e("form", "card login")),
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

        // 1. Initially qr_mode is false
        login.read_with(cx, |this, _| {
            assert!(!this.qr_mode);
            assert!(this.qr_state.is_none());
            assert!(this.qr_task.is_none());
        });

        // 2. Switch to QR mode
        login.update(cx, |this, cx| {
            this.set_qr_mode(true, cx);
            assert!(this.qr_mode);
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

        // 7. Toggle back to Password mode
        login.update(cx, |this, cx| {
            this.set_qr_mode(false, cx);
            assert!(!this.qr_mode);
            assert!(this.qr_task.is_none());
            assert!(this.qr_state.is_none());
        });

        let _ = std::fs::remove_dir_all(&test_dir);
    }
}
