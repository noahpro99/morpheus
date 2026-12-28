//! Slider colours (#1060): the track (filled and unfilled parts) and the thumb of every
//! slider on every screen, derived from the theme with a contrast floor so a slider is
//! never invisible: each of them keeps at least 3:1 (WCAG 1.4.11 non-text contrast)
//! against every surface a slider can sit on, in every theme, the custom colour and
//! frosted glass at the strengths on offer.
//!
//! One function ([`Palette::slider`]) is the only place a slider's colours come from; the
//! desktop's shared slider element, the noise meter and the colour pickers all use it.

use crate::glass::{self, BACKDROPS};
use crate::theme::{Palette, contrast, from_hsl, mix, over, to_hsl};

/// The contrast a slider's parts keep against the surface, as WCAG asks of a graphic.
pub const NON_TEXT_CONTRAST: f32 = 3.0;
/// What the colours are derived for: a little over the floor, so rounding never dips under.
const AIM: f32 = 3.1;

/// The parts of a slider, `0xRRGGBB`, opaque.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SliderColours {
    /// The part of the track not filled yet.
    pub unfilled: u32,
    /// The filled part of the track, and the ring round the thumb.
    pub filled: u32,
    /// The thumb's face (reads on the ring).
    pub thumb: u32,
    /// A level meter's fill while it is open (green), and while it is closed (grey).
    pub open: u32,
    pub closed: u32,
}

impl SliderColours {
    /// Every (role, colour) that must stand apart from the surface.
    pub fn roles(&self) -> [(&'static str, u32); 5] {
        [
            ("unfilled", self.unfilled),
            ("filled", self.filled),
            ("thumb ring", self.filled),
            ("meter open", self.open),
            ("meter closed", self.closed),
        ]
    }
}

impl Palette {
    /// Every flat colour a slider can be drawn on: each surface, bare and under the hover
    /// and selected washes, and with glass (`percent` opaque) laid over each of the
    /// worst backdrops.
    pub fn slider_surfaces(&self, percent: Option<u8>) -> Vec<u32> {
        let a = glass::alphas(percent.unwrap_or(100));
        let surfaces = [
            (self.bg_rail, a.main),
            (self.bg_sidebar, a.main),
            (self.bg_chat, a.main),
            (self.bg_members, a.main),
            (self.bg_elevated, a.raised),
            (self.bg_input, a.raised),
        ];
        let backdrops: &[u32] = if percent.is_some() { &BACKDROPS } else { &[0] };
        let mut flat = Vec::new();
        for backdrop in backdrops {
            for (surface, alpha) in surfaces {
                let base = mix(*backdrop, surface, f32::from(alpha) / 255.0);
                flat.extend([base, over(self.bg_hover, base), over(self.bg_selected, base)]);
            }
        }
        flat
    }

    /// `start`, moved toward the theme's text colour until it holds the contrast floor
    /// against every one of `surfaces` (hue kept while lightness moves, then straight
    /// toward the text colour).
    pub fn visible_on(&self, start: u32, surfaces: &[u32]) -> u32 {
        let holds = |c: u32| surfaces.iter().all(|s| contrast(c, *s) >= AIM);
        if holds(start) {
            return start;
        }
        let lighter = contrast(self.text, 0x000000) > contrast(self.text, 0xffffff);
        let (h, s, mut l) = to_hsl(start);
        loop {
            l += if lighter { 0.01 } else { -0.01 };
            if !(0.0..=1.0).contains(&l) {
                break;
            }
            let c = from_hsl(h, s, l);
            if holds(c) {
                return c;
            }
        }
        // The end of the lightness scale was not enough: straight to the text colour.
        let mut t = 0.0;
        loop {
            let c = mix(start, self.text, t);
            if holds(c) || t >= 1.0 {
                return c;
            }
            t += 0.02;
        }
    }

    /// The colours of a slider for this palette, with glass `percent` opaque (None: opaque).
    /// Cached for the last palette asked about: a screen draws many sliders every frame.
    pub fn slider(&self, percent: Option<u8>) -> SliderColours {
        thread_local! {
            static LAST: std::cell::RefCell<Option<(Palette, Option<u8>, SliderColours)>> = const { std::cell::RefCell::new(None) };
        }
        if let Some((p, g, c)) = LAST.with(|l| *l.borrow())
            && p == *self
            && g == percent
        {
            return c;
        }
        let c = self.slider_uncached(percent);
        LAST.with(|l| *l.borrow_mut() = Some((*self, percent, c)));
        c
    }

    fn slider_uncached(&self, percent: Option<u8>) -> SliderColours {
        let surfaces = self.slider_surfaces(percent);
        let unfilled = self.visible_on(mix(self.bg_elevated, self.text, 0.35), &surfaces);
        let filled = self.visible_on(self.accent, &surfaces);
        SliderColours {
            unfilled,
            filled,
            thumb: crate::theme::on_colour(filled),
            open: self.visible_on(self.green, &surfaces),
            closed: self.visible_on(self.text_faint, &surfaces),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{DARK, LIGHT, MIDNIGHT, derive};

    /// Every palette a slider is drawn with: the built-in themes and the custom colour at
    /// its extremes (near-black, near-white, saturated hues, greys in between).
    fn palettes() -> Vec<(String, Palette)> {
        let mut all = vec![("dark".into(), DARK), ("midnight".into(), MIDNIGHT), ("light".into(), LIGHT)];
        for c in [
            0x000000, 0x050505, 0x101010, 0x2a4d8f, 0x404040, 0x808080, 0xbbbbbb, 0xf2e9c9, 0xfafafa, 0xffffff,
            0xff0000, 0x00ff00, 0x0000ff, 0xffff00, 0x00ffff, 0xff00ff, 0x7c8cff, 0x8b4513, 0x556b2f,
        ] {
            all.push((format!("custom {c:06x}"), derive(c)));
        }
        all
    }

    /// Opaque, and at each strength glass offers the palette.
    fn settings(p: &Palette) -> Vec<Option<u8>> {
        let mut all = vec![None];
        all.extend(glass::strengths(p).into_iter().map(Some));
        all.push(Some(glass::DEFAULT_OPACITY.max(glass::readable_floor(p))));
        all
    }

    #[test]
    fn every_slider_part_holds_three_to_one_on_every_surface_in_every_theme() {
        let mut failures = Vec::new();
        for (name, p) in palettes() {
            for percent in settings(&p) {
                let colours = p.slider(percent);
                for surface in p.slider_surfaces(percent) {
                    for (role, colour) in colours.roles() {
                        let ratio = contrast(colour, surface);
                        if ratio < NON_TEXT_CONTRAST {
                            failures.push(format!(
                                "{name} glass {percent:?}: {role} {colour:06x} on {surface:06x} is {ratio:.2}:1"
                            ));
                        }
                    }
                }
            }
        }
        assert!(failures.is_empty(), "{} failures, first: {:#?}", failures.len(), &failures[..failures.len().min(12)]);
    }

    #[test]
    fn the_thumb_face_reads_on_its_ring() {
        for (name, p) in palettes() {
            let c = p.slider(None);
            assert!(contrast(c.thumb, c.filled) >= 4.5, "{name}");
        }
    }

    #[test]
    fn the_old_colours_were_invisible_in_the_themes_that_were_reported() {
        // What the sliders drew before: the selected wash for the track, the accent for the fill.
        // The wash is under 1.2:1 on every surface of every theme.
        for (name, p) in palettes() {
            let old_track = over(p.bg_selected, p.bg_chat);
            assert!(contrast(old_track, p.bg_chat) < NON_TEXT_CONTRAST, "{name}");
        }
    }
}
