//! Filters: the cut between what moves and what stays, and the tone of what moves.

use crate::glide::{Glide, LAG};
use std::f64::consts::PI;

/// A state-variable filter of the second order.
struct Filter {
    sr: f64,
    damping: f64,
    hz: Glide,
    made_for: f64,
    c: [f64; 3],
}

impl Filter {
    fn new(damping: f64, sr: f64) -> Self {
        Self { sr, damping, hz: Glide::new(LAG, sr), made_for: f64::NAN, c: [0.0; 3] }
    }

    /// Glides in octaves.
    fn tick(&mut self, hz: f64, fresh: bool) {
        let to = hz.log2();
        if fresh {
            self.hz.snap(to);
        } else {
            self.hz.tick(to);
        }
        if self.hz.now() != self.made_for {
            self.made_for = self.hz.now();
            let g = (PI * self.made_for.exp2().min(0.45 * self.sr) / self.sr).tan();
            let a = 1.0 / (1.0 + g * (g + self.damping));
            self.c = [a, g * a, g * g * a];
        }
    }

    /// What is below and what is above.
    #[inline]
    fn step(&self, state: &mut [f64; 2], x: f64) -> [f64; 2] {
        let [a1, a2, a3] = self.c;
        let v3 = x - state[1];
        let band = a1 * state[0] + a2 * v3;
        let low = state[1] + a2 * state[0] + a3 * v3;
        *state = [2.0 * band - state[0], 2.0 * low - state[1]];
        [low, x - self.damping * band - low]
    }
}

fn settle(state: &mut [[f64; 2]; 2]) {
    state.iter_mut().flatten().filter(|v| !(v.abs() > 1e-30)).for_each(|v| *v = 0.0);
}

/// Cuts a sound in two at 12 dB per octave. The two together have every note as loud as it was.
pub struct Split {
    filter: Filter,
    state: [[f64; 2]; 2],
}

impl Split {
    pub fn new(sr: f64) -> Self {
        Self { filter: Filter::new(2.0, sr), state: [[0.0; 2]; 2] }
    }

    pub fn clear(&mut self) {
        self.state = [[0.0; 2]; 2];
    }

    pub fn tick(&mut self, hz: f64, fresh: bool) {
        self.filter.tick(hz, fresh);
        settle(&mut self.state);
    }

    /// Low and high of one side.
    #[inline]
    pub fn step(&mut self, side: usize, x: f64) -> [f64; 2] {
        let [low, high] = self.filter.step(&mut self.state[side], x);
        // Turned over: at this slope the halves are half a turn apart.
        [low, -high]
    }
}

/// Takes the top off, or, all the way up, nothing at all: not even a turn of its phase.
pub struct Tone {
    filter: Filter,
    state: [[f64; 2]; 2],
    much: Glide,
}

impl Tone {
    pub const OPEN: f64 = 20_000.0;

    pub fn new(sr: f64) -> Self {
        Self { filter: Filter::new(std::f64::consts::SQRT_2, sr), state: [[0.0; 2]; 2], much: Glide::new(LAG, sr) }
    }

    pub fn clear(&mut self) {
        self.state = [[0.0; 2]; 2];
    }

    pub fn tick(&mut self, hz: f64, fresh: bool) {
        self.filter.tick(hz, fresh);
        settle(&mut self.state);
        let much = ((Self::OPEN - hz) / 2000.0).clamp(0.0, 1.0);
        if fresh {
            self.much.snap(much);
        } else {
            self.much.tick(much);
        }
    }

    /// Frame `i` of the grid.
    #[inline]
    pub fn step(&mut self, side: usize, i: usize, x: f64) -> f64 {
        let low = self.filter.step(&mut self.state[side], x)[0];
        x + (low - x) * self.much.at(i)
    }
}

/// One pole, for the losses of a round and the shelf of a horn.
#[derive(Clone, Copy)]
pub struct Pole(f64);

impl Pole {
    pub fn new(hz: f64, sr: f64) -> Self {
        let g = (PI * hz.min(0.45 * sr) / sr).tan();
        Self(g / (1.0 + g))
    }

    /// One that takes `db` away at `hz`, at any sample rate: set by its corner, which lies higher, it would take less.
    pub fn losing(db: f64, hz: f64, sr: f64) -> Self {
        let g = (PI * hz.min(0.45 * sr) / sr).tan() / (crate::gain(2.0 * db) - 1.0).sqrt();
        Self(g / (1.0 + g))
    }

    #[inline]
    pub fn step(self, state: &mut f64, x: f64) -> f64 {
        let v = (x - *state) * self.0;
        let low = v + *state;
        *state = low + v;
        low
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_round_loses_as_much_at_every_sample_rate() {
        for sr in [44_100.0, 48_000.0, 96_000.0] {
            let (pole, mut state, mut power) = (Pole::losing(1.0, 8000.0, sr), 0.0, 0.0);
            for i in 0..sr as usize {
                power += pole.step(&mut state, (std::f64::consts::TAU * 8000.0 * i as f64 / sr).sin()).powi(2) * 2.0 / sr;
            }
            assert!((10.0 * power.log10() + 1.0).abs() < 0.01, "{sr}: {power}");
        }
    }

    #[test]
    fn low_and_high_together_are_as_loud_as_before() {
        let sr = 48_000.0;
        for hz in [30.0, 120.0, 400.0, 5000.0] {
            let mut split = Split::new(sr);
            split.tick(120.0, true);
            let (mut whole, mut lows) = (0.0, 0.0);
            for i in 0..96_000 {
                let [low, high] = split.step(0, (std::f64::consts::TAU * hz * f64::from(i) / sr).sin());
                if i >= 48_000 {
                    whole += (low + high).powi(2) / 24_000.0;
                    lows += low * low / 24_000.0;
                }
            }
            assert!((whole - 1.0).abs() < 1e-3, "{hz}: {whole}");
            let want = 1.0 / (1.0 + (hz / 120.0f64).powi(2)).powi(2);
            assert!((lows - want).abs() < 0.01, "{hz}: {lows} for {want}");
        }
    }
}
