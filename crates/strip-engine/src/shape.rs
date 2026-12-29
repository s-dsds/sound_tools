//! The shaper: finds the front of each hit and what rings after it by comparing how loud it is now with how
//! loud it has been, and makes either louder or softer. Only the ratio counts, so soft hits are shaped as
//! loud ones are.
//!
//! The level is the peak of both sides, held for a moment so that a low note reads as steady. One follower
//! climbs after it slowly: how far it lies below is the front. Another sinks after it slowly: how far it lies
//! above is the tail. What a steady sound does to either stays within a dead zone.

use crate::glide::{Fade, Glide};
use crate::params::{Settings, SHAPE_ATTACK, SHAPE_FROM, SHAPE_MIX, SHAPE_ON, SHAPE_SUSTAIN};
use crate::{flush, gain, Frame};
use dsp_kit::smooth::coef;
use std::f64::consts::TAU;

/// Seconds a peak is held (half a wave of 50 Hz), and in which it then falls to a third.
const HOLD: f64 = 0.010;
const FALL: f64 = 0.020;
/// Seconds of the follower that climbs slowly, up and down.
const CLIMB: f64 = 0.015;
const SETTLE: f64 = 0.020;
/// Seconds of the follower that sinks slowly.
const SINK: f64 = 0.300;
/// The front of a hit out of silence is that of one this many dB over what was there.
const MOST: f64 = 24.0;
/// Differences up to here are those of a steady sound; from `WHOLE` on all of the gain is there. dB.
const DEAD: f64 = 4.0;
const WHOLE: f64 = 12.0;
/// Nothing under this level counts, dB.
const FLOOR: f64 = -90.0;
/// Seconds that round off the gain.
const SMOOTH: f64 = 0.0003;
/// Seconds it listens before it is heard when it is switched on.
const READY: f64 = 0.030;

/// How much of a gain is due at this difference, 0 to 1.
fn share(difference: f64) -> f64 {
    ((difference - DEAD) / (WHOLE - DEAD)).clamp(0.0, 1.0)
}

pub struct Shape {
    sample_rate: f64,
    fade: Fade,
    attack: Glide,
    sustain: Glide,
    mix: Glide,
    /// The split's coefficient, and how much of what lies below is left alone.
    from: Glide,
    split: Fade,
    low: Frame,
    hold: usize,
    fall: f64,
    climb: f64,
    settle: f64,
    sink: f64,
    smooth: f64,
    /// The held peak, frames until it falls, and it in dB.
    peak: f64,
    left: usize,
    level: f64,
    /// The followers, dB.
    slow: f64,
    long: f64,
    now: f64,
    /// Frames for which the followers sit on the level: it came on in the middle of something.
    ready: usize,
}

impl Shape {
    pub fn new(sample_rate: f64) -> Self {
        let still = Glide::new(0.0, sample_rate);
        let coef = |seconds| coef(seconds, sample_rate);
        Self {
            sample_rate,
            fade: Fade::new((READY * sample_rate) as usize, sample_rate),
            attack: still,
            sustain: still,
            mix: still,
            from: still,
            split: Fade::new(0, sample_rate),
            low: [0.0; 2],
            hold: (HOLD * sample_rate) as usize,
            fall: 1.0 - coef(FALL),
            climb: coef(CLIMB),
            settle: coef(SETTLE),
            sink: coef(SINK),
            smooth: coef(SMOOTH),
            peak: 0.0,
            left: 0,
            level: FLOOR,
            slow: FLOOR,
            long: FLOOR,
            now: 0.0,
            ready: 0,
        }
    }

    /// The gain now, dB.
    pub fn now(&self) -> f64 {
        if self.fade.gone() {
            0.0
        } else {
            self.now
        }
    }

    pub fn snap(&mut self, s: &Settings) {
        self.start(s);
        self.fade.snap(s.on(SHAPE_ON));
        self.ready = 0;
    }

    fn start(&mut self, s: &Settings) {
        self.attack.snap(s.get(SHAPE_ATTACK));
        self.sustain.snap(s.get(SHAPE_SUSTAIN));
        self.mix.snap(s.get(SHAPE_MIX));
        self.from.snap(self.pole(s));
        self.split.snap(Self::splits(s));
        (self.low, self.peak, self.left, self.now) = ([0.0; 2], 0.0, 0, 0.0);
        (self.level, self.slow, self.long) = (FLOOR, FLOOR, FLOOR);
        self.ready = (READY * self.sample_rate) as usize;
    }

    fn splits(s: &Settings) -> bool {
        s.get(SHAPE_FROM) > 20.0
    }

    fn pole(&self, s: &Settings) -> f64 {
        1.0 - (-TAU * s.get(SHAPE_FROM) / self.sample_rate).exp()
    }

    pub fn tick(&mut self, s: &Settings) {
        if self.fade.tick(s.on(SHAPE_ON)) {
            self.start(s);
        }
        if !self.fade.awake() {
            return;
        }
        self.attack.tick(s.get(SHAPE_ATTACK));
        self.sustain.tick(s.get(SHAPE_SUSTAIN));
        self.mix.tick(s.get(SHAPE_MIX));
        self.from.tick(self.pole(s));
        self.split.tick(Self::splits(s));
        self.low.iter_mut().for_each(flush);
        flush(&mut self.peak);
        if self.now.abs() < 1e-6 {
            self.now = 0.0;
        }
    }

    pub fn run(&mut self, x: &mut [Frame], at: usize) {
        if !self.fade.awake() {
            return;
        }
        for (i, x) in x.iter_mut().enumerate() {
            let (pole, split) = (self.from.at(at + i), self.split.at(at + i));
            let high: Frame = std::array::from_fn(|ch| {
                self.low[ch] += (x[ch] - self.low[ch]) * pole;
                x[ch] - split * self.low[ch]
            });
            let wanted = self.follow(high[0].abs().max(high[1].abs()), at + i);
            self.now += (wanted - self.now) * self.smooth;
            let more = self.mix.at(at + i) * self.fade.at(at + i) * (gain(self.now) - 1.0);
            if more != 0.0 {
                (0..2).for_each(|ch| x[ch] += more * high[ch]);
            }
        }
    }

    /// The gain that is due after one more frame, dB.
    #[inline]
    fn follow(&mut self, heard: f64, at: usize) -> f64 {
        let before = self.peak;
        if heard >= self.peak {
            (self.peak, self.left) = (heard, self.hold);
        } else if self.left > 0 {
            self.left -= 1;
        } else {
            self.peak = (self.peak * self.fall).max(heard);
        }
        if self.peak != before {
            self.level = (20.0 * self.peak.max(1e-10).log10()).max(FLOOR);
        }
        let level = self.level;
        if self.ready > 0 {
            self.ready -= 1;
            (self.slow, self.long) = (level, level);
            return 0.0;
        }
        self.slow += (level - self.slow) * if level > self.slow { self.climb } else { self.settle };
        self.slow = self.slow.max(level - MOST);
        self.long = level.max(self.long + (level - self.long) * self.sink);
        self.attack.at(at) * share(level - self.slow) + self.sustain.at(at) * share(self.long - level)
    }
}
