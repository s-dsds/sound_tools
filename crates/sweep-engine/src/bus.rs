//! What all notes go through together: a round ceiling, and the level.

use crate::config::gain;
use crate::params::{self, Values, TABLE};
use dsp_kit::clip::Clip;
use dsp_kit::oversample::{ratio_for, Oversampler};

/// Up to here the ceiling is no curve at all: what is not loud goes through untouched.
const KNEE: f64 = 0.5;
/// Where the ceiling is. The way down lets a flat wave stand out by a little.
const CEILING: f64 = 0.84;
/// Nothing goes over this at a volume of 0 dB: -1 dB.
pub const LIMIT: f64 = 0.891;
/// Seconds in which levels arrive.
const EASE: f64 = 0.003;

/// Straight, then round towards 1.
fn curve(x: f64) -> f64 {
    let (size, room) = (x.abs(), 1.0 - KNEE);
    if size <= KNEE { x } else { (KNEE + room * ((size - KNEE) / room).tanh()).copysign(x) }
}

/// Its integral.
fn area(x: f64) -> f64 {
    let (size, room) = (x.abs(), 1.0 - KNEE);
    if size <= KNEE {
        return 0.5 * size * size;
    }
    let over = (size - KNEE) / room;
    let round = over + (-2.0 * over).exp().ln_1p() - std::f64::consts::LN_2;
    0.5 * KNEE * KNEE + KNEE * (size - KNEE) + room * room * round
}

/// A level on its way.
#[derive(Clone, Copy, Debug, Default)]
struct Level {
    now: f64,
    to: f64,
}

impl Level {
    #[inline]
    fn next(&mut self, ease: f64) -> f64 {
        if self.now != self.to {
            self.now = if (self.to - self.now).abs() < 1e-5 { self.to } else { self.now + ease * (self.to - self.now) };
        }
        self.now
    }
}

pub(crate) struct Bus {
    ease: f64,
    /// Frames until what came in last has left.
    left: usize,
    volume: Level,
    push: Level,
    over: [Oversampler; 2],
    clip: [Clip; 2],
}

impl Bus {
    pub fn new(rate: f64) -> Self {
        let over = Oversampler::new(ratio_for(rate));
        Self {
            ease: 1.0 - (-1.0 / (EASE * rate)).exp(),
            left: 0,
            volume: Level::default(),
            push: Level::default(),
            over: [over.clone(), over],
            clip: Default::default(),
        }
    }

    pub fn aim(&mut self, v: &Values) {
        let db = v[params::VOLUME];
        self.volume.to = if db <= TABLE[params::VOLUME].spec.min { 0.0 } else { gain(f64::from(db)) };
        self.push.to = gain(f64::from(v[params::PUSH]));
    }

    /// Levels where they are to be.
    pub fn settle(&mut self) {
        self.volume.now = self.volume.to;
        self.push.now = self.push.to;
    }

    pub fn clear(&mut self) {
        self.left = 0;
        self.over.iter_mut().for_each(Oversampler::reset);
        self.clip.iter_mut().for_each(Clip::reset);
    }

    pub fn is_quiet(&self) -> bool {
        self.left == 0
    }

    /// Something comes in: keep going until it has rung out.
    pub fn wake(&mut self) {
        self.left = 2 * Oversampler::LATENCY + 2;
    }

    #[inline]
    pub fn frame(&mut self, left: f64, right: f64) -> [f32; 2] {
        let (push, volume) = (self.push.next(self.ease), self.volume.next(self.ease));
        let sides = [left, right];
        let out = std::array::from_fn(|n| {
            let clip = &mut self.clip[n];
            let y = self.over[n].run(push * sides[n], |x| clip.average(x, curve, area));
            (volume * (CEILING * y).clamp(-LIMIT, LIMIT)) as f32
        });
        self.left = self.left.saturating_sub(1);
        if self.left == 0 {
            self.clear();
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ceiling_is_straight_below_its_knee_and_has_its_own_integral() {
        for i in -400..400 {
            let x = f64::from(i) * 0.01 + 0.003;
            let slope = (area(x + 1e-5) - area(x - 1e-5)) / 2e-5;
            assert!((slope - curve(x)).abs() < 1e-5, "{x}: {slope}, not {}", curve(x));
            assert!(curve(x).abs() < 1.0 && (x.abs() > KNEE || curve(x) == x));
        }
    }
}
