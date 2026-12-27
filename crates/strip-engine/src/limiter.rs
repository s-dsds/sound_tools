//! The limiter: looks a few milliseconds ahead, so its gain is down before a peak arrives, by a curve
//! without corners; and knows the peaks between the samples.
//!
//! The gain every sample needs is taken as the lowest over the look-ahead, let go slowly, and averaged over
//! the same stretch. An average of numbers that are all low enough is low enough: that is the whole proof
//! that nothing gets over the ceiling.

use crate::glide::{Fade, Glide};
use crate::params::{Settings, CEILING, LIMIT_DRIVE, LIMIT_ON, LIMIT_RELEASE};
use crate::truepeak::{Gaps, HALF};
use crate::{db, gain, Frame};
use dsp_kit::smooth::coef;

/// Seconds it looks ahead.
const AHEAD: f64 = 0.003;
/// Kept free under the ceiling, for what lies between the looks into a gap, dB.
const SPARE: f64 = 0.1;
/// As in the compressor's automatic release: how much of the usual reduction it falls back to, how fast that
/// is learnt (seconds), and how many times longer than the release it takes to be forgotten. This is what
/// keeps a bass from being bent at every one of its waves.
const HABIT: f64 = 0.95;
const LEARN: f64 = 0.15;
const FORGET: f64 = 16.0;
const NOTHING: f64 = 1e-4;
/// One, in the whole numbers the averages are made of: they add up without ever drifting.
const ONE: f64 = (1u64 << 40) as f64;

/// The mean of the last `ring.len()` values.
struct Average {
    ring: Box<[i64]>,
    at: usize,
    sum: i64,
}

impl Average {
    fn new(len: usize) -> Self {
        Self { ring: vec![0; len].into(), at: 0, sum: 0 }
    }

    #[inline]
    fn next(&mut self, x: i64) -> i64 {
        self.sum += x - std::mem::replace(&mut self.ring[self.at], x);
        self.at = if self.at + 1 == self.ring.len() { 0 } else { self.at + 1 };
        // Rounded towards more reduction.
        let len = self.ring.len() as i64;
        (self.sum + len - 1) / len
    }

    fn clear(&mut self) {
        self.ring.fill(0);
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
    drive: Glide,
    ceiling: Glide,
    /// The frames on their way through, untouched, and the drive each is to get.
    late: Box<[(Frame, f64)]>,
    at: usize,
    gaps: [Gaps; 2],
    /// Height of the last gap.
    before: f64,
    highest: Highest,
    averages: [Average; 2],
    release: f64,
    learn: f64,
    forget: f64,
    /// Reduction in dB: let go slowly, and what is usual.
    held: f64,
    usual: f64,
    /// For the editor: the highest true peak on the way in, and the largest reduction, of the last grid.
    seen: (f64, f64),
}

impl Limiter {
    pub fn new(sample_rate: f64) -> Self {
        let ahead = ((AHEAD * sample_rate).round() as usize).max(8);
        // Two averages over a and b frames together reach over a + b - 1.
        let a = ahead / 2;
        let late = HALF + ahead - 1;
        Self {
            sample_rate,
            fade: Fade::new(late, sample_rate),
            drive: Glide::new(0.0, sample_rate),
            ceiling: Glide::new(0.0, sample_rate),
            late: vec![([0.0; 2], 1.0); late].into(),
            at: 0,
            gaps: [Gaps::default(), Gaps::default()],
            before: 0.0,
            highest: Highest::new(ahead),
            averages: [Average::new(a), Average::new(ahead + 1 - a)],
            release: 1.0,
            learn: coef(LEARN, sample_rate),
            forget: 1.0,
            held: 0.0,
            usual: 0.0,
            seen: (0.0, 0.0),
        }
    }

    /// Frames this section is late, on or off.
    pub fn latency(&self) -> usize {
        self.late.len()
    }

    /// The highest true peak on the way in (driven), and the largest reduction in dB, since the last grid
    /// began.
    pub fn meters(&self) -> (f64, f64) {
        self.seen
    }

    pub fn snap(&mut self, s: &Settings) {
        self.start(s);
        self.late.fill(([0.0; 2], 1.0));
        self.fade.snap(s.on(LIMIT_ON));
    }

    fn start(&mut self, s: &Settings) {
        self.drive.snap(s.get(LIMIT_DRIVE));
        self.ceiling.snap(s.get(CEILING));
        self.gaps.iter_mut().for_each(Gaps::clear);
        self.highest.clear();
        self.averages.iter_mut().for_each(Average::clear);
        (self.before, self.held, self.usual) = (0.0, 0.0, 0.0);
    }

    pub fn tick(&mut self, s: &Settings) {
        if self.fade.tick(s.on(LIMIT_ON)) {
            self.start(s);
        }
        self.seen = (0.0, 0.0);
        self.drive.tick(s.get(LIMIT_DRIVE));
        self.ceiling.tick(s.get(CEILING));
        let release = 0.001 * s.get(LIMIT_RELEASE);
        self.release = coef(release, self.sample_rate);
        self.forget = coef(FORGET * release, self.sample_rate);
        if self.usual < NOTHING {
            self.usual = 0.0;
        }
    }

    pub fn run(&mut self, x: &mut [Frame], at: usize) {
        let awake = self.fade.awake();
        let (driven, ceiling) = (gain(self.drive.now()), gain(self.ceiling.now() - SPARE));
        for (i, x) in x.iter_mut().enumerate() {
            let drive = if self.drive.moves() { gain(self.drive.at(at + i)) } else { driven };
            let (dry, was) = std::mem::replace(&mut self.late[self.at], (*x, drive));
            self.at = if self.at + 1 == self.late.len() { 0 } else { self.at + 1 };
            if !awake {
                *x = dry;
                continue;
            }
            let ceiling = if self.ceiling.moves() { gain(self.ceiling.at(at + i) - SPARE) } else { ceiling };
            let gap = self.gaps[0].next(drive * x[0]).max(self.gaps[1].next(drive * x[1]));
            // A sample has a gap on each side.
            let peak = gap.max(self.before);
            self.before = gap;
            let over = self.highest.next(if peak > ceiling { db(peak / ceiling) } else { 0.0 });

            if self.held > self.usual {
                self.usual += (self.held - self.usual) * self.learn;
            } else {
                self.usual -= self.usual * self.forget;
            }
            let back = self.held + (HABIT * self.usual - self.held) * self.release;
            self.held = if back < NOTHING { over } else { back.max(over) };
            let less = if self.held > 0.0 { ((1.0 - gain(-self.held)) * ONE).ceil() as i64 } else { 0 };
            let [a, b] = &mut self.averages;
            let less = b.next(a.next(less));
            let g = 1.0 - less as f64 / ONE;
            self.seen = (self.seen.0.max(gap), self.seen.1.max(if less > 0 { -db(g) } else { 0.0 }));

            let much = self.fade.at(at + i);
            let whole = was * g;
            *x = if whole == 1.0 || much == 0.0 { dry } else { dry.map(|v| v + much * (v * whole - v)) };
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
