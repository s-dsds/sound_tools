//! Keeps the wave around its middle: a clip that cuts one side more than the other moves it, and drive makes
//! more of what came in off the middle. Both cost the limiter room and cannot be heard.
//!
//! What is slower than a few hertz is measured and taken away again. Where nothing was cut and nothing is driven
//! there is nothing to take, and the sound passes bit by bit.

use crate::{Frame, GRID};
use dsp_kit::smooth::coef;

/// Under this many hertz: 30 Hz loses 0.04 dB by it.
const SLOW: f64 = 3.0;
const NOTHING: f64 = 1e-9;

pub struct Middle {
    follow: f64,
    off: Frame,
    /// The whole sound is looked at, not only what the clipper did.
    whole: bool,
}

impl Middle {
    pub fn new(sample_rate: f64) -> Self {
        Self { follow: coef(1.0 / (std::f64::consts::TAU * SLOW), sample_rate), off: [0.0; 2], whole: false }
    }

    pub fn snap(&mut self, whole: bool) {
        (self.off, self.whole) = ([0.0; 2], whole);
    }

    /// `whole` may change at any time: only what is measured changes with it, and that moves slowly.
    pub fn tick(&mut self, whole: bool) {
        self.whole = whole;
        self.off.iter_mut().filter(|off| off.abs() < NOTHING).for_each(|off| *off = 0.0);
    }

    /// `cut` is what the clipper added to `x`.
    pub fn run(&mut self, x: &mut [Frame], cut: &[Frame; GRID]) {
        for (x, cut) in x.iter_mut().zip(cut) {
            for ch in 0..2 {
                let seen = if self.whole { x[ch] } else { cut[ch] };
                self.off[ch] += (seen - self.off[ch]) * self.follow;
                if self.off[ch] != 0.0 {
                    x[ch] -= self.off[ch];
                }
            }
        }
    }
}
