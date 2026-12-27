//! Where everything is. Worked out anew for each drawing, and used by the mouse until the next.

use hum_screen::{Cells, Font, Rect};

/// Columns left of the pictures, for their scales.
pub const GUTTER: i32 = 5;
/// Lines of numbers under the wave.
const INFO: i32 = 4;
/// Pixels above the wave in which the loop lies.
pub const BAND: i32 = 7;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Layout {
    pub pool: Cells,
    pub editor: Cells,
    pub overview: Rect,
    pub ruler: Rect,
    /// The numbers of the slices, and under them the band of the loop.
    pub flags: Rect,
    pub wave: Rect,
    pub info: Cells,
    pub hint: Cells,
    /// Where the menu opens by key.
    pub menu: (i32, i32),
}

impl Layout {
    pub fn new(area: Cells, font: Font) -> Self {
        let (pool, rest) = area.split_left(if area.cols >= 180 { 42 } else { 35 });
        let (_, editor) = rest.split_left(1);
        let (above, hint) = editor.split_bottom(1);
        let (above, info) = above.split_bottom(INFO);
        let (_, below) = above.split_top(1);
        let picture = below.split_left(GUTTER).1;
        let high = font.height();
        let all = picture.pixels(font);
        let part = |top: i32, h: i32| Rect { y: all.y + top, h: h.max(0), ..all };
        let overview = 2 * 16;
        let (ruler, flags, wave) = (overview + 4, overview + 4 + high, overview + 4 + 2 * high + BAND);
        Self {
            pool,
            editor,
            overview: part(0, overview),
            ruler: part(ruler, high),
            flags: part(flags, high + BAND),
            wave: part(wave, all.h - wave - 4),
            info,
            hint,
            menu: (editor.col + GUTTER + 2, editor.row + 6),
        }
    }

    /// All pictures with the space between them.
    pub fn ground(&self) -> Rect {
        Rect { h: (self.wave.bottom() + 4 - self.overview.y).max(0), ..self.overview }
    }

    /// Everything from the numbers of the slices to the bottom of the wave.
    pub fn pictures(&self) -> Rect {
        Rect { h: self.wave.bottom() - self.flags.y, ..self.flags }
    }
}
