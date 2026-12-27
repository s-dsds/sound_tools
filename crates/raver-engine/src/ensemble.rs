//! The ensemble: a chorus of short, moving delays, as old polysynths and string machines had one
//! soldered in. Not an echo: nothing in it lasts longer than a fiftieth of a second.

use crate::osc::sine;
use crate::params::{self, Values};

/// Room for the longest delay at 192 kHz.
const LEN: usize = 8192;
/// Voices of the richest kind.
const LINES: usize = 3;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Kind {
    /// Middle of the delay in milliseconds.
    middle: f32,
    /// A slow movement and a fast one: milliseconds at full depth, and turns per second.
    slow: (f32, f64),
    fast: (f32, f64),
    lines: usize,
}

const KINDS: [Kind; 4] = [
    Kind { middle: 0.0, slow: (0.0, 0.0), fast: (0.0, 0.0), lines: 0 },
    Kind { middle: 4.0, slow: (3.2, 0.51), fast: (0.0, 0.0), lines: 2 },
    Kind { middle: 4.0, slow: (3.2, 0.87), fast: (0.12, 9.75), lines: 2 },
    Kind { middle: 8.0, slow: (4.6, 0.62), fast: (0.52, 5.9), lines: 3 },
];

pub struct Ensemble {
    past: Box<[[f32; 2]]>,
    at: usize,
    slow: f64,
    fast: f64,
    /// What is heard of the moving voices and of the plain sound, on their way to the setting.
    wet: f32,
    dry: f32,
    depth: f32,
    /// Bucket chains are dark: one low-pass per line.
    dark: [f32; LINES],
    rate: f64,
}

impl Ensemble {
    pub fn new(rate: f64) -> Self {
        Self {
            past: vec![[0.0; 2]; LEN].into_boxed_slice(),
            at: 0,
            slow: 0.0,
            fast: 0.0,
            wet: 0.0,
            dry: 1.0,
            depth: 0.5,
            dark: [0.0; LINES],
            rate,
        }
    }

    pub fn reset(&mut self) {
        self.past.fill([0.0; 2]);
        self.dark = [0.0; LINES];
        (self.slow, self.fast) = (0.0, 0.0);
    }

    /// Goes to its setting at once.
    pub fn settle(&mut self, v: &Values) {
        let (wet, dry) = Self::mix(v);
        (self.wet, self.dry, self.depth) = (wet, dry, v[params::ENSEMBLE_DEPTH]);
    }

    fn mix(v: &Values) -> (f32, f32) {
        if params::index(v, params::ENSEMBLE_KIND) == 0 {
            return (0.0, 1.0);
        }
        // Equal loudness on the way from one to the other.
        let turn = v[params::ENSEMBLE_MIX] * std::f32::consts::FRAC_PI_2;
        (turn.sin(), turn.cos())
    }

    pub fn run(&mut self, v: &Values, left: &mut [f32], right: &mut [f32]) {
        let kind = KINDS[params::index(v, params::ENSEMBLE_KIND).min(3)];
        let (wet, dry) = Self::mix(v);
        let ms = self.rate as f32 / 1000.0;
        let ease = (1.0 - (-1.0 / (0.01 * self.rate)).exp()) as f32;
        let speed = f64::from(v[params::ENSEMBLE_SPEED]) / self.rate;
        let shade = (1.0 - (-std::f64::consts::TAU * 9500.0 / self.rate).exp()) as f32;
        if kind.lines == 0 && self.wet < 1e-7 {
            // Only remembers, for when it is switched on.
            for (l, r) in left.iter().zip(right.iter()) {
                self.past[self.at] = [*l, *r];
                self.at = (self.at + 1) % LEN;
            }
            return;
        }
        // Fades out with the lines of the kind that was on.
        let kind = if kind.lines == 0 { KINDS[1] } else { kind };
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            self.past[self.at] = [*l, *r];
            self.at = (self.at + 1) % LEN;
            self.wet += ease * (wet - self.wet);
            self.dry += ease * (dry - self.dry);
            self.depth += ease * (v[params::ENSEMBLE_DEPTH] - self.depth);
            self.slow = (self.slow + kind.slow.1 * speed).fract();
            self.fast = (self.fast + kind.fast.1 * speed).fract();
            let mut out = [0.0; LINES];
            for (i, y) in out.iter_mut().enumerate().take(kind.lines) {
                let turn = i as f64 / kind.lines as f64;
                let swing = kind.slow.0 * sine((self.slow + turn).fract() as f32) + kind.fast.0 * sine((self.fast + turn).fract() as f32);
                let delay = (kind.middle + self.depth * swing).max(0.3) * ms;
                // Of two lines each hears its own side, of three the middle one hears both.
                let share = match (kind.lines, i) {
                    (2, 0) | (3, 0) => (1.0, 0.0),
                    (2, 1) | (3, 2) => (0.0, 1.0),
                    _ => (0.5, 0.5),
                };
                let x = self.read(delay, share);
                self.dark[i] += shade * (x - self.dark[i]);
                *y = self.dark[i];
            }
            let wide = if kind.lines == 2 {
                [out[0], out[1]]
            } else {
                [0.8 * (out[0] + 0.7 * out[1]), 0.8 * (out[2] + 0.7 * out[1])]
            };
            *l = self.dry * *l + self.wet * wide[0];
            *r = self.dry * *r + self.wet * wide[1];
        }
    }

    /// The sound `delay` samples ago, between samples by a cubic through four of them.
    #[inline]
    fn read(&self, delay: f32, (left, right): (f32, f32)) -> f32 {
        let delay = delay.clamp(1.0, (LEN - 4) as f32);
        let (whole, part) = (delay as usize, delay.fract());
        let get = |back: usize| {
            let [l, r] = self.past[(self.at + LEN - 1 - back) % LEN];
            l * left + r * right
        };
        let (a, b, c, d) = (get(whole - 1), get(whole), get(whole + 1), get(whole + 2));
        let (c1, c2, c3) = (0.5 * (c - a), a - 2.5 * b + 2.0 * c - 0.5 * d, 0.5 * (d - a) + 1.5 * (b - c));
        ((c3 * part + c2) * part + c1) * part + b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f64 = 48_000.0;

    fn run(kind: f32, mix: f32) -> [Vec<f32>; 2] {
        let mut v = params::defaults();
        v[params::ENSEMBLE_KIND] = kind;
        v[params::ENSEMBLE_MIX] = mix;
        let mut e = Ensemble::new(SR);
        e.settle(&v);
        let mut l: Vec<f32> = (0..96_000).map(|i| (std::f64::consts::TAU * 440.0 * f64::from(i) / SR).sin() as f32).collect();
        let mut r = l.clone();
        e.run(&v, &mut l, &mut r);
        [l, r]
    }

    #[test]
    fn switched_off_it_leaves_the_sound_as_it_is() {
        let [l, r] = run(0.0, 1.0);
        assert!(l.iter().enumerate().all(|(i, y)| (y - (std::f64::consts::TAU * 440.0 * i as f64 / SR).sin() as f32).abs() < 1e-6));
        assert_eq!(l, r);
    }

    #[test]
    fn every_kind_moves_the_pitch_a_little_and_the_sides_apart() {
        for kind in [1.0, 2.0, 3.0] {
            let [l, r] = run(kind, 1.0);
            let far = l.iter().zip(&r).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            assert!(far > 0.5, "kind {kind}: the sides differ by {far}");
            // Turns of the wave in pieces of 100 ms: they change, and by no more than a semitone.
            let turns: Vec<f32> = l[4800..]
                .chunks(9600)
                .map(|c| {
                    let ups: Vec<f32> = c.windows(2).enumerate().filter(|(_, w)| w[0] < 0.0 && w[1] >= 0.0).map(|(i, w)| i as f32 - w[0] / (w[1] - w[0])).collect();
                    (ups.len() - 1) as f32 / (ups[ups.len() - 1] - ups[0]) * SR as f32
                })
                .collect();
            let (low, high) = turns.iter().fold((f32::MAX, 0.0f32), |(a, b), t| (a.min(*t), b.max(*t)));
            assert!(high - low > 0.5 && low > 415.0 && high < 466.0, "kind {kind}: {low} to {high} Hz");
            assert!(l.iter().chain(&r).all(|y| y.abs() < 1.7));
        }
    }
}
