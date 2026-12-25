//! A true single-sideband shifter: every frequency moves by the same number of Hz, so harmonics
//! stop being harmonic.
//!
//! Two chains of allpasses keep a quarter turn between them from 20 Hz up; turning the pair
//! shifts the spectrum. The dry sound is taken from the first chain, so at a shift of 0 dry and
//! wet are the same and Mix does nothing.

use crate::half::design;
use crate::line::Line;
use crate::tools::{clamp, floor, guard, out, peak_of, pieces, soft2, unit, Lin, Pair, Tail};
use crate::ShifterSettings;
use std::f64::consts::TAU;

/// Allpasses in both chains together.
const N: usize = 14;
/// The feedback comes back this much later, so each round is heard as a step.
const LOOP_SECONDS: f64 = 0.011;

/// Single-sideband frequency shifter.
pub struct Shifter {
    sr: f64,
    target: ShifterSettings,
    /// Shift, feedback and mix at the end of the last block.
    now: Option<[f64; 3]>,
    c: [f64; N],
    /// The last two inputs and outputs of each allpass.
    x: [[Pair; 2]; N],
    y: [[Pair; 2]; N],
    late: Pair,
    /// Position of the turn, in cycles.
    phase: f64,
    line: Line,
    delay: usize,
    tail: Tail,
}

impl Shifter {
    pub fn new(sample_rate: f64) -> Self {
        let sr = sample_rate.max(8000.0);
        let delay = (LOOP_SECONDS * sr) as usize;
        Self {
            sr,
            target: ShifterSettings::default(),
            now: None,
            // The quarter turn holds from half the transition up.
            c: design(2.0 * 18.0 / sr),
            x: [[Pair::ZERO; 2]; N],
            y: [[Pair::ZERO; 2]; N],
            late: Pair::ZERO,
            phase: 0.0,
            line: Line::new(delay),
            delay,
            tail: Tail::new(),
        }
    }

    pub fn set(&mut self, settings: &ShifterSettings) {
        self.target = *settings;
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        pieces(l, r, |l, r| self.block(l, r));
    }

    fn block(&mut self, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let s = &self.target;
        let to = [clamp(s.shift, -1000.0, 1000.0) / self.sr, 0.93 * unit(s.feedback), unit(s.mix)];
        let from = self.now.replace(to).unwrap_or(to);
        let [mut step, mut feedback, mut mix] = [0, 1, 2].map(|i| Lin::new(from[i], to[i], n));
        let input = peak_of(l, r);
        for (l, r) in l.iter_mut().zip(r.iter_mut()) {
            let back = self.line.tap(self.delay);
            let x = Pair::new(guard(*l), guard(*r)) + soft2(back, 1.5, 1.0 / 1.5) * feedback.next();
            // Even allpasses are one chain, odd ones the other; the second runs a sample late.
            let mut v = [x, x];
            for i in 0..N {
                let input = v[i % 2];
                let y = (input + self.y[i][1]) * self.c[i] - self.x[i][1];
                self.x[i] = [input, self.x[i][0]];
                self.y[i] = [y, self.y[i][0]];
                v[i % 2] = y;
            }
            let (real, turned) = (v[0], self.late);
            self.late = v[1];
            self.phase += step.next();
            self.phase -= floor(self.phase);
            let (sin, cos) = (TAU * self.phase).sin_cos();
            let wet = real * cos + turned * sin;
            self.line.push(wet);
            let y = real + (wet - real) * mix.next();
            *l = out(y.0[0]);
            *r = out(y.0[1]);
        }
        // With no shift the turn must be back at 0, or the wet sound would stay turned.
        if to[0] == 0.0 && from[0] == 0.0 && self.phase != 0.0 {
            let rest = if self.phase > 0.5 { 1.0 - self.phase } else { -self.phase };
            self.phase += rest * (1.0 - (-(n as f64) / (0.01 * self.sr)).exp());
            if self.phase < 1e-9 || self.phase >= 1.0 - 1e-9 {
                self.phase = 0.0;
            }
        }
        self.x.iter_mut().chain(&mut self.y).flatten().for_each(Pair::flush);
        self.tail.feed(input.max(peak_of(l, r)), n);
    }

    pub fn reset(&mut self) {
        self.now = None;
        self.x = [[Pair::ZERO; 2]; N];
        self.y = [[Pair::ZERO; 2]; N];
        self.late = Pair::ZERO;
        self.phase = 0.0;
        self.line.clear();
        self.tail = Tail::new();
    }

    pub fn idle(&self) -> bool {
        self.tail.over((0.05 * self.sr) as usize)
    }
}
