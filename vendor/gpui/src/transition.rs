//! Colour transitions (morpheus): an element's background, text colour, border colour and
//! opacity change over a short ease when its hover, active or focus style (or a state its owner
//! switches, such as a selected row) changes them, as a CSS `transition` would, instead of
//! jumping from one frame to the next.
//!
//! Only colours and opacity move; layout never does. The element must have an id (the state is
//! kept in its element state). The first frame an element is drawn never animates, and with
//! reduced motion on (see [`set_reduce_motion`]) nothing does.

use crate::{Background, Fill, Hsla, Rgba, Style};
use std::{
    sync::atomic::{AtomicBool, AtomicU32, Ordering},
    time::{Duration, Instant},
};

static REDUCE: AtomicBool = AtomicBool::new(false);
/// The length of a transition in microseconds (0: none).
static SPAN_US: AtomicU32 = AtomicU32::new(140_000);

/// Turns the transitions off (the OS asks for reduced motion) or back on.
pub fn set_reduce_motion(on: bool) {
    REDUCE.store(on, Ordering::Relaxed);
}

/// Whether reduced motion is on.
pub fn reduce_motion() -> bool {
    REDUCE.load(Ordering::Relaxed)
}

/// Sets how long a colour transition takes.
pub fn set_transition_span(span: Duration) {
    SPAN_US.store(span.as_micros().min(u32::MAX as u128) as u32, Ordering::Relaxed);
}

pub(crate) fn span() -> Duration {
    if reduce_motion() {
        Duration::ZERO
    } else {
        Duration::from_micros(SPAN_US.load(Ordering::Relaxed) as u64)
    }
}

/// What an element is drawn with that can move.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Tint {
    pub bg: Option<Hsla>,
    pub text: Option<Hsla>,
    pub border: Option<Hsla>,
    pub opacity: f32,
}

impl Tint {
    /// Reads what `style` draws with; `None` when the background is not a solid colour (a
    /// gradient is never animated).
    pub fn of(style: &Style) -> Option<Tint> {
        let bg = match style.background {
            None => None,
            Some(Fill::Color(b)) if b.is_solid() => Some(b.solid),
            Some(_) => return None,
        };
        Some(Tint {
            bg,
            text: style.text.color,
            border: style.border_color,
            opacity: style.opacity.unwrap_or(1.0),
        })
    }

    /// Writes this into `style`.
    pub fn put(&self, style: &mut Style) {
        if let Some(bg) = self.bg {
            style.background = Some(Fill::Color(Background::solid_of(bg)));
        } else if style.background.is_some() {
            style.background = None;
        }
        if self.text.is_some() {
            style.text.color = self.text;
        }
        if self.border.is_some() {
            style.border_color = self.border;
        }
        if style.opacity.is_some() || self.opacity != 1.0 {
            style.opacity = Some(self.opacity);
        }
    }
}

/// `a` towards `b` by `t` (0 to 1), in RGB; a missing colour is the other colour, see-through.
fn mix_opt(a: Option<Hsla>, b: Option<Hsla>, t: f32, fade_missing: bool) -> Option<Hsla> {
    match (a, b) {
        (Some(a), Some(b)) => Some(mix(a, b, t)),
        (None, Some(b)) if fade_missing => Some(mix(Hsla { a: 0.0, ..b }, b, t)),
        (Some(a), None) if fade_missing => Some(mix(a, Hsla { a: 0.0, ..a }, t)),
        // A colour that inherits (text, border) cannot be mixed: the target at once.
        (_, b) => b,
    }
}

/// `a` towards `b` by `t`, channel by channel in RGB (alpha too).
pub(crate) fn mix(a: Hsla, b: Hsla, t: f32) -> Hsla {
    let (a, b): (Rgba, Rgba) = (a.into(), b.into());
    // A see-through end takes the other end's colour, so a fade does not pass through grey.
    let (ac, bc) = if a.a == 0.0 {
        (b, b)
    } else if b.a == 0.0 {
        (a, a)
    } else {
        (a, b)
    };
    Rgba {
        r: ac.r + (bc.r - ac.r) * t,
        g: ac.g + (bc.g - ac.g) * t,
        b: ac.b + (bc.b - ac.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
    .into()
}

/// The running transition of one element.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Running {
    pub from: Tint,
    pub to: Tint,
    pub since: Instant,
    /// What was drawn last frame (a change in the middle of a move starts from here).
    pub shown: Tint,
}

impl Running {
    pub fn at(&self, now: Instant) -> (Tint, bool) {
        let span = span().as_secs_f32();
        let t = if span <= 0.0 {
            1.0
        } else {
            (now.saturating_duration_since(self.since).as_secs_f32() / span).min(1.0)
        };
        // Ease out (cubic): quick to start, soft to arrive.
        let e = 1.0 - (1.0 - t).powi(3);
        let tint = Tint {
            bg: mix_opt(self.from.bg, self.to.bg, e, true),
            text: mix_opt(self.from.text, self.to.text, e, false),
            border: mix_opt(self.from.border, self.to.border, e, false),
            opacity: self.from.opacity + (self.to.opacity - self.from.opacity) * e,
        };
        (tint, t < 1.0)
    }
}

/// Advances the transition of an element towards `target`: returns what to draw this frame and
/// whether it is still moving. `state` is the element's stored transition (None: first frame).
pub(crate) fn step(
    state: &mut Option<Running>,
    target: Tint,
    now: Instant,
) -> (Tint, bool) {
    let Some(run) = state.as_mut() else {
        *state = Some(Running {
            from: target,
            to: target,
            since: now,
            shown: target,
        });
        return (target, false);
    };
    if run.to != target {
        if span().is_zero() {
            *run = Running { from: target, to: target, since: now, shown: target };
            return (target, false);
        }
        run.from = run.shown;
        run.to = target;
        run.since = now;
    }
    let (tint, moving) = run.at(now);
    run.shown = tint;
    (tint, moving)
}

static PROBE: std::sync::Mutex<Option<std::collections::HashMap<String, Tint>>> =
    std::sync::Mutex::new(None);

/// Starts (or stops) noting what each eased element was last drawn with, by element id, for a
/// test that samples frames. Off by default: nothing is recorded.
pub fn set_probe(on: bool) {
    if let Ok(mut p) = PROBE.lock() {
        *p = on.then(Default::default);
    }
}

pub(crate) fn probe(id: &crate::ElementId, tint: &Tint) {
    if let Ok(mut p) = PROBE.lock()
        && let Some(map) = p.as_mut()
    {
        map.insert(id.to_string(), *tint);
    }
}

/// What the element with this id was last drawn with: its background as `[r, g, b, a]` (None:
/// none) and its opacity. None when it was not drawn or the probe is off.
pub fn painted(id: &str) -> Option<(Option<[f32; 4]>, f32)> {
    let tint = PROBE.lock().ok()?.as_ref()?.get(id).copied()?;
    let bg = tint.bg.map(|c| {
        let c: Rgba = c.into();
        [c.r, c.g, c.b, c.a]
    });
    Some((bg, tint.opacity))
}
