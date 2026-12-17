//! The floating call window's throw (#817): the shared arithmetic of `view_model::mini_call::throw_target`, so
//! the phone and the desktop settle a window let go with speed at the same place.

use morpheus_view_model::mini_call;

/// Where a thrown floating window settles: against the right edge or the left, its top-left corner there.
#[derive(uniffi::Record)]
pub struct FloatThrow {
    pub right: bool,
    pub left: f32,
    pub top: f32,
}

/// Where a window of `size` x `size`, let go with its top-left at (`left`, `top`) moving (`vx`, `vy`) px/s, comes to rest
/// in an area `width` x `height` whose usable rows run from `min_top` to `max_bottom`, `margin` in from the sides.
#[uniffi::export]
#[allow(clippy::too_many_arguments)]
pub fn float_throw_target(
    left: f32,
    top: f32,
    size: f32,
    vx: f32,
    vy: f32,
    width: f32,
    height: f32,
    min_top: f32,
    max_bottom: f32,
    margin: f32,
) -> FloatThrow {
    let t = mini_call::throw_target(
        left,
        top,
        (size, size),
        (vx, vy),
        (width, height),
        (min_top, max_bottom),
        margin,
    );
    FloatThrow {
        right: t.right,
        left: t.left,
        top: t.top,
    }
}
