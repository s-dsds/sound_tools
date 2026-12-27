//! Where everything is. Worked out anew for each drawing, and used by the mouse until the next.

use crate::numbers;
use hum_screen::{Cells, Font, Rect};

/// Columns left of the pictures, for their scales.
pub const GUTTER: i32 = 5;
/// Lines of the pictures that the numbers leave alone when they take more than one row of blocks.
const LEAST: i32 = 14;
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
        let (pool, rest) = area.split_left(match area.cols {
            180.. => 42,
            // From here on the numbers need every column there is.
            110.. => 35,
            cols => cols * 3 / 10,
        });
        let (_, editor) = rest.split_left(1);
        let (above, hint) = editor.split_bottom(1);
        let (above, info) = above.split_bottom(numbers::lines(editor.cols, above.rows - 1 - LEAST));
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

    /// The end of the last line, where it says that there are more numbers.
    pub fn more(&self) -> Cells {
        let cols = self.hint.cols.min(17);
        Cells { col: self.hint.right() - cols, cols, ..self.hint }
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
