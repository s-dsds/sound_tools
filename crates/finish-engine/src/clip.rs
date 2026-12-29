//! The clipper: cuts the tips off the wave, at eight times the rate. Only what it takes away goes through
//! the filters; the sound itself passes beside them, and where nothing is cut it is the same bit by bit.

use crate::glide::{Fade, Glide};
use crate::params::{Settings, CEILING, CLIP_ABOVE, CLIP_ON};
use crate::{gain, Frame, Late, GRID};
use dsp_kit::clip::Clip;
use dsp_kit::oversample::{ratio_for, Oversampler};
use dsp_kit::smooth::coef;

/// Where the bend begins, as a share of the height where it cuts: 2 dB under it.
const BEGIN: f64 = 0.794_328_234_724_281_5;
const SOFT: f64 = 1.0 - BEGIN;
/// Seconds over which the share of cut frames is taken.
const RECENT: f64 = 3.0;

/// What a wave of height `x` becomes; 1 is where it cuts.
pub fn curve(x: f64) -> f64 {
    x + taken(x)
}

/// What the curve adds: nothing, or something against `x`.
#[inline]
fn taken(x: f64) -> f64 {
    let over = x.abs() - BEGIN;
    if over <= 0.0 {
        0.0
    } else {
        (over - SOFT * (1.0 - (-over / SOFT).exp())).copysign(-x)
    }
}

/// Its integral.
#[inline]
fn area(x: f64) -> f64 {
    let over = x.abs() - BEGIN;
    if over <= 0.0 {
        0.0
    } else {
        SOFT * over + SOFT * SOFT * ((-over / SOFT).exp() - 1.0) - 0.5 * over * over
    }
}

pub struct Clipper {
    fade: Fade,
    /// Where it cuts, dB.
    height: Glide,
    late: Late<Frame>,
    over: [Oversampler; 2],
    clip: [Clip; 2],
    /// Share of the frames that were cut lately.
    share: f64,
    recent: f64,
}

impl Clipper {
    pub fn new(sample_rate: f64) -> Self {
        let over = Oversampler::new(ratio_for(sample_rate));
        Self {
            fade: Fade::new(2 * Oversampler::LATENCY, sample_rate),
            height: Glide::new(0.0, sample_rate),
            late: Late::new(Oversampler::LATENCY),
            over: [over.clone(), over],
            clip: [Clip::default(); 2],
            share: 0.0,
            recent: coef(RECENT, sample_rate),
        }
    }

    pub fn latency(&self) -> usize {
        self.late.len()
    }

    /// The share (0..=1) of frames that were cut in the last seconds.
    pub fn share(&self) -> f64 {
        self.share
    }

    fn start(&mut self, s: &Settings) {
        self.height.snap(s.get(CEILING) + s.get(CLIP_ABOVE));
        self.over.iter_mut().for_each(Oversampler::reset);
        self.clip.iter_mut().for_each(Clip::reset);
    }

    pub fn snap(&mut self, s: &Settings) {
        self.start(s);
        self.late.clear();
        self.share = 0.0;
        self.fade.snap(s.on(CLIP_ON));
    }

    pub fn tick(&mut self, s: &Settings) {
        if self.fade.tick(s.on(CLIP_ON)) {
            self.start(s);
        }
        self.height.tick(s.get(CEILING) + s.get(CLIP_ABOVE));
        if !self.fade.awake() || self.share < 1e-6 {
            self.share = 0.0;
        }
    }

    /// Leaves in `cut` what was added to each frame.
    pub fn run(&mut self, x: &mut [Frame], cut: &mut [Frame; GRID], at: usize) {
        let awake = self.fade.awake();
        let still = gain(self.height.now());
        for (i, x) in x.iter_mut().enumerate() {
            let new = *x;
            *x = self.late.next(new);
            if !awake {
                continue;
            }
            let height = if self.height.moves() { gain(self.height.at(at + i)) } else { still };
            let (much, down) = (self.fade.at(at + i), 1.0 / height);
            let mut over = false;
            for ch in 0..2 {
                let clip = &mut self.clip[ch];
                let less = self.over[ch].run(new[ch], |v| {
                    let v = v * down;
                    over |= v.abs() > 1.0;
                    clip.average(v, taken, area)
                });
                if less != 0.0 {
                    cut[i][ch] = much * height * less;
                    x[ch] += cut[i][ch];
                }
            }
            self.share += (f64::from(u8::from(over)) - self.share) * self.recent;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curve_is_straight_then_bends_without_a_corner_and_never_gets_over_its_height() {
        let slope = |x: f64| (curve(x + 1e-6) - curve(x - 1e-6)) / 2e-6;
        let mut last = 0.0;
        for i in 1..400 {
            let x = 0.01 * f64::from(i);
            let y = curve(x);
            assert!(y >= last && y <= 1.0 && curve(-x) == -y, "{x}: {y}");
            assert!(x > BEGIN || y == x, "straight under the bend");
            let grown = (area(x + 1e-6) - area(x - 1e-6)) / 2e-6;
            assert!((grown - taken(x)).abs() < 1e-6 && area(-x) == area(x), "{x}: {grown}, not {}", taken(x));
            last = y;
        }
        assert!((slope(BEGIN + 1e-4) - 1.0).abs() < 1e-3);
    }
}
