//! Rows of a list that reorder and arrive without a jump (#1029). Each row is wrapped in a [`Flip`] with a stable key (a room's
//! id): when the row's place in the list's content has changed since the last frame (another row went above it, one was added or
//! removed, a heading appeared), it is drawn at the old place and eases to the new one; a row that is new to a list that was
//! already drawn fades in. The list's own scroll is not a move (places are in content coordinates), and a list that changed
//! whole (another server's rooms) starts afresh: nothing moves or fades for it.

use std::{cell::RefCell, collections::HashMap, rc::Rc, time::Instant};

use gpui::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement,
    LayoutId, Pixels, ScrollHandle, Window, point, px,
};

struct Slot {
    /// Where the row is (px from the top of the list's content) as of the last frame.
    y: f32,
    /// Its height, for the picture of it left behind when it goes.
    h: f32,
    /// How far from `y` it is drawn at `began`, and when it started to ease in.
    from: f32,
    began: Option<Instant>,
    /// When the row first showed up in a list that was already drawn (it fades in), if it did.
    arrived: Option<Instant>,
}

#[derive(Default)]
struct Table {
    /// Which list this is (a server's room list): a different one starts afresh.
    list: String,
    rows: HashMap<String, Slot>,
}

thread_local! {
    static TABLE: RefCell<Table> = RefCell::new(Table::default());
}

/// How far from its place a row is drawn now (px), easing to 0.
fn drawn(slot: &mut Slot) -> f32 {
    let Some(began) = slot.began else {
        return 0.0;
    };
    let t = (began.elapsed().as_secs_f32() / crate::motion::SPATIAL.as_secs_f32()).min(1.0);
    if t >= 1.0 {
        slot.began = None;
        return 0.0;
    }
    slot.from * (1.0 - crate::motion::emphasized(t))
}

/// A row of the list `list` with the stable key `key`, scrolled by `scroll`.
pub struct Flip {
    list: Rc<str>,
    key: Rc<str>,
    scroll: ScrollHandle,
    child: AnyElement,
    alpha: f32,
}

impl Flip {
    pub fn new(
        list: Rc<str>,
        key: Rc<str>,
        scroll: &ScrollHandle,
        child: impl IntoElement,
    ) -> Self {
        Self {
            list,
            key,
            scroll: scroll.clone(),
            child: child.into_any_element(),
            alpha: 1.0,
        }
    }
}

impl IntoElement for Flip {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for Flip {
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
        let (dy, alpha) = if crate::motion::reduced() {
            (0.0, 1.0)
        } else {
            self.step(bounds, window)
        };
        self.alpha = alpha;
        if dy != 0.0 {
            window.with_element_offset(point(px(0.0), px(dy)), |window| {
                self.child.prepaint(window, cx);
            });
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

impl Flip {
    /// Notes where the row is now; the offset to draw it at and its opacity.
    fn step(&self, bounds: Bounds<Pixels>, window: &mut Window) -> (f32, f32) {
        let top = f32::from(self.scroll.bounds().origin.y) + f32::from(self.scroll.offset().y);
        let y = f32::from(bounds.origin.y) - top;
        let now = Instant::now();
        let (dy, alpha) = TABLE.with(|table| {
            let mut table = table.borrow_mut();
            if *table.list != *self.list {
                table.list = self.list.to_string();
                table.rows.clear();
            }
            let warm = !table.rows.is_empty();
            // No allocation for a row that is already known (every row of the list asks, every frame).
            if !table.rows.contains_key(&*self.key) {
                table.rows.insert(
                    self.key.to_string(),
                    Slot { y, h: f32::from(bounds.size.height), from: 0.0, began: None, arrived: warm.then_some(now) },
                );
            }
            let Some(slot) = table.rows.get_mut(&*self.key) else {
                return (0.0, 1.0);
            };
            if (slot.y - y).abs() >= 1.0 {
                // Moved: continue from wherever it is drawn now.
                let here = drawn(slot);
                slot.from = here + (slot.y - y);
                slot.began = Some(now);
                slot.y = y;
            }
            slot.h = f32::from(bounds.size.height);
            let dy = drawn(slot);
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
            (dy, alpha)
        });
        if dy != 0.0 || alpha < 1.0 {
            window.request_animation_frame();
        }
        (dy, alpha)
    }
}

/// A row that has gone from the list: its key, where it was (px from the top of the content) and how tall, and when it went.
pub type Gone = (String, f32, f32, Instant);

thread_local! {
    static GONE: RefCell<Vec<(String, Gone)>> = const { RefCell::new(Vec::new()) };
}

/// A frame of the list is over: forgets the rows that were not drawn in it (a row that was removed comes back as a new one), and
/// keeps a note of each for a moment, for [`gone`].
pub fn forget_except(list: &str, keys: &std::collections::HashSet<Rc<str>>) -> bool {
    TABLE.with(|table| {
        let mut table = table.borrow_mut();
        if table.list != list {
            return false;
        }
        let now = Instant::now();
        let gone: Vec<(String, Gone)> = table
            .rows
            .iter()
            .filter(|(key, _)| !keys.contains(key.as_str()))
            .map(|(key, slot)| (list.to_owned(), (key.clone(), slot.y, slot.h, now)))
            .collect();
        table.rows.retain(|key, _| keys.contains(key.as_str()));
        GONE.with(|all| {
            let mut all = all.borrow_mut();
            all.retain(|(l, (_, _, _, at))| l == list && at.elapsed() < crate::motion::EXIT * 2);
            let any = !gone.is_empty();
            all.extend(gone);
            any
        })
    })
}

/// A number for a departure, to tell it from an earlier one of the same key.
pub fn stamp(at: Instant) -> u128 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    at.saturating_duration_since(*START.get_or_init(Instant::now)).as_micros()
}

/// The rows of `list` that went a moment ago (still fading out).
pub fn gone(list: &str) -> Vec<Gone> {
    GONE.with(|all| {
        all.borrow()
            .iter()
            .filter(|(l, (_, _, _, at))| l == list && at.elapsed() < crate::motion::EXIT + std::time::Duration::from_millis(60))
            .map(|(_, g)| g.clone())
            .collect()
    })
}
