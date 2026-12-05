//! A mono delay line with fractional reads.
//!
//! Values go in one at a time with [`DelayLine::push`]; a read at delay `d` returns what was
//! pushed `d` pushes ago (1 = the newest). Read before pushing and a delay of `d` is exactly
//! `d` frames, which is what feedback loops need.
//!
//! Clearing costs nothing: values pushed before a [`DelayLine::clear`] read as silence without
//! the memory being touched, so even a long line can be cleared on the audio thread.

pub struct DelayLine {
    buf: Vec<f32>,
    mask: usize,
    /// Index of the newest value.
    newest: usize,
    /// Values pushed since the last clear, up to the buffer length.
    filled: usize,
    max_delay: usize,
}

impl DelayLine {
    /// A line that can be read up to `max_delay` pushes back (at least 1). Allocates; nothing
    /// else does.
    pub fn new(max_delay: usize) -> Self {
        let max_delay = max_delay.max(1);
        // Room for the cubic read's extra point beyond the longest delay.
        let len = (max_delay + 3).next_power_of_two();
        Self { buf: vec![0.0; len], mask: len - 1, newest: 0, filled: 0, max_delay }
    }

    /// Longest delay a read reaches; longer ones are clamped to it.
    pub fn max_delay(&self) -> usize {
        self.max_delay
    }

    /// Forgets everything pushed so far: it reads as silence from now on.
    pub fn clear(&mut self) {
        self.filled = 0;
    }

    #[inline]
    pub fn push(&mut self, x: f32) {
        self.newest = (self.newest + 1) & self.mask;
        self.buf[self.newest] = x;
        if self.filled < self.buf.len() {
            self.filled += 1;
        }
    }

    /// The value pushed `d` pushes ago (1 = the newest); 0 for `d` = 0, for values from before
    /// the last clear, and for values never pushed.
    #[inline]
    pub fn tap(&self, d: usize) -> f32 {
        if d == 0 || d > self.filled {
            return 0.0;
        }
        self.buf[self.newest.wrapping_sub(d - 1) & self.mask]
    }

    /// Reads `d` pushes ago, interpolating linearly between whole delays. `d` is clamped to
    /// `1..=max_delay`.
    #[inline]
    pub fn read_linear(&self, d: f64) -> f32 {
        let d = self.clamp(d);
        let i = d as usize;
        let f = (d - i as f64) as f32;
        let a = self.tap(i);
        if f == 0.0 {
            return a;
        }
        a + (self.tap(i + 1) - a) * f
    }

    /// Reads `d` pushes ago with 4-point cubic (Hermite) interpolation: smoother than linear
    /// for modulated delays, exact on whole delays. `d` is clamped to `1..=max_delay`.
    #[inline]
    pub fn read_cubic(&self, d: f64) -> f32 {
        let d = self.clamp(d);
        let i = d as usize;
        let f = (d - i as f64) as f32;
        let y1 = self.tap(i);
        if f == 0.0 {
            return y1;
        }
        // The point newer than `i` does not exist yet at a delay of 1: repeat the newest.
        let y0 = self.tap((i - 1).max(1));
        let y2 = self.tap(i + 1);
        let y3 = self.tap(i + 2);
        let c1 = 0.5 * (y2 - y0);
        let c2 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
        let c3 = 0.5 * (y3 - y0) + 1.5 * (y1 - y2);
        ((c3 * f + c2) * f + c1) * f + y1
    }

    #[inline]
    fn clamp(&self, d: f64) -> f64 {
        if d >= 1.0 {
            d.min(self.max_delay as f64)
        } else {
            1.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filled(max_delay: usize, count: usize) -> DelayLine {
        let mut line = DelayLine::new(max_delay);
        for i in 0..count {
            line.push(i as f32);
        }
        line
    }

    #[test]
    fn whole_delays_return_what_was_pushed() {
        let line = filled(100, 1000);
        assert_eq!(line.tap(1), 999.0);
        assert_eq!(line.tap(100), 900.0);
        for d in 1..=100 {
            assert_eq!(line.read_linear(d as f64), (1000 - d) as f32);
            assert_eq!(line.read_cubic(d as f64), (1000 - d) as f32);
        }
        assert_eq!(line.tap(0), 0.0);
    }

    #[test]
    fn fractional_reads_follow_a_straight_line_exactly() {
        // Both interpolators reproduce a ramp; the cubic one even next to the newest value.
        let line = filled(64, 200);
        for k in 0..400 {
            let d = 1.0 + k as f64 * 0.1517;
            let want = 200.0 - d.min(64.0) as f32;
            assert!((line.read_linear(d) - want).abs() < 1e-4, "linear at {d}");
            if d >= 2.0 {
                assert!((line.read_cubic(d) - want).abs() < 1e-4, "cubic at {d}: {}", line.read_cubic(d));
            }
        }
    }

    #[test]
    fn cubic_reads_reconstruct_a_sine_closely() {
        let mut line = DelayLine::new(500);
        let w = std::f64::consts::TAU * 1000.0 / 48_000.0;
        for n in 0..1000 {
            line.push((w * n as f64).sin() as f32);
        }
        for k in 0..300 {
            let d = 3.0 + k as f64 * 1.37;
            let want = (w * (1000.0 - d)).sin() as f32;
            assert!((line.read_cubic(d) - want).abs() < 2e-3, "d {d}");
        }
    }

    #[test]
    fn out_of_range_delays_are_clamped() {
        let line = filled(10, 50);
        assert_eq!(line.max_delay(), 10);
        assert_eq!(line.read_cubic(0.2), 49.0);
        assert_eq!(line.read_cubic(f64::NAN), 49.0);
        assert_eq!(line.read_linear(-5.0), 49.0);
        assert_eq!(line.read_linear(1e9), 40.0);
        assert_eq!(line.read_cubic(f64::INFINITY), 40.0);
    }

    #[test]
    fn clearing_silences_the_past_without_touching_memory() {
        let mut line = filled(100, 300);
        line.clear();
        assert_eq!(line.tap(1), 0.0);
        assert_eq!(line.read_cubic(50.5), 0.0);
        line.push(7.0);
        line.push(8.0);
        assert_eq!(line.tap(1), 8.0);
        assert_eq!(line.tap(2), 7.0);
        assert_eq!(line.tap(3), 0.0, "pushed before the clear");
        assert_eq!(line.read_linear(2.5), 3.5);
        // A fresh line reads as silence too.
        assert_eq!(DelayLine::new(0).read_cubic(1.0), 0.0);
    }
}
