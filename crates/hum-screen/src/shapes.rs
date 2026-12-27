//! Filled polygons and circles, row by row.

use crate::{Color, Rect, Screen};

impl Screen {
    /// Fills what lies between the edges; it closes itself, and where it runs over itself there is a
    /// hole. The points are corners of pixels, as with a [`Rect`]: (0, 0), (8, 0), (8, 8), (0, 8) is a
    /// square of 8 by 8. A pixel is filled if its centre is inside or on an edge.
    pub fn polygon(&mut self, points: &[(i32, i32)], color: Color) {
        let top = points.iter().map(|p| p.1).min().unwrap_or(0).max(self.clip.y);
        let bottom = points.iter().map(|p| p.1).max().unwrap_or(0).min(self.clip.bottom());
        let mut crossings: Vec<f64> = Vec::new();
        for y in top..bottom {
            let middle = f64::from(y) + 0.5;
            crossings.clear();
            for (i, a) in points.iter().enumerate() {
                let b = points[(i + 1) % points.len()];
                // The middle of a row is never the height of a point, so no corner counts twice.
                if (f64::from(a.1) < middle) != (f64::from(b.1) < middle) {
                    // Always from the upper end: neighbours sharing an edge then find the same place.
                    let (a, b) = if a.1 < b.1 { (*a, b) } else { (b, *a) };
                    let slope = (f64::from(b.0) - f64::from(a.0)) / (f64::from(b.1) - f64::from(a.1));
                    crossings.push(f64::from(a.0) + (middle - f64::from(a.1)) * slope);
                }
            }
            crossings.sort_by(f64::total_cmp);
            let mut free = self.clip.x;
            for pair in crossings.chunks_exact(2) {
                let first = ((pair[0] - 0.5).ceil() as i32).max(free);
                let after = ((pair[1] - 0.5).floor() as i32).saturating_add(1).min(self.clip.right());
                self.hline(first, y, after.saturating_sub(first), color);
                free = free.max(after);
            }
        }
    }

    /// An outline one pixel thick, `radius` pixels away from the pixel in the middle.
    pub fn circle(&mut self, x: i32, y: i32, radius: i32, color: Color) {
        self.disc(x, y, radius, |screen, row, half, next| {
            // As far inwards as the row beyond it reaches, so that the line has no gaps.
            let inner = half.min(next + 1);
            if inner <= 0 {
                screen.run(x, row, -half, half, color);
            } else {
                screen.run(x, row, -half, -inner, color);
                screen.run(x, row, inner, half, color);
            }
        });
    }

    pub fn fill_circle(&mut self, x: i32, y: i32, radius: i32, color: Color) {
        self.disc(x, y, radius, |screen, row, half, _| screen.run(x, row, -half, half, color));
    }

    /// Calls for every row that can be seen with half its width, and that of the next row away from
    /// the middle (-1 if there is none).
    fn disc(&mut self, x: i32, y: i32, radius: i32, mut row: impl FnMut(&mut Self, i32, i64, i64)) {
        let (cy, r) = (i64::from(y), i64::from(radius));
        let clip = self.clip;
        if r < 0 || i64::from(x) - r >= i64::from(clip.right()) || i64::from(x) + r < i64::from(clip.x) {
            return;
        }
        // Half a pixel more than the radius: rounder for small ones.
        let half = |dy: i64| match r * r + r - dy * dy {
            rest if dy <= r && rest >= 0 => rest.isqrt(),
            _ => -1,
        };
        for at in (cy - r).max(i64::from(clip.y))..(cy + r + 1).min(i64::from(clip.bottom())) {
            let dy = (at - cy).abs();
            row(self, at as i32, half(dy), half(dy + 1));
        }
    }

    /// From one distance to another beside `x`, both included.
    fn run(&mut self, x: i32, y: i32, from: i64, to: i64, color: Color) {
        let edge = |d: i64| (i64::from(x) + d).clamp(i64::from(self.clip.x) - 1, i64::from(self.clip.right())) as i32;
        let (from, to) = (edge(from), edge(to));
        self.paint(Rect::new(from, y, to - from + 1, 1), color);
    }
}
