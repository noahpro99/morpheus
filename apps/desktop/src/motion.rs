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
            note(&name, t);
            shape(el, t)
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

fn note(key: &str, t: f32) {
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
    let now = Instant::now();
    let span = if reduced() { Duration::ZERO } else { STATE };
    let (value, moving) = {
        let Ok(mut all) = TWEENS.lock() else {
            return target;
        };
        let all = all.get_or_insert_with(HashMap::new);
        match all.get_mut(key) {
            None => {
                all.insert(key.to_owned(), Tween { from: target, to: target, since: now });
                (target, false)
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
    if moving && !TICKING.swap(true, std::sync::atomic::Ordering::SeqCst) {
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
    value
}

thread_local! {
    static APP: std::cell::RefCell<Option<gpui::AsyncApp>> = const { std::cell::RefCell::new(None) };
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
