//! Things that change place without a jump (#1029): a card of a call's stage, a button of a bar. Each is wrapped in a [`Shifted`]
//! with a stable key. When its place in the window has changed since the last frame (a person joined and the grid reflowed, the
//! focus moved, another card went) it is drawn at the old place and eases to the new one; one that is new to a layout that was
//! already on screen fades in. A window that was resized, or a layout that was not drawn for a moment (a page opened afresh),
//! starts afresh: nothing moves or fades for it, so a drag of the window edge is never held back.
//!
//! Like [`crate::flip`], but in both directions and in window coordinates.

use std::{cell::RefCell, collections::HashMap, time::Instant};

use gpui::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement,
    LayoutId, Pixels, Window, point, px,
};

struct Slot {
    x: f32,
    y: f32,
    /// How far from (x, y) it is drawn at `began`, and when it started to ease in.
    from: (f32, f32),
    began: Option<Instant>,
    arrived: Option<Instant>,
    seen: Instant,
}

#[derive(Default)]
struct Table {
    rows: HashMap<String, Slot>,
    touched: Option<Instant>,
    born: Option<Instant>,
    window: (f32, f32),
}

thread_local! {
    static TABLE: RefCell<Table> = RefCell::new(Table::default());
    static ANCHOR: std::cell::Cell<(f32, f32)> = const { std::cell::Cell::new((0.0, 0.0)) };
    static STILL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Where the layout the cards live in starts in the window (written by a probe that is prepainted before them): places are kept
/// relative to it, so a layout that is itself sliding (a panel opening beside it) does not make its cards glide.
pub fn set_anchor(x: f32, y: f32) {
    ANCHOR.with(|a| a.set((x, y)));
}

/// While a drag resizes the layout, its cards follow at once.
pub fn still(on: bool) {
    STILL.with(|s| s.set(on));
}

fn drawn(slot: &mut Slot) -> (f32, f32) {
    let Some(began) = slot.began else {
        return (0.0, 0.0);
    };
    let t = (began.elapsed().as_secs_f32() / crate::motion::SPATIAL.as_secs_f32()).min(1.0);
    if t >= 1.0 {
        slot.began = None;
        return (0.0, 0.0);
    }
    let k = 1.0 - crate::motion::emphasized(t);
    (slot.from.0 * k, slot.from.1 * k)
}

/// `child` with the stable key `key`, eased when its place changes.
pub struct Shifted {
    key: String,
    child: AnyElement,
    alpha: f32,
    anchored: bool,
}

impl Shifted {
    pub fn new(key: impl Into<String>, child: impl IntoElement) -> Self {
        Self { key: key.into(), child: child.into_any_element(), alpha: 1.0, anchored: true }
    }

    /// [`Shifted::new`] for something that lives in the window itself (the rail), not in the call stage: its places are the window's.
    pub fn in_window(key: impl Into<String>, child: impl IntoElement) -> Self {
        Self { anchored: false, ..Self::new(key, child) }
    }
}

impl IntoElement for Shifted {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for Shifted {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let ((dx, dy), alpha) = if crate::motion::reduced() { ((0.0, 0.0), 1.0) } else { self.step(bounds, window) };
        self.alpha = alpha;
        if dx != 0.0 || dy != 0.0 {
            window.with_element_offset(point(px(dx), px(dy)), |window| self.child.prepaint(window, cx));
        } else {
            self.child.prepaint(window, cx);
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        if self.alpha < 1.0 {
            let alpha = self.alpha;
            window.with_element_opacity(Some(alpha), |window| self.child.paint(window, cx));
        } else {
            self.child.paint(window, cx);
        }
    }
}

impl Shifted {
    fn step(&self, bounds: Bounds<Pixels>, window: &mut Window) -> ((f32, f32), f32) {
        let anchor = if self.anchored { ANCHOR.with(|a| a.get()) } else { (0.0, 0.0) };
        let (x, y) = (f32::from(bounds.origin.x) - anchor.0, f32::from(bounds.origin.y) - anchor.1);
        let still = STILL.with(|s| s.get());
        let win = window.viewport_size();
        let win = (f32::from(win.width), f32::from(win.height));
        let now = Instant::now();
        let (d, alpha) = TABLE.with(|table| {
            let mut table = table.borrow_mut();
            let idle = table.touched.is_none_or(|t| now.duration_since(t) > std::time::Duration::from_millis(400));
            if idle || table.window != win {
                table.rows.clear();
                table.window = win;
                table.born = Some(now);
            }
            table.touched = Some(now);
            let warm = table.born.is_some_and(|b| now.duration_since(b) > std::time::Duration::from_millis(250));
            let slot = table.rows.entry(self.key.clone()).or_insert_with(|| Slot {
                x,
                y,
                from: (0.0, 0.0),
                began: None,
                arrived: warm.then_some(now),
                seen: now,
            });
            slot.seen = now;
            if still {
                slot.x = x;
                slot.y = y;
                slot.began = None;
            } else if (slot.x - x).abs() >= 1.0 || (slot.y - y).abs() >= 1.0 {
                let here = drawn(slot);
                slot.from = (here.0 + slot.x - x, here.1 + slot.y - y);
                slot.began = Some(now);
                slot.x = x;
                slot.y = y;
            }
            let d = drawn(slot);
            let alpha = match slot.arrived {
                Some(at) => {
                    let t = (at.elapsed().as_secs_f32() / crate::motion::ENTER.as_secs_f32()).min(1.0);
                    if t >= 1.0 {
                        slot.arrived = None;
                        1.0
                    } else {
                        crate::motion::ease_out(t)
                    }
                }
                None => 1.0,
            };
            // Keys not drawn for a while are forgotten, so a card that comes back later is new again.
            if table.rows.len() > 64 {
                table.rows.retain(|_, s| now.duration_since(s.seen) < std::time::Duration::from_secs(2));
            }
            (d, alpha)
        });
        if d != (0.0, 0.0) || alpha < 1.0 {
            window.request_animation_frame();
        }
        (d, alpha)
    }
}
