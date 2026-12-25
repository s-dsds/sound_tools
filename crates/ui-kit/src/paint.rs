//! Vector drawing in logical pixels, on top of femtovg.

use crate::geom::{Pos, Rect};
use femtovg::{Baseline, FontId, LineCap, LineJoin, Paint, Path, Solidity};

pub type Canvas = femtovg::Canvas<femtovg::renderer::OpenGl>;

/// 8-bit sRGB colour with alpha.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color(pub u8, pub u8, pub u8, pub u8);

impl Color {
    pub const TRANSPARENT: Color = Color(0, 0, 0, 0);
    pub const BLACK: Color = Color(0, 0, 0, 255);
    pub const WHITE: Color = Color(255, 255, 255, 255);

    /// From `0xRRGGBB`.
    pub const fn hex(rgb: u32) -> Self {
        Self((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, 255)
    }

    /// Same colour with opacity multiplied by `a` (0..=1).
    pub fn alpha(self, a: f32) -> Self {
        Self(self.0, self.1, self.2, (f32::from(self.3) * a.clamp(0.0, 1.0)).round() as u8)
    }

    /// Blend towards `other`; `t` 0 is `self`, 1 is `other`.
    pub fn mix(self, other: Color, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let m = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
        Self(m(self.0, other.0), m(self.1, other.1), m(self.2, other.2), m(self.3, other.3))
    }
}

impl From<Color> for femtovg::Color {
    fn from(c: Color) -> Self {
        femtovg::Color::rgba(c.0, c.1, c.2, c.3)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// How a piece of text is drawn.
#[derive(Clone, Copy, Debug)]
pub struct Text {
    pub size: f32,
    pub color: Color,
    pub bold: bool,
    pub align: Align,
}

impl Text {
    pub const fn new(size: f32, color: Color) -> Self {
        Self { size, color, bold: false, align: Align::Left }
    }

    pub const fn bold(mut self) -> Self {
        self.bold = true;
        self
    }

    pub const fn align(mut self, align: Align) -> Self {
        self.align = align;
        self
    }
}

#[derive(Clone, Copy)]
pub struct Fonts {
    pub regular: FontId,
    pub bold: FontId,
}

pub struct Painter<'a> {
    pub canvas: &'a mut Canvas,
    pub fonts: Fonts,
}

impl Painter<'_> {
    pub fn rect(&mut self, r: Rect, color: Color) {
        let mut path = Path::new();
        path.rect(r.x, r.y, r.w, r.h);
        self.canvas.fill_path(&path, &Paint::color(color.into()));
    }

    /// Filled rounded rectangle.
    pub fn rrect(&mut self, r: Rect, radius: f32, color: Color) {
        let mut path = Path::new();
        path.rounded_rect(r.x, r.y, r.w, r.h, radius);
        self.canvas.fill_path(&path, &Paint::color(color.into()));
    }

    /// Rounded rectangle outline, drawn inside `r`.
    pub fn rrect_stroke(&mut self, r: Rect, radius: f32, width: f32, color: Color) {
        let h = width * 0.5;
        let mut path = Path::new();
        path.rounded_rect(r.x + h, r.y + h, r.w - width, r.h - width, (radius - h).max(0.0));
        self.canvas.stroke_path(&path, &Paint::color(color.into()).with_line_width(width));
    }

    /// Rounded rectangle filled with a top-to-bottom gradient.
    pub fn rrect_gradient(&mut self, r: Rect, radius: f32, top: Color, bottom: Color) {
        let mut path = Path::new();
        path.rounded_rect(r.x, r.y, r.w, r.h, radius);
        let paint = Paint::linear_gradient(r.x, r.y, r.x, r.bottom(), top.into(), bottom.into());
        self.canvas.fill_path(&path, &paint);
    }

    /// Soft drop shadow under a rounded rectangle.
    pub fn shadow(&mut self, r: Rect, radius: f32, blur: f32, color: Color) {
        let mut path = Path::new();
        path.rect(r.x - blur, r.y - blur, r.w + 2.0 * blur, r.h + 3.0 * blur);
        let paint =
            Paint::box_gradient(r.x, r.y + blur * 0.4, r.w, r.h, radius, blur, color.into(), Color::TRANSPARENT.into());
        self.canvas.fill_path(&path, &paint);
    }

    pub fn line(&mut self, a: Pos, b: Pos, width: f32, color: Color) {
        let mut path = Path::new();
        path.move_to(a.x, a.y);
        path.line_to(b.x, b.y);
        self.canvas.stroke_path(&path, &Paint::color(color.into()).with_line_width(width).with_line_cap(LineCap::Round));
    }

    /// One-pixel-crisp vertical line.
    pub fn vline(&mut self, x: f32, y0: f32, y1: f32, color: Color) {
        self.rect(Rect::new(x.round(), y0, 1.0, y1 - y0), color);
    }

    /// One-pixel-crisp horizontal line.
    pub fn hline(&mut self, x0: f32, x1: f32, y: f32, color: Color) {
        self.rect(Rect::new(x0, y.round(), x1 - x0, 1.0), color);
    }

    pub fn polyline(&mut self, points: &[Pos], width: f32, color: Color) {
        let Some(first) = points.first() else { return };
        let mut path = Path::new();
        path.move_to(first.x, first.y);
        for p in &points[1..] {
            path.line_to(p.x, p.y);
        }
        let paint = Paint::color(color.into())
            .with_line_width(width)
            .with_line_cap(LineCap::Round)
            .with_line_join(LineJoin::Round);
        self.canvas.stroke_path(&path, &paint);
    }

    /// Closed filled polygon.
    pub fn polygon(&mut self, points: &[Pos], color: Color) {
        let Some(first) = points.first() else { return };
        let mut path = Path::new();
        path.move_to(first.x, first.y);
        for p in &points[1..] {
            path.line_to(p.x, p.y);
        }
        path.close();
        self.canvas.fill_path(&path, &Paint::color(color.into()));
    }

    /// Closed polygon filled with a gradient from `top` at height `y0` to `bottom` at `y1`.
    pub fn polygon_gradient(&mut self, points: &[Pos], (y0, y1): (f32, f32), top: Color, bottom: Color) {
        let Some(first) = points.first() else { return };
        let mut path = Path::new();
        path.move_to(first.x, first.y);
        for p in &points[1..] {
            path.line_to(p.x, p.y);
        }
        path.close();
        let paint = Paint::linear_gradient(first.x, y0, first.x, y1, top.into(), bottom.into());
        self.canvas.fill_path(&path, &paint);
    }

    pub fn circle(&mut self, c: Pos, radius: f32, color: Color) {
        let mut path = Path::new();
        path.circle(c.x, c.y, radius);
        self.canvas.fill_path(&path, &Paint::color(color.into()));
    }

    pub fn circle_stroke(&mut self, c: Pos, radius: f32, width: f32, color: Color) {
        let mut path = Path::new();
        path.circle(c.x, c.y, radius);
        self.canvas.stroke_path(&path, &Paint::color(color.into()).with_line_width(width));
    }

    /// Arc from angle `a0` to `a1` (radians, clockwise from 3 o'clock), with round ends.
    pub fn arc(&mut self, c: Pos, radius: f32, a0: f32, a1: f32, width: f32, color: Color) {
        if (a1 - a0).abs() < 1e-4 {
            return;
        }
        let (a0, a1) = if a0 <= a1 { (a0, a1) } else { (a1, a0) };
        let mut path = Path::new();
        path.arc(c.x, c.y, radius, a0, a1, Solidity::Hole);
        self.canvas.stroke_path(&path, &Paint::color(color.into()).with_line_width(width).with_line_cap(LineCap::Round));
    }

    fn text_paint(&self, style: Text) -> Paint {
        let font = if style.bold { self.fonts.bold } else { self.fonts.regular };
        Paint::color(style.color.into())
            .with_font(&[font])
            .with_font_size(style.size)
            .with_text_baseline(Baseline::Middle)
            .with_text_align(match style.align {
                Align::Left => femtovg::Align::Left,
                Align::Center => femtovg::Align::Center,
                Align::Right => femtovg::Align::Right,
            })
    }

    /// Draws text anchored at `at` (according to the alignment), vertically centred on `at.y`.
    pub fn text(&mut self, at: Pos, text: &str, style: Text) {
        let paint = self.text_paint(style);
        let _ = self.canvas.fill_text(at.x, at.y, text, &paint);
    }

    /// Draws text inside `r`, vertically centred, clipped to `r`.
    pub fn text_in(&mut self, r: Rect, text: &str, style: Text) {
        let x = match style.align {
            Align::Left => r.x,
            Align::Center => r.x + r.w * 0.5,
            Align::Right => r.right(),
        };
        if self.text_width(text, style) > r.w {
            self.clipped(r, |p| p.text(Pos::new(x, r.y + r.h * 0.5), text, style));
        } else {
            self.text(Pos::new(x, r.y + r.h * 0.5), text, style);
        }
    }

    pub fn text_width(&self, text: &str, style: Text) -> f32 {
        let paint = self.text_paint(style);
        self.canvas.measure_text(0.0, 0.0, text, &paint).map_or(0.0, |m| m.width())
    }

    /// Runs `draw` with everything outside `r` clipped away.
    pub fn clipped(&mut self, r: Rect, draw: impl FnOnce(&mut Self)) {
        self.canvas.save();
        self.canvas.intersect_scissor(r.x, r.y, r.w, r.h);
        draw(self);
        self.canvas.restore();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors() {
        assert_eq!(Color::hex(0xff7a3d), Color(255, 122, 61, 255));
        assert_eq!(Color::WHITE.alpha(0.5).3, 128);
        assert_eq!(Color::BLACK.mix(Color::WHITE, 0.5), Color(128, 128, 128, 255));
    }
}
