//! Vector drawing in logical pixels, on top of femtovg.

use crate::geom::{Pos, Rect};
use crate::kept::{Ink, Kept, Shape};
use femtovg::{Baseline, FontId, Paint};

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

/// What fills a shape, for drawings of things with light on them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shade {
    Flat(Color),
    /// From one colour at a point to another at a second point.
    Along(Pos, Pos, Color, Color),
    /// Around a point: the first colour up to one distance, the second from another one on.
    Around(Pos, (f32, f32), Color, Color),
}

impl From<Shade> for Ink {
    fn from(shade: Shade) -> Self {
        match shade {
            Shade::Flat(color) => Ink::Fill(color),
            Shade::Along(a, b, from, to) => Ink::Along(a, b, from, to),
            Shade::Around(c, reach, inner, outer) => Ink::Radial(c, reach, inner, outer),
        }
    }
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

/// Takes down what to draw. What is the same as in the last frame costs next to nothing.
pub struct Painter<'a> {
    pub(crate) canvas: &'a Canvas,
    pub(crate) fonts: Fonts,
    pub(crate) kept: &'a mut Kept,
    pub(crate) clip: Option<Rect>,
}

impl Painter<'_> {
    fn draw(&mut self, shape: Shape, ink: Ink) {
        self.kept.shape(shape, ink, self.clip);
    }

    pub fn rect(&mut self, r: Rect, color: Color) {
        self.draw(Shape::Rect(r), Ink::Fill(color));
    }

    /// Filled rounded rectangle.
    pub fn rrect(&mut self, r: Rect, radius: f32, color: Color) {
        self.draw(Shape::Rounded(r, radius), Ink::Fill(color));
    }

    /// Rounded rectangle outline, drawn inside `r`.
    pub fn rrect_stroke(&mut self, r: Rect, radius: f32, width: f32, color: Color) {
        let h = width * 0.5;
        let inner = Rect::new(r.x + h, r.y + h, r.w - width, r.h - width);
        self.draw(Shape::Rounded(inner, (radius - h).max(0.0)), Ink::Stroke(width, color, false));
    }

    /// Rounded rectangle filled with a top-to-bottom gradient.
    pub fn rrect_gradient(&mut self, r: Rect, radius: f32, top: Color, bottom: Color) {
        self.draw(Shape::Rounded(r, radius), Ink::Gradient((r.y, r.bottom()), top, bottom));
    }

    /// Soft drop shadow under a rounded rectangle.
    pub fn shadow(&mut self, r: Rect, radius: f32, blur: f32, color: Color) {
        let area = Rect::new(r.x - blur, r.y - blur, r.w + 2.0 * blur, r.h + 3.0 * blur);
        self.draw(Shape::Rect(area), Ink::Shadow(Rect::new(r.x, r.y + blur * 0.4, r.w, r.h), radius, blur, color));
    }

    pub fn line(&mut self, a: Pos, b: Pos, width: f32, color: Color) {
        self.polyline(&[a, b], width, color);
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
        self.kept.lines(points, false, Ink::Stroke(width, color, true), self.clip);
    }

    /// Closed filled polygon.
    pub fn polygon(&mut self, points: &[Pos], color: Color) {
        self.kept.lines(points, true, Ink::Fill(color), self.clip);
    }

    /// Closed polygon filled with a gradient from `top` at height `y0` to `bottom` at `y1`.
    pub fn polygon_gradient(&mut self, points: &[Pos], (y0, y1): (f32, f32), top: Color, bottom: Color) {
        self.kept.lines(points, true, Ink::Gradient((y0, y1), top, bottom), self.clip);
    }

    /// Closed polygon with light on it.
    pub fn polygon_shaded(&mut self, points: &[Pos], shade: Shade) {
        self.kept.lines(points, true, shade.into(), self.clip);
    }

    pub fn rrect_shaded(&mut self, r: Rect, radius: f32, shade: Shade) {
        self.draw(Shape::Rounded(r, radius), shade.into());
    }

    pub fn circle_shaded(&mut self, c: Pos, radius: f32, shade: Shade) {
        self.draw(Shape::Circle(c, radius), shade.into());
    }

    pub fn circle(&mut self, c: Pos, radius: f32, color: Color) {
        self.draw(Shape::Circle(c, radius), Ink::Fill(color));
    }

    pub fn circle_stroke(&mut self, c: Pos, radius: f32, width: f32, color: Color) {
        self.draw(Shape::Circle(c, radius), Ink::Stroke(width, color, false));
    }

    /// Arc from angle `a0` to `a1` (radians, clockwise from 3 o'clock), with round ends.
    pub fn arc(&mut self, c: Pos, radius: f32, a0: f32, a1: f32, width: f32, color: Color) {
        if (a1 - a0).abs() < 1e-4 {
            return;
        }
        self.draw(Shape::Arc(c, radius, a0.min(a1), a0.max(a1)), Ink::Stroke(width, color, true));
    }

    /// Draws text anchored at `at` (according to the alignment), vertically centred on `at.y`.
    pub fn text(&mut self, at: Pos, text: &str, style: Text) {
        self.kept.text(self.canvas, self.fonts, at, text, style, self.clip);
    }

    /// Draws text inside `r`, vertically centred, clipped to `r`.
    pub fn text_in(&mut self, r: Rect, text: &str, style: Text) {
        let x = match style.align {
            Align::Left => r.x,
            Align::Center => r.x + r.w * 0.5,
            Align::Right => r.right(),
        };
        let at = Pos::new(x, r.y + r.h * 0.5);
        if self.text_width(text, style) > r.w {
            self.clipped(r, |p| p.text(at, text, style));
        } else {
            self.text(at, text, style);
        }
    }

    pub fn text_width(&self, text: &str, style: Text) -> f32 {
        self.kept.width(self.canvas, self.fonts, text, style)
    }

    /// Has all of `r` painted anew when `tag` is not what it was in the last frame. Draws nothing
    /// itself. For thin things that move together, like strings side by side: painting around them
    /// once costs less than painting around each.
    pub fn together(&mut self, r: Rect, tag: u32) {
        let [a, b, c, _] = tag.to_le_bytes();
        self.rect(r, Color(a, b, c, 0));
    }

    /// A picture that fills all of `r` and is drawn only when `tag` (or its place) is not what it
    /// was the last time: for much detail behind things that move. `name` is its own in the window.
    /// `draw` must leave no gaps, and cannot use another still.
    pub fn still(&mut self, name: &'static str, r: Rect, tag: u64, draw: impl FnOnce(&mut Self)) {
        if self.kept.begin_still(name, r, tag) {
            let outer = self.clip.replace(r);
            draw(self);
            self.clip = outer;
            self.kept.end_still(name);
        }
        self.kept.still(name, r, self.clip);
    }

    /// Runs `draw` with everything outside `r` clipped away.
    pub fn clipped(&mut self, r: Rect, draw: impl FnOnce(&mut Self)) {
        let outer = self.clip;
        self.clip = Some(outer.map_or(r, |outer| outer.intersect(&r)));
        draw(self);
        self.clip = outer;
    }
}

fn text_paint(fonts: Fonts, style: Text) -> Paint {
    Paint::color(style.color.into())
        .with_font(&[if style.bold { fonts.bold } else { fonts.regular }])
        .with_font_size(style.size)
        .with_text_baseline(Baseline::Middle)
        .with_text_align(match style.align {
            Align::Left => femtovg::Align::Left,
            Align::Center => femtovg::Align::Center,
            Align::Right => femtovg::Align::Right,
        })
}

pub(crate) fn fill_text(canvas: &mut Canvas, fonts: Fonts, at: Pos, text: &str, style: Text) {
    let _ = canvas.fill_text(at.x, at.y, text, &text_paint(fonts, style));
}

pub(crate) fn measure(canvas: &Canvas, fonts: Fonts, text: &str, style: Text) -> f32 {
    canvas.measure_text(0.0, 0.0, text, &text_paint(fonts, style)).map_or(0.0, |m| m.width())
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
