//! Pictures to be copied onto a screen, and PNG.

use crate::{Color, Rect, Screen};
use std::path::Path;

/// A picture: a sprite, or a part of a screen that is kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub(crate) w: i32,
    pub(crate) h: i32,
    pub(crate) px: Vec<[u8; 4]>,
}

impl Image {
    pub fn filled(width: i32, height: i32, color: Color) -> Self {
        let (w, h) = (width.max(0), height.max(0));
        Self { w, h, px: vec![color.bytes(); w as usize * h as usize] }
    }

    /// A sprite in one colour, drawn as text: `#` is a pixel, anything else a hole.
    pub fn from_art(rows: &[&str], color: Color) -> Self {
        let width = rows.iter().map(|row| row.chars().count()).max().unwrap_or(0);
        let mut image = Self::filled(width as i32, rows.len() as i32, Color::NONE);
        for (y, row) in rows.iter().enumerate() {
            for (x, _) in row.chars().enumerate().filter(|(_, ch)| *ch == '#') {
                image.px[y * image.w as usize + x] = color.bytes();
            }
        }
        image
    }

    pub fn width(&self) -> i32 {
        self.w
    }

    pub fn height(&self) -> i32 {
        self.h
    }

    pub fn get(&self, x: i32, y: i32) -> Option<Color> {
        let inside = Rect::new(0, 0, self.w, self.h).contains(x, y);
        inside.then(|| Color::from_bytes(self.px[y as usize * self.w as usize + x as usize]))
    }

    /// Every pixel as a square of `scale` by `scale`.
    pub fn scaled(&self, scale: i32) -> Self {
        let scale = scale.max(1) as usize;
        let mut px = Vec::with_capacity(self.px.len() * scale * scale);
        for row in self.px.chunks(self.w.max(1) as usize) {
            for _ in 0..scale {
                px.extend(row.iter().flat_map(|p| std::iter::repeat_n(*p, scale)));
            }
        }
        Self { w: self.w * scale as i32, h: self.h * scale as i32, px }
    }

    pub fn to_png(&self) -> Vec<u8> {
        encode(self.w, self.h, self.px.as_flattened())
    }

    pub fn save_png(&self, path: impl AsRef<Path>) -> std::io::Result<()> {
        std::fs::write(path, self.to_png())
    }
}

impl Screen {
    /// Copies an image in with its top left corner at `x`, `y`, every pixel as a square of `scale` by
    /// `scale`. Where the image is transparent the screen stays.
    pub fn blit(&mut self, image: &Image, x: i32, y: i32, scale: i32) {
        self.copy_in(&image.px, (image.w, image.h), (x, y), scale);
    }

    /// Copies another screen in. Its text is not taken over, only its pixels.
    pub fn blit_screen(&mut self, other: &Screen, x: i32, y: i32, scale: i32) {
        self.copy_in(&other.px, (other.w, other.h), (x, y), scale);
    }

    fn copy_in(&mut self, from: &[[u8; 4]], (w, h): (i32, i32), (x, y): (i32, i32), scale: i32) {
        if scale < 1 {
            return;
        }
        let target = Rect::new(x, y, w.saturating_mul(scale), h.saturating_mul(scale)).intersect(self.clip);
        if target.is_empty() {
            return;
        }
        let source = |at: i32, origin: i32| ((i64::from(at) - i64::from(origin)) / i64::from(scale)) as usize;
        let mut solid = true;
        for ty in target.y..target.bottom() {
            let row = &from[source(ty, y) * w as usize..][..w as usize];
            for tx in target.x..target.right() {
                let color = Color::from_bytes(row[source(tx, x)]);
                solid &= color.a == 255;
                self.blend(tx, ty, color);
            }
        }
        if solid {
            self.forget(target);
        }
    }
}

/// An empty picture has no PNG; it gives no bytes.
pub(crate) fn encode(w: i32, h: i32, pixels: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    if w > 0 && h > 0 {
        let mut encoder = png::Encoder::new(&mut bytes, w as u32, h as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let written = encoder.write_header().and_then(|mut writer| writer.write_image_data(pixels));
        written.expect("writing to memory, with as many bytes as the size asks for");
    }
    bytes
}
