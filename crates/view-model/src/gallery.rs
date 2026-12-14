//! MSC4274 galleries (#905): the grid both clients draw, decided once here.
//!
//! A gallery is one message of many images/videos, so its tiles are drawn
//! from the moment the row appears, at the exact size the grid gives them:
//! a picture arriving late fills its tile, and nothing on screen moves
//! (AGENTS.md section 4). One item keeps its own shape, full width; two sit
//! side by side; three or four are a 2x2 grid; more show four with a "+N" on
//! the last tile. The tiles are squares of the same size (pictures cover
//! them, the viewer shows the whole one), so no tile depends on its picture
//! having loaded.

/// The most a gallery is drawn wide, like a single picture.
pub const MAX_WIDTH: f32 = 420.0;
/// Between two tiles, and between two rows.
pub const GAP: f32 = 2.0;
/// Tiles shown of a larger gallery; the last one carries the "+N".
pub const MOST_TILES: usize = 4;

/// One tile of the grid: which item it shows and where it is, in the
/// gallery's own coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    /// The gallery item it shows.
    pub index: usize,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// How many items are not shown, written on this tile ("+N").
    pub more: Option<usize>,
}

/// The grid of a gallery, its own width and height.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Grid {
    pub w: f32,
    pub h: f32,
    pub columns: usize,
    pub tiles: Vec<Tile>,
}

impl Grid {
    /// Every item of the gallery, in order (the ones behind "+N" too), for
    /// the viewer that opens a tile.
    pub fn shown(&self) -> usize {
        self.tiles.len()
    }
}

/// The grid of `items` in `available` px: each item's `(width, height)` from
/// its event (either may be missing).
pub fn grid(available: f32, items: &[(Option<u32>, Option<u32>)]) -> Grid {
    let w = available.max(0.0).min(MAX_WIDTH);
    match items.len() {
        0 => Grid::default(),
        1 => {
            let (tw, th) = one_size(w, items[0]);
            Grid {
                w: tw,
                h: th,
                columns: 1,
                tiles: vec![Tile {
                    index: 0,
                    x: 0.0,
                    y: 0.0,
                    w: tw,
                    h: th,
                    more: None,
                }],
            }
        }
        n => {
            // 2 to 4 tiles in this many rows, then "+N" on the last.
            let columns = 2;
            let cells = n.min(MOST_TILES);
            let cell = ((w - GAP) / columns as f32).max(0.0);
            let rows = cells.div_ceil(columns);
            let h = rows as f32 * cell + (rows.saturating_sub(1)) as f32 * GAP;
            let mut tiles = Vec::with_capacity(cells);
            for index in 0..cells {
                let column = index % columns;
                let row = index / columns;
                tiles.push(Tile {
                    index,
                    x: column as f32 * (cell + GAP),
                    y: row as f32 * (cell + GAP),
                    w: cell,
                    h: cell,
                    more: (n > cells && index + 1 == cells).then(|| n - cells),
                });
            }
            Grid {
                w,
                h,
                columns,
                tiles,
            }
        }
    }
}

/// One item's box: its own shape fitted into 420 x 360, like a single
/// picture, else a 4:3 box.
fn one_size(w: f32, (width, height): (Option<u32>, Option<u32>)) -> (f32, f32) {
    match (width, height) {
        (Some(sw), Some(sh)) if sw > 0 && sh > 0 => {
            let (sw, sh) = (sw as f32, sh as f32);
            let scale = (MAX_WIDTH / sw).min(360.0 / sh).min(1.0);
            ((sw * scale).round().max(1.0), (sh * scale).round().max(1.0))
        }
        _ => (w, (w * 0.75).round().max(1.0)),
    }
}

/// Whether several files sent together should be one gallery instead of
/// separate messages: two or more pictures or clips. Anything else (a file,
/// an audio clip, a single picture) goes on its own as before.
pub fn as_gallery(files: &[crate::composer::Attached]) -> bool {
    files.len() >= 2
        && files.iter().all(|file| {
            !file.spoiler
                && (file.mime.starts_with("image/") || file.mime.starts_with("video/"))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composer::Attached;

    fn file(name: &str, mime: &str) -> Attached {
        Attached {
            id: 0,
            name: name.into(),
            mime: mime.into(),
            bytes: Vec::new(),
            spoiler: false,
        }
    }

    #[test]
    fn one_picture_keeps_its_shape_at_full_width() {
        let g = grid(420.0, &[(Some(800), Some(400))]);
        assert_eq!((g.w, g.h), (420.0, 210.0));
        assert_eq!(g.tiles.len(), 1);
        assert_eq!(
            g.tiles[0],
            Tile {
                index: 0,
                x: 0.0,
                y: 0.0,
                w: 420.0,
                h: 210.0,
                more: None
            }
        );
        // Taller than 360: fitted, not cropped.
        let tall = grid(420.0, &[(Some(300), Some(600))]);
        assert_eq!((tall.w, tall.h), (180.0, 360.0));
    }

    #[test]
    fn two_pictures_sit_side_by_side() {
        let g = grid(420.0, &[(Some(800), Some(400)), (Some(300), Some(600))]);
        assert_eq!(g.columns, 2);
        assert_eq!(g.tiles.len(), 2);
        assert_eq!((g.tiles[0].x, g.tiles[1].x), (0.0, 211.0));
        assert_eq!(g.tiles[0].y, g.tiles[1].y);
        assert_eq!(g.tiles[0].w, g.tiles[1].w);
        assert_eq!(g.tiles[0].w, 209.0);
    }

    #[test]
    fn three_and_four_are_a_two_by_two_grid() {
        for n in 3..=4 {
            let items: Vec<_> = (0..n).map(|_| (Some(800), Some(400))).collect();
            let g = grid(420.0, &items);
            assert_eq!(g.columns, 2, "{n} items");
            assert_eq!(g.tiles.len(), n);
            assert_eq!(g.h, 2.0 * 209.0 + GAP);
            for (i, tile) in g.tiles.iter().enumerate() {
                assert_eq!((tile.x, tile.y), if i < 2 { (i as f32 * 211.0, 0.0) } else { ((i - 2) as f32 * 211.0, 211.0) });
            }
        }
    }

    #[test]
    fn more_than_four_show_four_with_the_rest_counted_on_the_last() {
        let items: Vec<_> = (0..7).map(|_| (Some(640), Some(480))).collect();
        let g = grid(420.0, &items);
        assert_eq!(g.tiles.len(), 4);
        assert_eq!(g.tiles[0].more, None);
        assert_eq!(g.tiles[3].more, Some(3), "7 items: 4 shown, 3 more");
        assert_eq!(g.tiles[3].index, 3);
    }

    #[test]
    fn nothing_is_wider_than_a_picture_and_an_empty_gallery_is_empty() {
        assert_eq!(grid(900.0, &[(Some(10), Some(10))]).w, 10.0);
        assert_eq!(grid(900.0, &[]), Grid::default());
        let g = grid(100.0, &[(None, None), (None, None)]);
        assert_eq!(g.w, 100.0);
        assert_eq!((g.w, g.h), (100.0, 49.0));
    }

    #[test]
    fn several_pictures_or_clips_make_one_gallery_and_anything_else_does_not() {
        assert!(as_gallery(&[file("a.png", "image/png"), file("b.png", "image/png")]));
        assert!(as_gallery(&[file("a.png", "image/png"), file("b.mp4", "video/mp4")]));
        assert!(!as_gallery(&[file("a.png", "image/png")]));
        assert!(!as_gallery(&[file("a.png", "image/png"), file("b.txt", "text/plain")]));
        assert!(!as_gallery(&[file("a.mp3", "audio/mpeg"), file("b.mp3", "audio/mpeg")]));
    }
}
