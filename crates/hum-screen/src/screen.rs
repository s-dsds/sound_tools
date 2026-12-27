//! The pixel buffer, its clip rectangles, and what was written on it.

use crate::cells::{Grid, Label};
use crate::{Cells, Color, Font, Image, Rect};
use std::path::Path;

/// A picture in memory that is drawn on with colours, and printed on in cells of the chosen font.
///
/// Every function takes any numbers: what lies outside the buffer or the clip is not drawn. A colour
/// that is not opaque is mixed with what is there; the buffer itself always stays opaque.
#[derive(Clone)]
pub struct Screen {
    pub(crate) w: i32,
    pub(crate) h: i32,
    pub(crate) px: Vec<[u8; 4]>,
    clips: Vec<Rect>,
    pub(crate) clip: Rect,
    pub(crate) font: Font,
    /// One for each font.
    pub(crate) grids: [Grid; 2],
    pub(crate) labels: Vec<Label>,
}

impl Screen {
    /// A black screen of a size in pixels, with the font for reading chosen.
    pub fn new(width: i32, height: i32) -> Self {
        let mut screen = Self {
            w: 0,
            h: 0,
            px: Vec::new(),
            clips: Vec::new(),
            clip: Rect::default(),
            font: Font::Tall,
            grids: Default::default(),
            labels: Vec::new(),
        };
        screen.resize(width, height);
        screen
    }

    /// Changes the size. Everything on it is gone, and so are the clip rectangles.
    pub fn resize(&mut self, width: i32, height: i32) {
        (self.w, self.h) = (width.max(0), height.max(0));
        self.px.clear();
        self.px.resize(self.w as usize * self.h as usize, Color::BLACK.bytes());
        self.clips.clear();
        self.clip = self.area();
        for font in Font::ALL {
            self.grids[font.index()].resize(self.w / font.width(), self.h / font.height());
        }
        self.labels.clear();
    }

    /// Paints the whole screen, whatever the clip is, and forgets all text.
    pub fn clear(&mut self, color: Color) {
        self.px.fill(color.over(Color::BLACK).bytes());
        self.grids.iter_mut().for_each(Grid::clear);
        self.labels.clear();
    }

    pub fn width(&self) -> i32 {
        self.w
    }

    pub fn height(&self) -> i32 {
        self.h
    }

    /// All of it, in pixels.
    pub fn area(&self) -> Rect {
        Rect::new(0, 0, self.w, self.h)
    }

    /// The colour of a pixel, if it is on the screen.
    pub fn get(&self, x: i32, y: i32) -> Option<Color> {
        self.area().contains(x, y).then(|| Color::from_bytes(self.px[self.at(x, y)]))
    }

    /// Red, green, blue, alpha of every pixel, row by row from the top: as a texture wants it.
    pub fn pixels(&self) -> &[u8] {
        self.px.as_flattened()
    }

    /// The rectangle that is drawn in now.
    pub fn clip(&self) -> Rect {
        self.clip
    }

    /// The cells that lie in the clip as a whole.
    pub fn clip_cells(&self) -> Cells {
        let (clip, w, h) = (self.clip, self.font().width(), self.font().height());
        let (col, row) = ((clip.x + w - 1).div_euclid(w), (clip.y + h - 1).div_euclid(h));
        Cells::new(col, row, (clip.right().div_euclid(w) - col).max(0), (clip.bottom().div_euclid(h) - row).max(0))
    }

    /// From here on only what lies in this rectangle, and in the ones before it, is drawn.
    pub fn push_clip(&mut self, rect: Rect) {
        self.clips.push(self.clip);
        self.clip = self.clip.intersect(rect);
    }

    /// Back to the clip before the last one.
    pub fn pop_clip(&mut self) {
        self.clip = self.clips.pop().unwrap_or(self.area());
    }

    /// Draws with a clip that is taken off again at the end.
    pub fn clipped<R>(&mut self, rect: Rect, draw: impl FnOnce(&mut Self) -> R) -> R {
        self.push_clip(rect);
        let result = draw(self);
        self.pop_clip();
        result
    }

    pub fn font(&self) -> Font {
        self.font
    }

    /// Chooses the font, and with it the grid that columns and rows are counted in.
    pub fn set_font(&mut self, font: Font) {
        self.font = font;
    }

    /// Prints with another font and goes back to the one before.
    pub fn with_font<R>(&mut self, font: Font, draw: impl FnOnce(&mut Self) -> R) -> R {
        let before = std::mem::replace(&mut self.font, font);
        let result = draw(self);
        self.font = before;
        result
    }

    /// Whole columns of the chosen font.
    pub fn cols(&self) -> i32 {
        self.w / self.font.width()
    }

    /// Whole rows of the chosen font.
    pub fn rows(&self) -> i32 {
        self.h / self.font.height()
    }

    /// All whole cells of the chosen font.
    pub fn cells(&self) -> Cells {
        Cells::new(0, 0, self.cols(), self.rows())
    }

    /// The pixels of a rectangle of cells in the chosen font.
    pub fn rect_of(&self, cells: Cells) -> Rect {
        cells.pixels(self.font)
    }

    /// The cell of the chosen font a pixel lies in.
    pub fn cell_under(&self, x: i32, y: i32) -> (i32, i32) {
        (x.div_euclid(self.font.width()), y.div_euclid(self.font.height()))
    }

    /// A copy of a part of the screen.
    pub fn image(&self, rect: Rect) -> Image {
        let rect = rect.intersect(self.area());
        if rect.is_empty() {
            return Image::filled(0, 0, Color::NONE);
        }
        let rows = (rect.y..rect.bottom()).flat_map(|y| {
            let start = self.at(rect.x, y);
            self.px[start..start + rect.w as usize].iter().copied()
        });
        Image { w: rect.w, h: rect.h, px: rows.collect() }
    }

    pub fn to_png(&self) -> Vec<u8> {
        crate::image::encode(self.w, self.h, self.pixels())
    }

    pub fn save_png(&self, path: impl AsRef<Path>) -> std::io::Result<()> {
        std::fs::write(path, self.to_png())
    }

    /// Where a pixel is in the buffer. It has to be on the screen.
    #[inline]
    pub(crate) fn at(&self, x: i32, y: i32) -> usize {
        y as usize * self.w as usize + x as usize
    }
}
