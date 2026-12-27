//! What a control cable did in the last seconds: the value that went in and the one that came out.

use hum_screen::{Rect, Screen, Theme};

/// Seconds that are kept.
pub const SPAN: f64 = 10.0;

#[derive(Default)]
pub struct Trace {
    /// When, in, out.
    points: Vec<(f64, f32, f32)>,
}

impl Trace {
    pub fn clear(&mut self) {
        self.points.clear();
    }

    pub fn feed(&mut self, now: f64, input: f32, output: f32) {
        self.points.retain(|(at, ..)| *at <= now);
        // One older than the span stays: the line comes from there.
        let old = self.points.iter().skip(1).take_while(|(at, ..)| now - at > SPAN).count();
        self.points.drain(..old);
        // While nothing moves two points are enough: the first and the last of the same value.
        if let [.., a, b] = self.points[..] {
            if (a.1, a.2) == (b.1, b.2) && (b.1, b.2) == (input, output) {
                self.points.pop();
            }
        }
        self.points.push((now, input, output));
    }

    /// Now is at the right edge.
    pub fn draw(&self, screen: &mut Screen, theme: &Theme, area: Rect, now: f64) {
        screen.fill_rect(area, theme.background);
        for i in 1..4 {
            screen.hline(area.x, area.y + area.h * i / 4, area.w, theme.raised);
        }
        for second in 1..SPAN as i32 {
            screen.vline(area.x + area.w * second / SPAN as i32, area.y, area.h, theme.raised);
        }
        let x = |at: f64| area.right() - 1 - ((now - at) / SPAN * f64::from(area.w)) as i32;
        let y = |value: f32| area.bottom() - 2 - (value.clamp(0.0, 1.0) * (area.h - 4) as f32).round() as i32;
        screen.push_clip(area);
        let input: Vec<(i32, i32)> = self.points.iter().map(|p| (x(p.0), y(p.1))).collect();
        let output: Vec<(i32, i32)> = self.points.iter().map(|p| (x(p.0), y(p.2))).collect();
        screen.polyline(&input, 1, theme.dim);
        screen.polyline(&output, 2, theme.control);
        screen.pop_clip();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_that_stands_still_costs_nothing_and_old_ones_are_forgotten() {
        let mut trace = Trace::default();
        for frame in 0..60 {
            trace.feed(f64::from(frame) / 60.0, 0.5, 0.25);
        }
        assert_eq!(trace.points.len(), 2);
        trace.feed(2.0, 0.75, 0.33);
        trace.feed(3.0, 0.75, 0.33);
        assert_eq!(trace.points.len(), 4);
        trace.feed(12.5, 0.75, 0.33);
        assert_eq!(trace.points.first(), Some(&(2.0, 0.75, 0.33)));
        assert_eq!(trace.points.len(), 2);
    }
}
