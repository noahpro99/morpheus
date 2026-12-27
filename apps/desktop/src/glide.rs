//! The glide of a list that follows its newest end (#1029). When a row arrives (or the newest row grows) while the view sits at
//! the newest end, every row already drawn is pushed up by the change: the list keeps its bottom where it is. Instead of
//! snapping, the list is drawn at its old place and eases up to the new one.
//!
//! The one thing the list cannot say before it lays out is how far the rows move, so the wrapper measures the arriving rows
//! itself, in the prepaint pass and before the list's own, with the same row builder at the same width the list will use. The
//! rows' own arrival (a fade and a short rise) stays with the rows; this only moves what was already there. A view with
//! more content than fits holds its place and scrolls instead (see the timeline's `hold_top`): nothing is cut off at the top.

use std::{cell::RefCell, rc::Rc, time::Instant};

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, Pixels, Window, point, px, size,
};

/// What the view has to say about the rows that changed at the newest end.
#[derive(Default)]
pub struct GlideState {
    /// Rows (indexes into the list) that changed, and how tall the rows they replaced were, in px.
    pub pending: Option<(Vec<usize>, f32)>,
    /// How far the old place is from the new one (positive: the rows moved up), and when the glide began.
    shift: f32,
    began: Option<Instant>,
}

pub type Shared = Rc<RefCell<GlideState>>;

impl GlideState {
    /// The offset to draw the list at now: the old place at first, the new one when it is over.
    fn offset(&mut self) -> f32 {
        let Some(began) = self.began else {
            return 0.0;
        };
        let t = (began.elapsed().as_secs_f32() / crate::motion::SPATIAL.as_secs_f32()).min(1.0);
        if t >= 1.0 {
            self.began = None;
            return 0.0;
        }
        self.shift * (1.0 - crate::motion::emphasized(t))
    }
}

type Builder = Rc<dyn Fn(usize, &mut Window, &mut App) -> AnyElement>;

/// `list` (absolutely placed in its parent, as it always was), glided by `state`; `row` builds a row of it.
pub struct Glide {
    list: AnyElement,
    state: Shared,
    row: Builder,
}

impl Glide {
    pub fn new(
        list: impl IntoElement,
        state: Shared,
        row: impl Fn(usize, &mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        Self {
            list: list.into_any_element(),
            state,
            row: Rc::new(row),
        }
    }

    /// Measures the rows that changed (once), and starts the glide for how much taller the content is for it.
    fn start(&self, width: Pixels, window: &mut Window, cx: &mut App) {
        let Some((rows, was)) = self.state.borrow_mut().pending.take() else {
            return;
        };
        if crate::motion::reduced() {
            return;
        }
        let space = size(AvailableSpace::Definite(width), AvailableSpace::MinContent);
        let now: f32 = rows
            .iter()
            .map(|&ix| f32::from((self.row)(ix, window, cx).layout_as_root(space, window, cx).height))
            .sum();
        let shift = now - was;
        if shift.abs() >= 1.0 {
            let mut state = self.state.borrow_mut();
            state.shift = shift;
            state.began = Some(Instant::now());
        }
    }
}

impl IntoElement for Glide {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for Glide {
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
        (self.list.request_layout(window, cx), ())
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
        self.start(bounds.size.width, window, cx);
        let dy = self.state.borrow_mut().offset();
        if dy != 0.0 {
            window.request_animation_frame();
            window.with_element_offset(point(px(0.0), px(dy)), |window| {
                self.list.prepaint(window, cx);
            });
        } else {
            self.list.prepaint(window, cx);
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
        self.list.paint(window, cx);
    }
}
