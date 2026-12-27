//! The compressor: how much a level is held back, and how that comes and goes. One gain for both channels.
//!
//! The level is turned into decibels, the curve says how much is to be held back, and that number is what
//! attack and release smooth, in two steps that do not disturb each other (after Giannoulis, Massberg and
//! Reiss, "Digital dynamic range compressor design", 2012).

use crate::filter::{Coefs, Curve as Filter, Kind, Svf, FLAT};
use crate::glide::{Fade, Glide};
use crate::params::{
    Settings, ATTACK, AUTO_MAKEUP, AUTO_RELEASE, COMP_MIX, COMP_ON, DETECT, KEY_HP, KNEE, LIMITING, MAKEUP, RATIO, RELEASE, SOURCE,
    THRESHOLD,
};
use crate::{flush, gain, Frame, GRID};
use dsp_kit::smooth::coef;

/// Seconds over which the average level is taken.
const AVERAGE: f64 = 0.01;
/// The peaks of a loud passage, for the automatic make-up.
const LOUD: f64 = -9.0;
/// The automatic release: how much of the usual reduction it falls back to quickly, how fast that usual
/// amount is learnt (seconds), and how many times longer than the release it takes to be forgotten.
const HABIT: f64 = 0.75;
const LEARN: f64 = 0.25;
const FORGET: f64 = 6.0;
/// Reductions below this are none.
const NOTHING: f64 = 1e-5;

/// What a level in decibels loses once everything has settled.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Curve {
    pub threshold: f64,
    /// 0 lets everything through, 1 holds the level at the threshold.
    pub slope: f64,
    pub knee: f64,
}

impl Curve {
    pub fn of(s: &Settings) -> Self {
        Self { threshold: s.get(THRESHOLD), slope: slope(s.get(RATIO)), knee: s.get(KNEE) }
    }

    /// How many dB a level is held back.
    #[inline]
    pub fn reduction(&self, level: f64) -> f64 {
        let over = level - self.threshold;
        let half = 0.5 * self.knee;
        let bent = if over <= -half {
            0.0
        } else if over >= half {
            over
        } else {
            (over + half).powi(2) / (2.0 * self.knee)
        };
        bent * self.slope
    }

    /// The automatic make-up: what a loud passage loses.
    pub fn makeup(&self) -> f64 {
        self.reduction(LOUD)
    }
}

pub fn slope(ratio: f64) -> f64 {
    if ratio >= LIMITING {
        1.0
    } else {
        1.0 - 1.0 / ratio
    }
}

/// The level put on top, in dB. The automatic one is for the input's own level: a sound that is ducked by
/// another one stays as it is in between.
pub fn makeup(s: &Settings) -> f64 {
    let auto = s.on(AUTO_MAKEUP) && s.choice(SOURCE) == 0;
    s.get(MAKEUP) + if auto { Curve::of(s).makeup() } else { 0.0 }
}

pub struct Comp {
    sample_rate: f64,
    fade: Fade,
    threshold: Glide,
    slope: Glide,
    knee: Glide,
    makeup: Glide,
    mix: Glide,
    /// The detector's high-pass, and how much of it is there.
    low_cut: Svf,
    cut_freq: Glide,
    cutting: Fade,
    curve: Curve,
    average: f64,
    attack: f64,
    release: f64,
    fall: f64,
    auto: bool,
    learn: f64,
    forget: f64,
    square: Frame,
    /// Reduction in dB: as the curve wants it and slowly let go, what is usual, and what is done.
    held: f64,
    usual: f64,
    now: f64,
    /// The highest detected level of the last grid, as a square.
    level: f64,
}

impl Comp {
    pub fn new(sample_rate: f64) -> Self {
        let still = Glide::new(0.0, sample_rate);
        Self {
            sample_rate,
            fade: Fade::new(0, sample_rate),
            threshold: still,
            slope: still,
            knee: still,
            makeup: still,
            mix: still,
            low_cut: Svf::new(&Filter { kind: Kind::HighPass, freq: 20.0, q: FLAT, gain: 0.0 }, sample_rate),
            cut_freq: still,
            cutting: Fade::new(0, sample_rate),
            curve: Curve { threshold: 0.0, slope: 0.0, knee: 0.0 },
            average: coef(AVERAGE, sample_rate),
            attack: 1.0,
            release: 1.0,
            fall: 1.0,
            auto: false,
            learn: coef(LEARN, sample_rate),
            forget: 1.0,
            square: [0.0; 2],
            held: 0.0,
            usual: 0.0,
            now: 0.0,
            level: 0.0,
        }
    }

    /// Reduction in dB (0 or more), and the level the detector hears in dB.
    pub fn meters(&self) -> (f64, f64) {
        if self.fade.awake() {
            (self.now, 10.0 * self.level.max(1e-12).log10())
        } else {
            (0.0, -120.0)
        }
    }

    pub fn snap(&mut self, s: &Settings) {
        self.start(s);
        self.fade.snap(s.on(COMP_ON));
    }

    fn start(&mut self, s: &Settings) {
        self.threshold.snap(s.get(THRESHOLD));
        self.slope.snap(slope(s.get(RATIO)));
        self.knee.snap(s.get(KNEE));
        self.makeup.snap(makeup(s));
        self.mix.snap(s.get(COMP_MIX));
        self.cut_freq.snap(s.get(KEY_HP).ln());
        self.cutting.snap(Self::cuts(s));
        self.low_cut.clear();
        self.low_cut.snap(self.cut());
        self.square = [0.0; 2];
        (self.held, self.usual, self.now, self.level) = (0.0, 0.0, 0.0, 0.0);
    }

    fn cuts(s: &Settings) -> bool {
        s.get(KEY_HP) > 20.0
    }

    fn cut(&self) -> Coefs {
        Coefs::new(&Filter { kind: Kind::HighPass, freq: self.cut_freq.now().exp(), q: FLAT, gain: 0.0 }, self.sample_rate)
    }

    pub fn tick(&mut self, s: &Settings) {
        if self.fade.tick(s.on(COMP_ON)) {
            self.start(s);
        }
        if !self.fade.awake() {
            return;
        }
        self.threshold.tick(s.get(THRESHOLD));
        self.slope.tick(slope(s.get(RATIO)));
        self.knee.tick(s.get(KNEE));
        self.makeup.tick(makeup(s));
        self.mix.tick(s.get(COMP_MIX));
        self.cut_freq.tick(s.get(KEY_HP).ln());
        self.cutting.tick(Self::cuts(s));
        if self.cut_freq.moves() {
            self.low_cut.go(self.cut());
        } else {
            self.low_cut.stay();
        }
        self.low_cut.flush();
        self.curve = Curve { threshold: self.threshold.now(), slope: self.slope.now(), knee: self.knee.now() };
        let (attack, release) = (0.001 * s.get(ATTACK), 0.001 * s.get(RELEASE));
        self.auto = s.on(AUTO_RELEASE);
        self.attack = coef(attack, self.sample_rate);
        self.release = coef(release, self.sample_rate);
        // On the way back the first step alone sets the pace.
        self.fall = coef(attack.min(0.1 * release), self.sample_rate);
        self.forget = coef(FORGET * release, self.sample_rate);
        // The meter's needle falls 24 dB in a third of a second.
        self.level *= (-(GRID as f64) * 16.0 / self.sample_rate).exp();
        self.square.iter_mut().for_each(flush);
        flush(&mut self.level);
        for v in [&mut self.held, &mut self.usual, &mut self.now] {
            if !(*v >= NOTHING) {
                *v = 0.0;
            }
        }
    }

    /// `key` is what the detector may listen to instead.
    pub fn run(&mut self, x: &mut [Frame], key: &[Frame], at: usize, s: &Settings) {
        if !self.fade.awake() {
            return;
        }
        let (by_key, peaks) = (s.choice(SOURCE) == 1, s.choice(DETECT) == 0);
        // Below this square the curve does nothing: no logarithm needed.
        let quiet = gain(2.0 * (self.curve.threshold - 0.5 * self.curve.knee));
        for (i, x) in x.iter_mut().enumerate() {
            let mut heard = if by_key { key.get(i).copied().unwrap_or([0.0; 2]) } else { *x };
            if self.cutting.awake() {
                let c = self.low_cut.at(at + i);
                let cut = self.low_cut.step(&c, heard);
                let much = self.cutting.at(at + i);
                (0..2).for_each(|ch| heard[ch] += much * (cut[ch] - heard[ch]));
            }
            let square = heard.map(|v| v * v);
            (0..2).for_each(|ch| self.square[ch] += (square[ch] - self.square[ch]) * self.average);
            // An average that reads a sine as high as its peaks are.
            let level = if peaks { square[0].max(square[1]) } else { 2.0 * self.square[0].max(self.square[1]) };
            self.level = self.level.max(level);
            let wanted = if level > quiet { self.curve.reduction(10.0 * level.log10()) } else { 0.0 };
            let floor = if self.auto {
                if self.held > self.usual {
                    self.usual += (self.held - self.usual) * self.learn;
                } else {
                    self.usual -= self.usual * self.forget;
                }
                HABIT * self.usual
            } else {
                0.0
            };
            self.held = if wanted >= self.held { wanted } else { (self.held + (floor - self.held) * self.release).max(wanted) };
            let speed = if self.held > self.now { self.attack } else { self.fall };
            self.now += (self.held - self.now) * speed;
            let change = self.makeup.at(at + i) - self.now;
            if change != 0.0 {
                let much = self.mix.at(at + i) * self.fade.at(at + i);
                let g = 1.0 + much * (gain(change) - 1.0);
                x.iter_mut().for_each(|x| *x *= g);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curve_bends_in_its_knee_and_is_straight_beyond() {
        let c = Curve { threshold: -20.0, slope: slope(4.0), knee: 8.0 };
        assert_eq!((c.reduction(-60.0), c.reduction(-24.0)), (0.0, 0.0));
        assert!((c.reduction(-20.0) - 0.75).abs() < 1e-12, "an eighth of the knee, times the slope");
        assert!((c.reduction(-16.0) - 3.0).abs() < 1e-12 && (c.reduction(0.0) - 15.0).abs() < 1e-12);
        let hard = Curve { knee: 0.0, slope: slope(20.0), ..c };
        assert_eq!((hard.reduction(-20.0), hard.reduction(-10.0)), (0.0, 10.0));
        assert_eq!(slope(1.0), 0.0);
    }
}
