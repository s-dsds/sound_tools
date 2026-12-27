//! Pixels, lines and rectangles.

use crate::{Color, Rect, Screen};

/// Coordinates of lines are held to this, so that products of two fit 64 bits. No screen is as large.
const FAR: i64 = 1 << 29;

impl Screen {
    pub fn pixel(&mut self, x: i32, y: i32, color: Color) {
        if self.clip.contains(x, y) {
            self.blend(x, y, color);
        }
    }

    /// `w` pixels to the right, the first at `x`.
    pub fn hline(&mut self, x: i32, y: i32, w: i32, color: Color) {
        self.paint(Rect::new(x, y, w, 1), color);
    }

    /// `h` pixels down, the first at `y`.
    pub fn vline(&mut self, x: i32, y: i32, h: i32, color: Color) {
        self.paint(Rect::new(x, y, 1, h), color);
    }

    /// A line one pixel thick, with both its ends.
    pub fn line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, color: Color) {
        self.segment((x0, y0), (x1, y1), 1, false, color);
    }

    /// A line of a thickness, measured straight up or straight across, whichever it is closer to.
    pub fn thick_line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, thickness: i32, color: Color) {
        self.segment((x0, y0), (x1, y1), thickness, false, color);
    }

    /// Lines from point to point. End with the first point to close it. One pixel thick it draws no
    /// joint twice, so half-transparent colours stay even.
    pub fn polyline(&mut self, points: &[(i32, i32)], thickness: i32, color: Color) {
        let thickness = thickness.clamp(0, FAR as i32);
        if let [only] = points {
            self.segment(*only, *only, thickness, false, color);
        }
        for (i, pair) in points.windows(2).enumerate() {
            self.segment(pair[0], pair[1], thickness, i > 0 && thickness == 1, color);
            if i > 0 && thickness > 1 {
                let half = (thickness - 1) / 2;
                let (x, y) = pair[0];
                self.paint(Rect::new(x.saturating_sub(half), y.saturating_sub(half), thickness, thickness), color);
            }
        }
    }

    /// `open`: without the pixels of its first point.
    fn segment(&mut self, from: (i32, i32), to: (i32, i32), thickness: i32, open: bool, color: Color) {
        let hold = |v: i32| i64::from(v).clamp(-FAR, FAR);
        let (dx, dy) = (hold(to.0) - hold(from.0), hold(to.1) - hold(from.1));
        let steep = dy.abs() > dx.abs();
        // Along: the direction it is longer in. One run of pixels across for every step.
        let turned = |(x, y): (i32, i32)| if steep { (hold(y), hold(x)) } else { (hold(x), hold(y)) };
        let (mut a, mut b) = (turned(from), turned(to));
        let (mut skip_first, mut skip_last) = (open, false);
        if a.0 > b.0 {
            std::mem::swap(&mut a, &mut b);
            std::mem::swap(&mut skip_first, &mut skip_last);
        }
        let (length, rise) = (b.0 - a.0, b.1 - a.1);
        let clip = if steep { (self.clip.y, self.clip.bottom()) } else { (self.clip.x, self.clip.right()) };
        let first = (a.0 + i64::from(skip_first)).max(i64::from(clip.0));
        let last = (b.0 - i64::from(skip_last)).min(i64::from(clip.1) - 1);
        let thickness = thickness.clamp(0, FAR as i32);
        let half = (thickness - 1) / 2;
        for along in first..=last {
            let across = match length {
                0 => a.1,
                _ => a.1 + (2 * (along - a.0) * rise + length).div_euclid(2 * length),
            };
            let (along, start) = (along as i32, across as i32 - half);
            let run = if steep { Rect::new(start, along, thickness, 1) } else { Rect::new(along, start, 1, thickness) };
            self.paint(run, color);
        }
    }

    /// An outline one pixel thick, inside the rectangle.
    pub fn rect(&mut self, rect: Rect, color: Color) {
        let Rect { x, y, w, h } = rect;
        if rect.is_empty() {
            return;
        }
        self.hline(x, y, w, color);
        if h > 1 {
            self.hline(x, rect.bottom() - 1, w, color);
        }
        let (top, between) = (y.saturating_add(1), h - 2);
        self.vline(x, top, between, color);
        if w > 1 {
            self.vline(rect.right() - 1, top, between, color);
        }
    }

    /// Text that it covers with an opaque colour is forgotten.
    pub fn fill_rect(&mut self, rect: Rect, color: Color) {
        self.paint(rect, color);
        if color.a == 255 {
            self.forget(rect.intersect(self.clip));
        }
    }

    /// The one place where areas of a colour are written.
    pub(crate) fn paint(&mut self, rect: Rect, color: Color) {
        let rect = rect.intersect(self.clip);
        if rect.is_empty() || color.a == 0 {
            return;
        }
        for y in rect.y..rect.bottom() {
            let start = self.at(rect.x, y);
            let row = &mut self.px[start..start + rect.w as usize];
            if color.a == 255 {
                row.fill(color.bytes());
            } else {
                row.iter_mut().for_each(|p| *p = color.over(Color::from_bytes(*p)).bytes());
            }
        }
    }

    /// One pixel that is known to lie inside the clip.
    #[inline]
    pub(crate) fn blend(&mut self, x: i32, y: i32, color: Color) {
        let at = self.at(x, y);
        match color.a {
            0 => {}
            255 => self.px[at] = color.bytes(),
            _ => self.px[at] = color.over(Color::from_bytes(self.px[at])).bytes(),
        }
    }
}
