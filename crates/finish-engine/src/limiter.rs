//! The limiter: looks a little ahead, so its gain is down before a peak arrives, by a curve without corners;
//! and knows the peaks between the samples.
//!
//! The reduction every sample needs is taken as the highest over the look-ahead and kept for a while after:
//! longer than half a wave of the lowest bass, so the gain stands still while the bass swings and bends none
//! of its waves. Then it is let go, and averaged over the look-ahead. An average of gains that are all low
//! enough is low enough: that is the whole proof that nothing gets over the ceiling. Unlike a limiter that
//! remembers what is usual, it is back soon after a drum: that is what makes it loud.

use crate::gaps::{Gaps, HALF};
use crate::glide::{Fade, Glide};
use crate::params::{Settings, CEILING, LIMIT_ON, RELEASE};
use crate::{db, gain, Frame, Late};
use dsp_kit::smooth::coef;

/// Seconds it looks ahead.
const AHEAD: f64 = 0.002;
/// Seconds a reduction is kept after its peak: half a wave of 30 Hz, with the look-ahead.
const HOLD: f64 = 0.015;
/// Kept free under the ceiling, for what lies between the looks into a gap, dB.
const SPARE: f64 = 0.2;
const NOTHING: f64 = 1e-4;
/// One, in the whole numbers the averages are made of: they add up without ever drifting.
const ONE: f64 = (1u64 << 40) as f64;

/// The mean of the last values.
struct Average {
    late: Late<i64>,
    sum: i64,
}

impl Average {
    fn new(len: usize) -> Self {
        Self { late: Late::new(len), sum: 0 }
    }

    #[inline]
    fn next(&mut self, x: i64) -> i64 {
        self.sum += x - self.late.next(x);
        // Rounded towards more reduction.
        let len = self.late.len() as i64;
        (self.sum + len - 1) / len
    }

    fn clear(&mut self) {
        self.late.clear();
        self.sum = 0;
    }
}

/// The highest of the last `span` values.
struct Highest {
    /// What may still become the highest, and when it came; falling from `first` to `last`.
    ring: Box<[(u64, f64)]>,
    first: u64,
    last: u64,
    now: u64,
    span: u64,
}

impl Highest {
    fn new(span: usize) -> Self {
        Self { ring: vec![(0, 0.0); span + 1].into(), first: 0, last: 0, now: 0, span: span as u64 }
    }

    #[inline]
    fn next(&mut self, x: f64) -> f64 {
        let len = self.ring.len() as u64;
        let slot = |i: u64| (i % len) as usize;
        while self.last > self.first && self.ring[slot(self.last - 1)].1 <= x {
            self.last -= 1;
        }
        self.ring[slot(self.last)] = (self.now, x);
        self.last += 1;
        if self.ring[slot(self.first)].0 + self.span <= self.now {
            self.first += 1;
        }
        self.now += 1;
        self.ring[slot(self.first)].1
    }

    fn clear(&mut self) {
        (self.first, self.last, self.now) = (0, 0, 0);
    }
}

pub struct Limiter {
    sample_rate: f64,
    fade: Fade,
    ceiling: Glide,
    late: Late<Frame>,
    gaps: [Gaps; 2],
    /// Height of the last gap.
    before: f64,
    highest: Highest,
    averages: [Average; 2],
    release: f64,
    /// Reduction in dB, let go slowly.
    held: f64,
    /// For the editor: the highest true peak on the way in, and the largest reduction in dB, of the last grid.
    seen: (f64, f64),
}

impl Limiter {
    pub fn new(sample_rate: f64) -> Self {
        let frames = |seconds: f64| (seconds * sample_rate).round() as usize;
        let ahead = frames(AHEAD).max(8);
        // Two averages over a and b frames together reach over a + b - 1.
        let a = ahead / 2;
        let late = HALF + ahead - 1;
        Self {
            sample_rate,
            fade: Fade::new(late, sample_rate),
            ceiling: Glide::new(0.0, sample_rate),
            late: Late::new(late),
            gaps: [Gaps::default(), Gaps::default()],
            before: 0.0,
            highest: Highest::new(ahead + frames(HOLD)),
            averages: [Average::new(a), Average::new(ahead + 1 - a)],
            release: 1.0,
            held: 0.0,
            seen: (0.0, 0.0),
        }
    }

    /// Frames this section is late, on or off.
    pub fn latency(&self) -> usize {
        self.late.len()
    }

    /// The highest true peak on the way in, and the largest reduction in dB, since the last grid began.
    pub fn meters(&self) -> (f64, f64) {
        self.seen
    }

    pub fn snap(&mut self, s: &Settings) {
        self.start(s);
        self.late.clear();
        self.fade.snap(s.on(LIMIT_ON));
    }

    fn start(&mut self, s: &Settings) {
        self.ceiling.snap(s.get(CEILING));
        self.gaps.iter_mut().for_each(Gaps::clear);
        self.highest.clear();
        self.averages.iter_mut().for_each(Average::clear);
        (self.before, self.held) = (0.0, 0.0);
    }

    pub fn tick(&mut self, s: &Settings) {
        if self.fade.tick(s.on(LIMIT_ON)) {
            self.start(s);
        }
        self.seen = (0.0, 0.0);
        self.ceiling.tick(s.get(CEILING));
        self.release = coef(0.001 * s.get(RELEASE), self.sample_rate);
    }

    pub fn run(&mut self, x: &mut [Frame], at: usize) {
        if !self.fade.awake() {
            x.iter_mut().for_each(|x| *x = self.late.next(*x));
            return;
        }
        let still = gain(self.ceiling.now() - SPARE);
        for (i, x) in x.iter_mut().enumerate() {
            let dry = self.late.next(*x);
            let ceiling = if self.ceiling.moves() { gain(self.ceiling.at(at + i) - SPARE) } else { still };
            let gap = self.gaps[0].next(x[0], ceiling).max(self.gaps[1].next(x[1], ceiling));
            // A sample has a gap on each side.
            let peak = gap.max(self.before);
            self.before = gap;
            let over = self.highest.next(if peak > ceiling { db(peak / ceiling) } else { 0.0 });
            let back = self.held + (over - self.held) * self.release;
            self.held = if back < NOTHING { over } else { back.max(over) };
            let less = if self.held > 0.0 { ((1.0 - gain(-self.held)) * ONE).ceil() as i64 } else { 0 };
            let [a, b] = &mut self.averages;
            let less = b.next(a.next(less));
            let g = 1.0 - less as f64 / ONE;
            self.seen = (self.seen.0.max(gap), self.seen.1.max(if less > 0 { -db(g) } else { 0.0 }));
            let much = self.fade.at(at + i);
            *x = if less == 0 || much == 0.0 { dry } else { dry.map(|v| v + much * (v * g - v)) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_highest_of_the_last_few_is_what_a_plain_search_finds() {
        let mut highest = Highest::new(7);
        let xs: Vec<f64> = (0..500u32).map(|i| f64::from(i.wrapping_mul(2_654_435_761) >> 20) * if i % 90 < 45 { 1.0 } else { 0.01 }).collect();
        for i in 0..xs.len() {
            let want = xs[i.saturating_sub(6)..=i].iter().copied().fold(0.0, f64::max);
            assert_eq!(highest.next(xs[i]), want, "at {i}");
        }
    }

    #[test]
    fn an_average_is_never_less_than_it_should_be_and_ends_at_nothing() {
        let mut average = Average::new(5);
        for x in [7, 7, 7, 7, 7] {
            average.next(x);
        }
        assert_eq!(average.next(7), 7);
        assert_eq!(average.next(0), 6, "28 / 5, rounded up");
        (0..4).for_each(|_| assert!(average.next(0) <= 5));
        assert_eq!(average.next(0), 0);
    }
}
