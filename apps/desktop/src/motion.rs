//! Motion (#1029): every state change eases instead of jumping. One place for the durations and
//! the curves, so the app moves the same way everywhere.
//!
//! - State changes (a highlight, a pressed look, a swapped colour, an opacity): about 140 to
//!   180 ms, ease out. Hover, pressed and selected colours of every element with an id ease in
//!   the vendored GPUI itself (`vendor/gpui/src/transition.rs`); nothing here is needed for them.
//! - Things that appear (a dialog, a menu, a toast, a popover, a page's content): they fade in
//!   and rise a few pixels over 200 to 250 ms with a soft, strong ease out. They are drawn at
//!   their place at once (nothing is delayed) and never move content that is being read.
//! - Reduced motion (the desktop's own animation switch, or `MORPHEUS_REDUCE_MOTION=1`): all of
//!   it is off and every change is at once.

use std::time::Duration;

use gpui::{Animation, AnimationElement, AnimationExt as _, ElementId, IntoElement, Styled, px};

/// State changes (colour, opacity).
pub const STATE: Duration = Duration::from_millis(160);
/// Something that appears at its place.
pub const ENTER: Duration = Duration::from_millis(200);
/// Something that moves across the window (a panel, a page).
pub const SPATIAL: Duration = Duration::from_millis(260);
/// How far a popup rises into place, in pixels.
pub const RISE: f32 = 6.0;

/// A soft ease out (cubic): quick to start, gentle to arrive.
pub fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

/// The emphasised ease out (quintic) of a spatial move.
pub fn emphasized(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(5)
}

/// Whether the person asked the system for less motion.
pub fn reduced() -> bool {
    gpui::reduce_motion()
}

/// Reads the system's switch once at start and tells the vendored GPUI. Linux: the desktop's
/// `enable-animations` (GNOME and compatible). Elsewhere only the environment variable.
pub fn init() {
    let mut off = std::env::var("MORPHEUS_REDUCE_MOTION").is_ok_and(|v| v == "1" || v == "true");
    #[cfg(target_os = "linux")]
    if !off {
        off = std::process::Command::new("gsettings")
            .args(["get", "org.gnome.desktop.interface", "enable-animations"])
            .output()
            .is_ok_and(|out| String::from_utf8_lossy(&out.stdout).trim() == "false");
    }
    gpui::set_reduce_motion(off);
    gpui::set_transition_span(STATE.mul_f32(0.875));
}

fn span(d: Duration) -> Duration {
    if reduced() {
        Duration::from_millis(1)
    } else {
        d
    }
}

/// `el` drawn by `shape(el, t)`, t going from 0 to 1 over the entrance (a soft, strong ease out).
pub fn appear<E: IntoElement + 'static>(
    el: E,
    key: impl Into<ElementId>,
    shape: impl Fn(E, f32) -> E + 'static,
) -> AnimationElement<E> {
    let key: ElementId = key.into();
    let name = key.to_string();
    el.with_animation(
        key,
        Animation::new(span(ENTER)).with_easing(emphasized),
        move |el, t| {
            // Reduced motion: the final look from the first frame.
            let t = if reduced() { 1.0 } else { t };
            note(&name, t);
            shape(el, t)
        },
    )
}

/// `el` fades out over [`EXIT`], in a straight line (an eased tail that is nearly nothing for the last frames would leave a kept
/// picture of something that has left drawn at no opacity until it is taken down), from the first time it is drawn under `key`.
pub fn fade_out<E: Styled + IntoElement + 'static>(
    el: E,
    key: impl Into<ElementId>,
) -> AnimationElement<E> {
    let key: ElementId = key.into();
    let name = format!("{key}-out");
    el.with_animation(
        key,
        Animation::new(span(EXIT)).with_easing(|t| t),
        move |el, t| {
            // Reduced motion: gone from the first frame.
            let t = if reduced() { 1.0 } else { t };
            note(&name, t);
            el.opacity(1.0 - t)
        },
    )
}

/// `el` fades in when it first appears.
pub fn fade_in<E: Styled + IntoElement + 'static>(
    el: E,
    key: impl Into<ElementId>,
) -> AnimationElement<E> {
    appear(el, key, |el, t| el.opacity(t))
}

/// `el` fades in and rises into its place when it first appears (a menu, a popover, a toast).
pub fn rise_in<E: Styled + IntoElement + 'static>(
    el: E,
    key: impl Into<ElementId>,
) -> AnimationElement<E> {
    appear(el, key, |el, t| {
        el.opacity(t).relative().top(px(RISE * (1.0 - t)))
    })
}

/// [`rise_in`] that fades out while `leave_key` is leaving (see [`leave`]).
pub fn rise_in_leaving<E: Styled + IntoElement + 'static>(
    el: E,
    key: impl Into<ElementId>,
    leave_key: &'static str,
) -> AnimationElement<E> {
    appear(el, key, move |el, t| match leaving(leave_key) {
        Some(gone) => el.opacity(1.0 - gone),
        None => el.opacity(t).relative().top(px(RISE * (1.0 - t))),
    })
}

/// [`fade_in`] that fades out while `leave_key` is leaving (see [`leave`]).
pub fn fade_in_leaving<E: Styled + IntoElement + 'static>(
    el: E,
    key: impl Into<ElementId>,
    leave_key: &'static str,
) -> AnimationElement<E> {
    appear(el, key, move |el, t| match leaving(leave_key) {
        Some(gone) => el.opacity(1.0 - gone),
        None => el.opacity(t),
    })
}

/// `el` fades in and slides in from `dx` pixels to the side (a toast, a side panel).
pub fn slide_in<E: Styled + IntoElement + 'static>(
    el: E,
    key: impl Into<ElementId>,
    dx: f32,
) -> AnimationElement<E> {
    let key: ElementId = key.into();
    let name = key.to_string();
    el.with_animation(
        key,
        Animation::new(span(SPATIAL)).with_easing(emphasized),
        move |el, t| {
            note(&name, t);
            el.opacity(t).relative().left(px(dx * (1.0 - t)))
        },
    )
}

/// Something that leaves: shorter than it took to arrive, so closing never feels slow.
pub const EXIT: Duration = Duration::from_millis(120);

static LEAVING: Mutex<Option<HashMap<String, Instant>>> = Mutex::new(None);

/// When each key last finished fading out. A close that fades first and then tells its owner (which closes through another fade of
/// the same key, like a dialog's Closed event) must not fade twice: a second leave right after the first runs at once.
static LEFT: Mutex<Option<HashMap<String, Instant>>> = Mutex::new(None);

fn just_left(key: &str) -> bool {
    LEFT.lock().ok().and_then(|all| all.as_ref().and_then(|all| all.get(key).copied())).is_some_and(|at| at.elapsed() < Duration::from_millis(250))
}

/// Lets `key` fade out for [`EXIT`], then runs `then` (which unmounts it). The thing stays drawn
/// and in place meanwhile (so the state it was drawn from is still there) and reads
/// [`leaving`] to dim. A second call while it leaves does nothing; with reduced motion `then`
/// runs at once.
pub fn leave(
    window: &mut gpui::Window,
    cx: &mut gpui::App,
    key: &str,
    then: impl FnOnce(&mut gpui::Window, &mut gpui::App) + 'static,
) {
    let started = Instant::now();
    let owned = key.to_owned();
    if just_left(key) {
        // Run after the caller's own update (it is inside its owner's event handler).
        window.defer(cx, move |window, cx| then(window, cx));
        return;
    }
    if reduced() {
        then(window, cx);
        return;
    }
    {
        let Ok(mut all) = LEAVING.lock() else {
            then(window, cx);
            return;
        };
        let all = all.get_or_insert_with(HashMap::new);
        if all.contains_key(key) {
            return;
        }
        all.insert(key.to_owned(), started);
    }
    window.refresh();
    window
        .spawn(cx, async move |cx| {
            let end = started + EXIT;
            while Instant::now() < end {
                cx.background_executor().timer(Duration::from_millis(8)).await;
                cx.update(|window, _| window.refresh()).ok();
            }
            cx.update(|window, cx| {
                if finish(&owned, started) {
                    then(window, cx);
                }
            })
            .ok();
        })
        .detach();
}

/// [`leave`] for a place that has no window at hand (an event handler): `then` gets the app.
pub fn leave_app(cx: &mut gpui::App, key: &str, then: impl FnOnce(&mut gpui::App) + 'static) {
    let started = Instant::now();
    let owned = key.to_owned();
    if just_left(key) {
        cx.defer(move |cx| then(cx));
        return;
    }
    if reduced() {
        then(cx);
        return;
    }
    {
        let Ok(mut all) = LEAVING.lock() else {
            then(cx);
            return;
        };
        let all = all.get_or_insert_with(HashMap::new);
        if all.contains_key(key) {
            return;
        }
        all.insert(key.to_owned(), started);
    }
    cx.refresh_windows();
    cx.spawn(async move |cx| {
        let end = Instant::now() + EXIT;
        while Instant::now() < end {
            cx.background_executor().timer(Duration::from_millis(8)).await;
            cx.update(|cx| cx.refresh_windows()).ok();
        }
        cx.update(|cx| {
            if finish(&owned, started) {
                then(cx);
            }
        })
        .ok();
    })
    .detach();
}

/// The fade of `key` that began at `started` is over: forgets it, and says whether it was still wanted (a
/// [`cancel`] in between, say a new menu opened, means the thing that left is not to be closed now).
fn finish(key: &str, started: Instant) -> bool {
    let wanted = LEAVING
        .lock()
        .ok()
        .and_then(|mut all| all.as_mut().and_then(|all| all.remove(key)))
        == Some(started);
    if let Ok(mut all) = LEFT.lock() {
        all.get_or_insert_with(HashMap::new).insert(key.to_owned(), Instant::now());
    }
    note(&format!("{key}-out"), 1.0);
    wanted
}

/// Stops `key` leaving (a new one of it opened): it is drawn in full again and is not closed.
pub fn cancel(key: &str) {
    if let Ok(mut all) = LEAVING.lock()
        && let Some(all) = all.as_mut()
    {
        all.remove(key);
    }
}

/// How far `key` has faded out (0 just started, 1 gone), None when it is not leaving.
pub fn leaving(key: &str) -> Option<f32> {
    let since = *LEAVING.lock().ok()?.as_ref()?.get(key)?;
    let t = ease_out((since.elapsed().as_secs_f32() / EXIT.as_secs_f32()).min(1.0));
    note(&format!("{key}-out"), t);
    Some(t)
}

/// How far something that left at `since` has faded out (0 just left, 1 gone; 1 at once with reduced motion), drawing again until
/// it is: for a part that is kept drawn while it fades (the faces of those who stopped watching a share, #1069).
pub fn left_since(key: &str, since: Instant) -> f32 {
    if reduced() {
        return 1.0;
    }
    let t = (since.elapsed().as_secs_f32() / EXIT.as_secs_f32()).min(1.0);
    note(&format!("{key}-out"), t);
    if t < 1.0 {
        keep_drawing();
    }
    t
}

static HANDOFF: Mutex<Option<Instant>> = Mutex::new(None);

/// A layer that is about to be replaced by another one (the palette, then the dialog it opened):
/// the next layer drawn within a moment appears at once, so the dim never dips and rises again.
pub fn hand_off() {
    if let Ok(mut h) = HANDOFF.lock() {
        *h = Some(Instant::now());
    }
}

/// Whether a layer was handed off a moment ago (see [`hand_off`]).
pub fn handed_off() -> bool {
    HANDOFF
        .lock()
        .ok()
        .and_then(|h| *h)
        .is_some_and(|at| at.elapsed() < Duration::from_millis(400))
}

static ARRIVED: Mutex<Option<HashMap<String, Instant>>> = Mutex::new(None);

/// A thing that comes in by itself (a picture that has loaded, a row that is new): its opacity,
/// 0 to 1 over [`ENTER`] from the first time `key` is asked about; 1 for ever after, and at
/// once with reduced motion. Draw it at its final size and place from the first frame.
pub fn arrived(key: &str) -> f32 {
    if reduced() {
        return 1.0;
    }
    let now = Instant::now();
    let since = {
        let Ok(mut all) = ARRIVED.lock() else {
            return 1.0;
        };
        *all.get_or_insert_with(HashMap::new)
            .entry(key.to_owned())
            .or_insert(now)
    };
    let t = (now.saturating_duration_since(since).as_secs_f32() / ENTER.as_secs_f32()).min(1.0);
    if t < 1.0 {
        keep_drawing();
    }
    ease_out(t)
}

/// `key` was there from the start (the first draw of a list): it does not fade.
pub fn seen_already(key: &str) {
    if let Ok(mut all) = ARRIVED.lock() {
        all.get_or_insert_with(HashMap::new)
            .entry(key.to_owned())
            .or_insert_with(|| Instant::now() - ENTER * 2);
    }
}

static ABSENT: Mutex<Option<std::collections::HashSet<String>>> = Mutex::new(None);

/// The opacity of a part of a row that can come late (reactions under a message, a link preview): 1 when it was there from the
/// row's first draw, and 0 to 1 over [`ENTER`] when it shows up after the row was drawn without it (#1029). Call it every draw with
/// whether the part `present` is.
pub fn arrives_late(key: &str, present: bool) -> f32 {
    if reduced() {
        return 1.0;
    }
    let Ok(mut absent) = ABSENT.lock() else {
        return 1.0;
    };
    let absent = absent.get_or_insert_with(std::collections::HashSet::new);
    if !present {
        // Noted once: this runs for every part of every row on every frame, so it must not allocate when the key is already there.
        if absent.len() < 20_000 && !absent.contains(key) {
            absent.insert(key.to_owned());
        }
        if let Ok(mut all) = ARRIVED.lock()
            && let Some(all) = all.as_mut()
        {
            all.remove(key);
        }
        return 1.0;
    }
    let late = absent.contains(key);
    if late { arrived(key) } else { 1.0 }
}

/// Redraws the windows for a while (until nothing is moving).
fn keep_drawing() {
    if TICKING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    match APP.with(|a| a.borrow().clone()) {
        Some(app) => {
            let ticker = app.clone();
            app.foreground_executor()
                .spawn(async move {
                    loop {
                        ticker
                            .background_executor()
                            .timer(Duration::from_millis(8))
                            .await;
                        if ticker.refresh().is_err() || !any_moving() {
                            break;
                        }
                    }
                    TICKING.store(false, std::sync::atomic::Ordering::SeqCst);
                })
                .detach();
        }
        None => TICKING.store(false, std::sync::atomic::Ordering::SeqCst),
    }
}

use std::{collections::HashMap, sync::Mutex, sync::atomic::AtomicBool, time::Instant};

static NOTING: AtomicBool = AtomicBool::new(false);
static NOTES: Mutex<Option<HashMap<String, f32>>> = Mutex::new(None);

/// Starts noting how far each entrance has come (0 to 1) by its key, for a test that samples frames.
pub fn note_progress(on: bool) {
    NOTING.store(on, std::sync::atomic::Ordering::Relaxed);
    if let Ok(mut n) = NOTES.lock() {
        *n = on.then(HashMap::new);
    }
}

pub fn note(key: &str, t: f32) {
    if NOTING.load(std::sync::atomic::Ordering::Relaxed)
        && let Ok(mut n) = NOTES.lock()
        && let Some(n) = n.as_mut()
    {
        n.insert(key.to_owned(), t);
    }
}

/// How far the entrance `key` was drawn last (None: never, or not noting).
pub fn noted(key: &str) -> Option<f32> {
    NOTES.lock().ok()?.as_ref()?.get(key).copied()
}

#[derive(Clone, Copy)]
struct Tween {
    from: f32,
    to: f32,
    since: Instant,
}

static TICKING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn any_moving() -> bool {
    let now = Instant::now();
    if ARRIVED.lock().is_ok_and(|all| {
        all.as_ref()
            .is_some_and(|all| all.values().any(|t| now.saturating_duration_since(*t) < ENTER))
    }) {
        return true;
    }
    TWEENS.lock().is_ok_and(|all| {
        all.as_ref()
            .is_some_and(|all| all.values().any(|t| now.saturating_duration_since(t.since) < STATE))
    })
}

static TWEENS: Mutex<Option<HashMap<String, Tween>>> = Mutex::new(None);

fn value_at(tween: Tween, span: Duration, now: Instant) -> f32 {
    let t = if span.is_zero() {
        1.0
    } else {
        (now.saturating_duration_since(tween.since).as_secs_f32() / span.as_secs_f32()).min(1.0)
    };
    tween.from + (tween.to - tween.from) * ease_out(t)
}

/// A number that eases to `target` (a switch knob's place from 0 to 1, a mark's height), by
/// `key`. The first time a key is seen it is at `target` at once; when `target` changes it moves
/// there over [`STATE`] from where it is now, and windows redraw until it arrives.
pub fn eased(key: &str, target: f32) -> f32 {
    eased_from(key, target, target)
}

/// [`eased`], but the first time a key is seen the number starts at `initial` and eases to `target` (a row that dims when it starts
/// to send, from the full opacity it had).
pub fn eased_from(key: &str, initial: f32, target: f32) -> f32 {
    let now = Instant::now();
    let span = if reduced() { Duration::ZERO } else { STATE };
    let (value, moving) = {
        let Ok(mut all) = TWEENS.lock() else {
            return target;
        };
        let all = all.get_or_insert_with(HashMap::new);
        match all.get_mut(key) {
            None => {
                all.insert(key.to_owned(), Tween { from: initial, to: target, since: now });
                (initial, initial != target)
            }
            Some(tween) => {
                if tween.to != target {
                    tween.from = value_at(*tween, span, now);
                    tween.to = target;
                    tween.since = now;
                }
                let moving = now.saturating_duration_since(tween.since) < span;
                (value_at(*tween, span, now), moving)
            }
        }
    };
    if moving {
        keep_drawing();
    }
    value
}

/// [`eased`], but only for a key that [`eased`] has been asked about already (a message that was a
/// local echo eases to full; the thousands that never were cost nothing).
pub fn eased_if_seen(key: &str, target: f32) -> f32 {
    let seen = TWEENS
        .lock()
        .is_ok_and(|all| all.as_ref().is_some_and(|all| all.contains_key(key)));
    if seen { eased(key, target) } else { target }
}

/// The opacity of a message row: dim while it is sent, easing to full once the server has it (#1029).
pub fn echo_opacity(unique_id: &str, sending: bool) -> f32 {
    let key = format!("echo-{unique_id}");
    if sending {
        eased_from(&key, 1.0, 0.55)
    } else {
        eased_if_seen(&key, 1.0)
    }
}

thread_local! {
    static APP: std::cell::RefCell<Option<gpui::AsyncApp>> = const { std::cell::RefCell::new(None) };
}

/// The colour between `a` and `b`, `t` from 0 to 1.
pub fn mix(a: gpui::Rgba, b: gpui::Rgba, t: f32) -> gpui::Rgba {
    let l = |x: f32, y: f32| x + (y - x) * t;
    gpui::Rgba { r: l(a.r, b.r), g: l(a.g, b.g), b: l(a.b, b.b), a: l(a.a, b.a) }
}

/// A colour that eases between `off` and `lit` when `on` flips (a speaking ring, an icon's tint), by `key`: for an element that
/// has no id of its own, so GPUI's own hover easing does not cover it (#1029). The first time a key is seen it is at its target.
/// `fill` when `on`, nothing when not, eased between (a background that comes and goes with a state).
pub fn eased_fill(key: &str, on: bool, fill: gpui::Rgba) -> gpui::Rgba {
    eased_colour(key, on, gpui::Rgba { a: 0.0, ..fill }, fill)
}

pub fn eased_colour(key: &str, on: bool, off: gpui::Rgba, lit: gpui::Rgba) -> gpui::Rgba {
    mix(off, lit, eased(key, if on { 1.0 } else { 0.0 }))
}

/// Hands the app to [`eased`], which redraws the windows while a number moves.
pub fn bind(cx: &gpui::App) {
    APP.with(|a| *a.borrow_mut() = Some(cx.to_async()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curves_start_at_zero_end_at_one_and_never_go_back() {
        for f in [ease_out, emphasized] {
            assert_eq!(f(0.0), 0.0);
            assert_eq!(f(1.0), 1.0);
            let mut last = 0.0;
            for i in 1..=20 {
                let v = f(i as f32 / 20.0);
                assert!(v >= last);
                last = v;
            }
        }
        // An ease out is most of the way there by halfway.
        assert!(ease_out(0.5) > 0.8);
    }
}

static ENTERING: Mutex<Option<HashMap<String, Instant>>> = Mutex::new(None);

/// `key` (a message row that has just arrived at the newest end) starts to come in: [`entering`] runs from 0 to 1 over [`ENTER`].
pub fn enter(key: &str) {
    if reduced() {
        return;
    }
    if let Ok(mut all) = ENTERING.lock() {
        let all = all.get_or_insert_with(HashMap::new);
        all.retain(|_, since| since.elapsed() < ENTER * 2);
        all.insert(key.to_owned(), Instant::now());
    }
}

/// How far `key` has come in (eased, 0 to 1) while it enters; None when it never did, or is in.
pub fn entering(key: &str) -> Option<f32> {
    let since = *ENTERING.lock().ok()?.as_ref()?.get(key)?;
    let t = since.elapsed().as_secs_f32() / ENTER.as_secs_f32();
    if t >= 1.0 {
        return None;
    }
    keep_drawing();
    let t = ease_out(t);
    note("message-in", t);
    Some(t)
}
