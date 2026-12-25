//! Repaints only what changed.
//!
//! An app describes its whole window every frame, but most of it is the same as the frame before.
//! So [`Painter`](crate::Painter) only writes down what to draw. The list is compared with that of
//! the last frame, and the areas where they differ are painted again on an image that is kept.

use crate::geom::{Pos, Rect};
use crate::paint::{fill_text, measure, Canvas, Color, Fonts, Text};
use femtovg::{ImageFlags, ImageId, LineCap, LineJoin, Paint, Path, PixelFormat, RenderTarget, Solidity};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;

/// What paths and shaders draw beyond the exact shape, in logical pixels.
const FRINGE: f32 = 1.5;
/// How far a drawn line may be from its points, in logical pixels: too little to see.
const SLOPPY: f32 = 0.1;
/// More areas than this are joined.
const MAX_AREAS: usize = 24;
/// Joining two areas may add this many pixels: about what a further pass over the list costs.
const JOIN_SLACK: f32 = 3000.0;
/// Text widths remembered before starting over.
const MAX_WIDTHS: usize = 4096;

#[derive(Clone, Debug)]
pub(crate) enum Shape {
    Rect(Rect),
    Rounded(Rect, f32),
    Circle(Pos, f32),
    Arc(Pos, f32, f32, f32),
    /// A range of the points; closed or not.
    Lines(Range<usize>, bool),
    /// A range of the characters, drawn at a place.
    Text(Range<usize>, Pos, Text),
    /// One of the stills, and what it covers.
    Still(usize, Rect),
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Ink {
    Fill(Color),
    /// Width, colour, and whether ends and corners are round.
    Stroke(f32, Color, bool),
    /// From one colour at a height to another at a second height.
    Gradient((f32, f32), Color, Color),
    /// From one colour at a point to another at a second point.
    Along(Pos, Pos, Color, Color),
    /// Around a point: from one colour at a distance to another at a greater one.
    Radial(Pos, (f32, f32), Color, Color),
    /// Around a rectangle: radius, blur.
    Shadow(Rect, f32, f32, Color),
}

struct Op {
    shape: Shape,
    ink: Ink,
    clip: Option<Rect>,
}

/// What an operation was, and the area it may have touched.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Mark {
    print: u64,
    area: Rect,
}

#[derive(Default)]
struct List {
    ops: Vec<Op>,
    marks: Vec<Mark>,
    points: Vec<Pos>,
    chars: String,
}

/// A part of the window with much in it that hardly ever changes, painted once on an image of its
/// own. What moves in front of it then costs one copy instead of all that lies behind.
struct Still {
    name: &'static str,
    /// Of what was drawn, by the app's account, and where.
    print: u64,
    list: List,
    image: Option<(ImageId, u32, u32)>,
    painted: bool,
}

/// The drawing of the last frame, and the one being written down.
#[derive(Default)]
pub(crate) struct Kept {
    now: List,
    before: Vec<Mark>,
    stills: Vec<Still>,
    /// The list of the window while that of a still is written down.
    outer: Option<List>,
    image: Option<(ImageId, u32, u32)>,
    scale: f32,
    widths: RefCell<HashMap<u64, f32>>,
}

/// A fingerprint of numbers.
#[derive(Clone, Copy)]
struct Print(u64);

impl Print {
    fn new(kind: u64) -> Self {
        Self(0x9e37_79b9_7f4a_7c15).add(kind)
    }

    fn add(self, v: u64) -> Self {
        let x = (self.0 ^ v).wrapping_mul(0xff51_afd7_ed55_8ccd);
        Self((x ^ (x >> 32)).wrapping_mul(0xc4ce_b9fe_1a85_ec53).rotate_left(29))
    }

    fn pair(self, a: f32, b: f32) -> Self {
        self.add(u64::from(a.to_bits()) << 32 | u64::from(b.to_bits()))
    }

    fn rect(self, r: Rect) -> Self {
        self.pair(r.x, r.y).pair(r.w, r.h)
    }

    fn color(self, c: Color) -> Self {
        self.add(u64::from(u32::from_be_bytes([c.0, c.1, c.2, c.3])))
    }

    fn text(self, text: &str) -> Self {
        text.as_bytes().chunks(8).fold(self.add(text.len() as u64), |print, chunk| {
            let mut word = [0; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            print.add(u64::from_le_bytes(word))
        })
    }
}

fn grown(r: Rect, by: f32) -> Rect {
    Rect::new(r.x - by, r.y - by, r.w + 2.0 * by, r.h + 2.0 * by)
}

fn around(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.x.min(b.x), a.y.min(b.y));
    Rect::new(x, y, a.right().max(b.right()) - x, a.bottom().max(b.bottom()) - y)
}

fn is_empty(r: Rect) -> bool {
    // Also true of areas that are not numbers.
    !(r.w > 0.0 && r.h > 0.0)
}

impl Kept {
    /// Writes down one operation. `area` is what the shape covers before any stroke.
    fn push(&mut self, shape: Shape, ink: Ink, clip: Option<Rect>, print: Print, area: Rect) {
        let (print, spread) = match ink {
            Ink::Fill(c) => (print.add(1).color(c), 0.0),
            Ink::Stroke(w, c, round) => (print.add(2 + u64::from(round)).pair(w, 0.0).color(c), if round { w * 0.5 } else { w }),
            Ink::Gradient((y0, y1), top, bottom) => (print.add(4).pair(y0, y1).color(top).color(bottom), 0.0),
            Ink::Along(a, b, from, to) => (print.add(7).pair(a.x, a.y).pair(b.x, b.y).color(from).color(to), 0.0),
            Ink::Radial(c, (r0, r1), inner, outer) => (print.add(8).pair(c.x, c.y).pair(r0, r1).color(inner).color(outer), 0.0),
            Ink::Shadow(r, radius, blur, c) => (print.add(5).rect(r).pair(radius, blur).color(c), 0.0),
        };
        let mut area = grown(area, spread + FRINGE);
        let mut print = print;
        if let Some(clip) = clip {
            print = print.add(6).rect(clip);
            area = area.intersect(&grown(clip, FRINGE));
        }
        self.now.marks.push(Mark { print: print.0, area });
        self.now.ops.push(Op { shape, ink, clip });
    }

    pub fn shape(&mut self, shape: Shape, ink: Ink, clip: Option<Rect>) {
        let (print, area) = match &shape {
            Shape::Rect(r) => (Print::new(1).rect(*r), *r),
            Shape::Rounded(r, radius) => (Print::new(2).rect(*r).pair(*radius, 0.0), *r),
            Shape::Circle(c, r) => (Print::new(3).pair(c.x, c.y).pair(*r, 0.0), Rect::new(c.x - r, c.y - r, 2.0 * r, 2.0 * r)),
            Shape::Arc(c, r, a0, a1) => {
                (Print::new(4).pair(c.x, c.y).pair(*r, 0.0).pair(*a0, *a1), Rect::new(c.x - r, c.y - r, 2.0 * r, 2.0 * r))
            }
            // These have ways of their own.
            Shape::Lines(..) | Shape::Text(..) | Shape::Still(..) => return,
        };
        self.push(shape, ink, clip, print, area);
    }

    pub fn lines(&mut self, points: &[Pos], closed: bool, ink: Ink, clip: Option<Rect>) {
        let Some(first) = points.first() else { return };
        let mut print = Print::new(5 + u64::from(closed));
        let (mut lo, mut hi) = (*first, *first);
        for p in points {
            print = print.pair(p.x, p.y);
            lo = Pos::new(lo.x.min(p.x), lo.y.min(p.y));
            hi = Pos::new(hi.x.max(p.x), hi.y.max(p.y));
        }
        let start = self.now.points.len();
        self.now.points.extend_from_slice(points);
        let area = Rect::new(lo.x, lo.y, hi.x - lo.x, hi.y - lo.y);
        self.push(Shape::Lines(start..self.now.points.len(), closed), ink, clip, print, area);
    }

    pub fn text(&mut self, canvas: &Canvas, fonts: Fonts, at: Pos, text: &str, style: Text, clip: Option<Rect>) {
        let width = self.width(canvas, fonts, text, style);
        let left = match style.align {
            crate::Align::Left => at.x,
            crate::Align::Center => at.x - width * 0.5,
            crate::Align::Right => at.x - width,
        };
        // Letters may lean out of their line and their place.
        let area = Rect::new(left - 0.3 * style.size, at.y - style.size, width + 0.6 * style.size, 2.0 * style.size);
        let print = Print::new(7).pair(at.x, at.y).pair(style.size, 0.0).add(style.align as u64 * 2 + u64::from(style.bold)).text(text);
        let start = self.now.chars.len();
        self.now.chars.push_str(text);
        self.push(Shape::Text(start..self.now.chars.len(), at, style), Ink::Fill(style.color), clip, print, area);
    }

    /// Starts a still unless it is known already; what is written down until [`Kept::end_still`]
    /// is what it shows. Not inside another.
    pub fn begin_still(&mut self, name: &'static str, area: Rect, tag: u64) -> bool {
        let print = Print::new(9).text(name).add(tag).rect(area).0;
        if self.outer.is_some() || self.stills.iter().any(|s| s.name == name && s.print == print) {
            return false;
        }
        let i = self.stills.iter().position(|s| s.name == name).unwrap_or_else(|| {
            self.stills.push(Still { name, print, list: List::default(), image: None, painted: false });
            self.stills.len() - 1
        });
        self.stills[i].print = print;
        self.stills[i].painted = false;
        self.outer = Some(std::mem::take(&mut self.now));
        true
    }

    pub fn end_still(&mut self, name: &str) {
        let Some(outer) = self.outer.take() else { return };
        let list = std::mem::replace(&mut self.now, outer);
        if let Some(still) = self.stills.iter_mut().find(|s| s.name == name) {
            still.list = list;
        }
    }

    /// Puts a still where it belongs.
    pub fn still(&mut self, name: &str, area: Rect, clip: Option<Rect>) {
        if let Some(i) = self.stills.iter().position(|s| s.name == name) {
            let print = Print(self.stills[i].print);
            self.push(Shape::Still(i, area), Ink::Fill(Color::BLACK), clip, print, area);
        }
    }

    /// The width of `text`, measured once.
    pub fn width(&self, canvas: &Canvas, fonts: Fonts, text: &str, style: Text) -> f32 {
        let key = Print::new(8).pair(style.size, 0.0).add(u64::from(style.bold)).text(text).0;
        let mut widths = self.widths.borrow_mut();
        if widths.len() > MAX_WIDTHS {
            widths.clear();
        }
        *widths.entry(key).or_insert_with(|| measure(canvas, fonts, text, style))
    }

    /// Forgets the last frame: the next is painted whole.
    #[cfg(feature = "snapshot")]
    pub fn forget(&mut self) {
        self.before.clear();
        self.stills.iter_mut().for_each(|s| s.painted = false);
        if let Some(image) = &mut self.image {
            image.1 = 0;
        }
    }

    /// Before a frame is written down. The canvas is already set to `scale`.
    pub fn begin(&mut self, scale: f32) {
        self.now.ops.clear();
        self.now.marks.clear();
        self.now.points.clear();
        self.now.chars.clear();
        if self.scale != scale {
            self.scale = scale;
            self.widths.borrow_mut().clear();
            self.before.clear();
            self.stills.iter_mut().for_each(|s| s.painted = false);
            if let Some(image) = &mut self.image {
                image.1 = 0;
            }
        }
    }

    /// Paints the stills of this frame that are not painted yet.
    fn develop(&mut self, canvas: &mut Canvas, fonts: Fonts, bg: Color) {
        for op in &self.now.ops {
            let Shape::Still(i, area) = op.shape else { continue };
            let still = &mut self.stills[i];
            if still.painted {
                continue;
            }
            let area = whole(area, self.scale);
            let (width, height) = (area.w as u32, area.h as u32);
            if !still.image.is_some_and(|(_, w, h)| (w, h) == (width, height)) {
                if let Some((old, ..)) = still.image.take() {
                    canvas.delete_image(old);
                }
                still.image = new_image(canvas, width, height);
            }
            // Without an image the still is painted from its list each time.
            if let Some((image, ..)) = still.image {
                canvas.set_render_target(RenderTarget::Image(image));
                still.list.paint(canvas, fonts, self.scale, area, Pos::new(area.x, area.y), bg, &[]);
            }
            still.painted = true;
        }
        canvas.set_render_target(RenderTarget::Screen);
    }

    /// Puts the frame written down on the screen, `width` x `height` physical pixels.
    pub fn show(&mut self, canvas: &mut Canvas, fonts: Fonts, width: u32, height: u32, bg: Color) {
        let scale = self.scale;
        let window = Rect::new(0.0, 0.0, width as f32, height as f32);
        let known = self.image.is_some_and(|(_, w, h)| (w, h) == (width, height));
        if !known {
            if let Some((old, ..)) = self.image.take() {
                canvas.delete_image(old);
            }
            self.image = new_image(canvas, width, height);
        }
        let areas = if known { changes(&self.before, &self.now.marks, scale, window) } else { vec![window] };
        self.before.clone_from(&self.now.marks);
        self.develop(canvas, fonts, bg);
        let origin = Pos::new(0.0, 0.0);

        let Some((image, ..)) = self.image else {
            // No memory for an image: straight onto the screen, all of it.
            self.now.paint(canvas, fonts, scale, window, origin, bg, &self.stills);
            return;
        };
        if !areas.is_empty() {
            canvas.set_render_target(RenderTarget::Image(image));
            for area in areas {
                self.now.paint(canvas, fonts, scale, area, origin, bg, &self.stills);
            }
            canvas.set_render_target(RenderTarget::Screen);
        }
        canvas.reset();
        canvas.clear_rect(0, 0, width, height, bg.into());
        let mut path = Path::new();
        path.rect(0.0, 0.0, window.w, window.h);
        canvas.fill_path(&path, &Paint::image(image, 0.0, 0.0, window.w, window.h, 0.0, 1.0).with_anti_alias(false));
    }
}

fn new_image(canvas: &mut Canvas, width: u32, height: u32) -> Option<(ImageId, u32, u32)> {
    let flags = ImageFlags::FLIP_Y | ImageFlags::PREMULTIPLIED | ImageFlags::NEAREST;
    let image = canvas.create_image_empty(width as usize, height as usize, PixelFormat::Rgba8, flags);
    image.ok().map(|id| (id, width, height))
}

/// The physical pixels that an area in logical ones touches.
fn whole(r: Rect, scale: f32) -> Rect {
    let (x, y) = ((r.x * scale).floor(), (r.y * scale).floor());
    Rect::new(x, y, (r.right() * scale).ceil() - x, (r.bottom() * scale).ceil() - y)
}

/// The areas, in whole physical pixels, in which two lists of operations may look different.
///
/// Outside of them there are only operations that both lists have in the same order.
fn changes(before: &[Mark], now: &[Mark], scale: f32, window: Rect) -> Vec<Rect> {
    let mut areas = Vec::new();
    let mut add = |mark: &Mark| {
        let whole = whole(mark.area, scale).intersect(&window);
        if !is_empty(whole) {
            join(&mut areas, whole);
        }
    };
    let same = before.iter().zip(now).take_while(|(a, b)| a == b).count();
    let (before, now) = (&before[same..], &now[same..]);
    let same = before.iter().rev().zip(now.iter().rev()).take_while(|(a, b)| a == b).count();
    let (before, now) = (&before[..before.len() - same], &now[..now.len() - same]);

    let mut places: Vec<(u64, usize)> = before.iter().enumerate().map(|(i, m)| (m.print, i)).collect();
    places.sort_unstable();
    let mut next = 0;
    for mark in now {
        let found = places.get(places.partition_point(|p| *p < (mark.print, next)));
        match found {
            Some(&(print, i)) if print == mark.print => {
                before[next..i].iter().for_each(&mut add);
                next = i + 1;
            }
            _ => add(mark),
        }
    }
    before[next..].iter().for_each(&mut add);
    areas
}

/// Adds an area to the list, as one with others where that costs little.
fn join(areas: &mut Vec<Rect>, mut new: Rect) {
    let size = |r: Rect| r.w * r.h;
    while let Some(i) = areas.iter().position(|r| size(around(*r, new)) <= size(*r) + size(new) + JOIN_SLACK) {
        new = around(areas.swap_remove(i), new);
    }
    if areas.len() >= MAX_AREAS {
        new = areas.drain(..).fold(new, around);
    }
    areas.push(new);
}

impl Op {
    /// Paints every pixel of `area` in a colour nothing shines through.
    fn hides(&self, area: Rect) -> bool {
        let Ink::Fill(Color(.., 255)) = self.ink else { return false };
        if self.clip.is_some() {
            return false;
        }
        // Not counting the soft pixels of an edge, nor the corners.
        let within = |r: Rect| area.x >= r.x && area.y >= r.y && area.right() <= r.right() && area.bottom() <= r.bottom();
        match self.shape {
            Shape::Rect(r) | Shape::Still(_, r) => within(grown(r, -1.0)),
            Shape::Rounded(r, radius) => {
                let (r, radius) = (grown(r, -1.0), radius.max(0.0));
                within(Rect::new(r.x + radius, r.y, r.w - 2.0 * radius, r.h)) || within(Rect::new(r.x, r.y + radius, r.w, r.h - 2.0 * radius))
            }
            _ => false,
        }
    }
}

/// The part of a line from the first to the last piece that comes near `area`.
fn seen(line: &[Pos], area: Rect) -> &[Pos] {
    let near = |w: &[Pos]| {
        let (a, b) = (w[0], w[1]);
        a.x.min(b.x) <= area.right() && a.x.max(b.x) >= area.x && a.y.min(b.y) <= area.bottom() && a.y.max(b.y) >= area.y
    };
    let first = line.windows(2).position(near);
    let last = line.windows(2).rposition(near);
    match (first, last) {
        (Some(first), Some(last)) => &line[first..=last + 1],
        // A single point is still a dot.
        _ if line.len() < 2 => line,
        _ => &[],
    }
}

/// Gives the points after the first that it takes to draw the line through all of them.
fn needed(points: &[Pos], take: &mut impl FnMut(Pos)) {
    let (Some(a), Some(b)) = (points.first(), points.last()) else { return };
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length = dx * dx + dy * dy;
    let mut far = (SLOPPY * SLOPPY, 0);
    for (i, p) in points.iter().enumerate().skip(1).take(points.len().saturating_sub(2)) {
        let (x, y) = (p.x - a.x, p.y - a.y);
        let along = if length > 0.0 { ((x * dx + y * dy) / length).clamp(0.0, 1.0) } else { 0.0 };
        let (x, y) = (x - along * dx, y - along * dy);
        let off = x * x + y * y;
        if off > far.0 {
            far = (off, i);
        }
    }
    if far.1 > 0 {
        needed(&points[..=far.1], take);
        needed(&points[far.1..], take);
    } else if points.len() > 1 {
        take(*b);
    }
}

impl List {
    /// Paints all there is in `area` (physical pixels) and nothing outside it, on an image that
    /// begins at `origin`.
    #[allow(clippy::too_many_arguments)]
    fn paint(&self, canvas: &mut Canvas, fonts: Fonts, scale: f32, area: Rect, origin: Pos, bg: Color, stills: &[Still]) {
        canvas.reset();
        canvas.clear_rect((area.x - origin.x) as u32, (area.y - origin.y) as u32, area.w as u32, area.h as u32, bg.into());
        canvas.translate(-origin.x, -origin.y);
        canvas.scale(scale, scale);
        let area = Rect::new(area.x / scale, area.y / scale, area.w / scale, area.h / scale);
        self.run(canvas, fonts, scale, area, stills);
    }

    fn run(&self, canvas: &mut Canvas, fonts: Fonts, scale: f32, area: Rect, stills: &[Still]) {
        // What lies under something opaque that fills the area need not be painted.
        let first = self.ops.iter().rposition(|op| op.hides(area)).unwrap_or(0);
        for (op, mark) in self.ops[first..].iter().zip(&self.marks[first..]) {
            if is_empty(mark.area.intersect(&area)) {
                continue;
            }
            let inside = op.clip.map_or(area, |clip| clip.intersect(&area));
            if is_empty(inside) {
                continue;
            }
            canvas.scissor(inside.x, inside.y, inside.w, inside.h);
            let Shape::Still(i, r) = op.shape else {
                self.draw(canvas, fonts, op, inside);
                continue;
            };
            match stills.get(i) {
                Some(Still { image: Some((image, ..)), .. }) => {
                    // Pixel on pixel.
                    let r = whole(r, scale);
                    let mut path = Path::new();
                    path.rect(r.x, r.y, r.w, r.h);
                    canvas.save();
                    canvas.reset_transform();
                    canvas.fill_path(&path, &Paint::image(*image, r.x, r.y, r.w, r.h, 0.0, 1.0).with_anti_alias(false));
                    canvas.restore();
                }
                Some(still) => still.list.run(canvas, fonts, scale, inside, &[]),
                None => {}
            }
        }
    }

    /// `inside` is all that will be seen of it.
    fn draw(&self, canvas: &mut Canvas, fonts: Fonts, op: &Op, inside: Rect) {
        let mut path = Path::new();
        match &op.shape {
            Shape::Rect(r) => path.rect(r.x, r.y, r.w, r.h),
            Shape::Rounded(r, radius) => path.rounded_rect(r.x, r.y, r.w, r.h, *radius),
            Shape::Circle(c, r) => path.circle(c.x, c.y, *r),
            Shape::Arc(c, r, a0, a1) => path.arc(c.x, c.y, *r, *a0, *a1, Solidity::Hole),
            Shape::Lines(range, closed) => {
                let points = &self.points[range.clone()];
                let mut line = vec![points[0]];
                needed(points, &mut |p| line.push(p));
                let line = match op.ink {
                    Ink::Stroke(width, ..) if !closed => seen(&line, grown(inside, width + FRINGE)),
                    _ => &line[..],
                };
                let Some((first, rest)) = line.split_first() else { return };
                path.move_to(first.x, first.y);
                rest.iter().for_each(|p| path.line_to(p.x, p.y));
                if *closed {
                    path.close();
                }
            }
            Shape::Still(..) => return,
            Shape::Text(range, at, style) => return fill_text(canvas, fonts, *at, &self.chars[range.clone()], *style),
        }
        match op.ink {
            Ink::Fill(color) => canvas.fill_path(&path, &Paint::color(color.into())),
            Ink::Stroke(width, color, round) => {
                let mut paint = Paint::color(color.into()).with_line_width(width);
                if round {
                    // Round corners take most of the time of a long curve, and it has none to see.
                    let curve = matches!(&op.shape, Shape::Lines(range, _) if range.len() > 8);
                    paint = paint.with_line_cap(LineCap::Round).with_line_join(if curve { LineJoin::Bevel } else { LineJoin::Round });
                }
                canvas.stroke_path(&path, &paint);
            }
            Ink::Gradient((y0, y1), top, bottom) => {
                canvas.fill_path(&path, &Paint::linear_gradient(0.0, y0, 0.0, y1, top.into(), bottom.into()));
            }
            Ink::Along(a, b, from, to) => {
                canvas.fill_path(&path, &Paint::linear_gradient(a.x, a.y, b.x, b.y, from.into(), to.into()));
            }
            Ink::Radial(c, (r0, r1), inner, outer) => {
                canvas.fill_path(&path, &Paint::radial_gradient(c.x, c.y, r0, r1, inner.into(), outer.into()));
            }
            Ink::Shadow(r, radius, blur, color) => {
                let clear = Color::TRANSPARENT.into();
                canvas.fill_path(&path, &Paint::box_gradient(r.x, r.y, r.w, r.h, radius, blur, color.into(), clear));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: Rect = Rect::new(0.0, 0.0, 1000.0, 1000.0);

    fn mark(print: u64, x: f32) -> Mark {
        Mark { print, area: Rect::new(x, 10.0, 10.0, 100.0) }
    }

    #[test]
    fn nothing_changed_paints_nothing() {
        let list = [mark(1, 0.0), mark(2, 500.0), mark(1, 0.0)];
        assert!(changes(&list, &list, 1.0, WINDOW).is_empty());
    }

    #[test]
    fn what_came_went_or_moved_is_painted_and_nothing_else() {
        let (a, b, c) = (mark(1, 0.0), mark(2, 400.0), mark(3, 800.0));
        assert_eq!(changes(&[a, c], &[a, b, c], 1.0, WINDOW), [b.area]);
        assert_eq!(changes(&[a, b, c], &[a, c], 1.0, WINDOW), [b.area]);
        let moved = mark(4, 600.0);
        assert_eq!(changes(&[a, b, c], &[a, moved, c], 1.0, WINDOW), [moved.area, b.area]);
    }

    #[test]
    fn a_new_order_is_a_change() {
        let (a, b) = (mark(1, 0.0), mark(2, 5.0));
        let areas = changes(&[a, b], &[b, a], 1.0, WINDOW);
        let overlap = a.area.intersect(&b.area);
        assert!(areas.iter().any(|r| r.intersect(&overlap) == overlap), "{areas:?}");
    }

    #[test]
    fn areas_are_whole_pixels_inside_the_window() {
        let odd = Mark { print: 1, area: Rect::new(-3.0, 10.3, 20.0, 10.0) };
        assert_eq!(changes(&[], &[odd], 1.5, WINDOW), [Rect::new(0.0, 15.0, 26.0, 16.0)]);
        let outside = Mark { print: 1, area: Rect::new(2000.0, 0.0, 5.0, 5.0) };
        let not_a_number = Mark { print: 2, area: Rect::new(f32::NAN, 0.0, f32::NAN, 5.0) };
        assert!(changes(&[], &[outside], 1.0, WINDOW).is_empty());
        let _ = changes(&[], &[not_a_number], 1.0, WINDOW);
    }

    #[test]
    fn many_areas_become_few_that_cover_them_all() {
        let marks: Vec<Mark> = (0..100).map(|i| Mark { print: i, area: Rect::new((i % 10) as f32 * 100.0, (i / 10) as f32 * 100.0, 5.0, 5.0) }).collect();
        let areas = changes(&[], &marks, 1.0, WINDOW);
        assert!(areas.len() <= MAX_AREAS);
        assert!(marks.iter().all(|m| areas.iter().any(|r| r.intersect(&m.area) == m.area)));
    }

    #[test]
    fn a_line_keeps_its_corners_and_loses_what_lies_between() {
        let line: Vec<Pos> = (0..=20).map(|i| Pos::new(i as f32, (i as f32 - 10.0).abs())).collect();
        let mut kept = Vec::new();
        needed(&line, &mut |p| kept.push(p));
        assert_eq!(kept, [Pos::new(10.0, 0.0), Pos::new(20.0, 10.0)]);
        // Out and back again is not a point, and one point is no line.
        kept.clear();
        needed(&[Pos::new(0.0, 0.0), Pos::new(5.0, 0.0), Pos::new(0.0, 0.0)], &mut |p| kept.push(p));
        assert_eq!(kept.len(), 2);
        kept.clear();
        needed(&line[..1], &mut |p| kept.push(p));
        assert!(kept.is_empty());
    }

    #[test]
    fn of_a_line_only_the_part_in_the_area_is_drawn() {
        let line: Vec<Pos> = (0..10).map(|i| Pos::new(i as f32 * 10.0, 0.0)).collect();
        assert_eq!(seen(&line, Rect::new(42.0, -5.0, 11.0, 10.0)), &line[4..7]);
        assert!(seen(&line, Rect::new(0.0, 5.0, 50.0, 10.0)).is_empty());
        assert_eq!(seen(&line[..1], Rect::new(0.0, 5.0, 50.0, 10.0)).len(), 1);
    }

    #[test]
    fn only_what_is_opaque_and_fills_the_area_hides_what_is_under_it() {
        let r = Rect::new(0.0, 0.0, 100.0, 50.0);
        let op = |shape, color, clip| Op { shape, ink: Ink::Fill(color), clip };
        let middle = Rect::new(10.0, 10.0, 50.0, 20.0);
        assert!(op(Shape::Rect(r), Color::BLACK, None).hides(middle));
        assert!(op(Shape::Rounded(r, 8.0), Color::BLACK, None).hides(middle));
        assert!(!op(Shape::Rounded(r, 8.0), Color::BLACK, None).hides(Rect::new(2.0, 2.0, 50.0, 20.0)), "a corner");
        assert!(!op(Shape::Rect(r), Color::BLACK.alpha(0.9), None).hides(middle));
        assert!(!op(Shape::Rect(r), Color::BLACK, Some(middle)).hides(middle));
        assert!(!op(Shape::Rect(r), Color::BLACK, None).hides(r), "the edge is soft");
    }

    #[test]
    fn every_number_counts_in_a_fingerprint() {
        let p = |a, b| Print::new(1).pair(a, b).0;
        assert_ne!(p(1.0, 2.0), p(2.0, 1.0));
        assert_ne!(p(0.0, 1.0), p(1.0, 0.0));
        assert_ne!(Print::new(1).text("ab").0, Print::new(1).text("ab\0").0);
    }

    #[test]
    fn a_still_is_written_down_once_until_it_changes() {
        let mut kept = Kept::default();
        let area = Rect::new(0.0, 0.0, 100.0, 50.0);
        let mut frame = |tag, area: Rect| {
            kept.begin(1.0);
            let fresh = kept.begin_still("stage", area, tag);
            if fresh {
                assert!(!kept.begin_still("inner", area, 0), "not one in another");
                kept.shape(Shape::Rect(area), Ink::Fill(Color::BLACK), None);
                kept.shape(Shape::Circle(area.center(), 5.0), Ink::Fill(Color::WHITE), None);
                kept.end_still("stage");
            }
            kept.still("stage", area, None);
            kept.shape(Shape::Circle(area.center(), 2.0), Ink::Fill(Color::WHITE), None);
            assert_eq!((kept.now.ops.len(), kept.stills.len(), kept.stills[0].list.ops.len()), (2, 1, 2));
            assert!(kept.now.ops[0].hides(grown(area, -5.0)), "what is under it need not be painted");
            (fresh, kept.now.marks[0].print)
        };
        let (first, print) = frame(1, area);
        assert!(first);
        assert_eq!(frame(1, area), (false, print));
        let (again, other) = frame(2, area);
        assert!(again && other != print, "another tag is another picture");
        assert!(frame(2, Rect::new(0.0, 0.0, 100.0, 60.0)).0, "and so is another place");
    }
}
