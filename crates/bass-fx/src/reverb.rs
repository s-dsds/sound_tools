//! The space: from a tight room to a hall that hangs for twenty seconds.
//!
//! ```text
//! in ─ low cut ─ pre-delay ─┬─ 6 taps a side ────────────────────── early ─┐
//!                           └─ 4 allpasses a side ─ 16 lines, mixed ─ late ─┴─ duck ─ mix ─ + dry
//! ```
//!
//! Sixteen delay lines with no simple ratios between them feed each other through a Hadamard
//! matrix. Each loses its share per round, highs faster than lows, and its length wanders a
//! little, so nothing rings metallic. Changing the size glides.

use crate::line::Line;
use crate::tools::{clamp, guard, out, peak_of, pieces, unit, Ducker, Lin, Pair, Tail, SILENT};
use crate::ReverbSettings;
use dsp_kit::filter::{Svf, SvfCoefs};
use std::array::from_fn;
use std::f64::consts::TAU;

const LINES: usize = 16;
/// Line lengths in ms at scale 1.
const LENGTHS: [f64; LINES] =
    [13.3, 15.1, 17.3, 19.1, 21.7, 24.1, 26.3, 28.9, 31.7, 34.3, 37.1, 40.3, 43.7, 47.3, 51.1, 55.7];
/// Every time is scaled by this at size 0 and size 1.
const SCALE: [f64; 2] = [0.22, 1.6];
/// Pre-delay in ms at scale 1.
const PRE: f64 = 14.0;
/// Early reflections of each side: ms at scale 1, gain, and the side they listen to.
const EARLY: [[(f64, f64, usize); 6]; 2] = [
    [(4.3, 0.75, 0), (9.7, -0.6, 1), (16.1, 0.52, 0), (24.9, 0.42, 1), (34.7, -0.33, 0), (47.3, 0.25, 1)],
    [(5.9, 0.73, 1), (8.3, -0.62, 0), (18.7, 0.5, 1), (22.3, 0.43, 0), (37.9, -0.32, 1), (44.1, 0.26, 0)],
];
const DIFFUSE: [[f64; 4]; 2] = [[2.13, 3.67, 5.9, 8.81], [2.41, 3.29, 6.37, 8.17]];
const DIFFUSE_GAIN: f64 = 0.62;
/// How far (ms) and how fast (Hz, per line from the first to the last) the lengths wander.
const WANDER: f64 = 0.22;
const WANDER_RATE: [f64; 2] = [0.21, 1.1];
/// Bent sign patterns for getting in and out: were one of them a row of the mixing matrix, the
/// loop of a single line would come back as an echo.
const IN: [[f32; LINES]; 2] = [
    [1.0, 1.0, 1.0, 1.0, -1.0, 1.0, 1.0, -1.0, 1.0, -1.0, 1.0, -1.0, -1.0, -1.0, 1.0, 1.0],
    [1.0, -1.0, -1.0, -1.0, -1.0, 1.0, -1.0, -1.0, 1.0, -1.0, 1.0, 1.0, 1.0, -1.0, -1.0, -1.0],
];
const OUT: [[f32; LINES]; 2] = [
    [1.0, 1.0, 1.0, 1.0, -1.0, 1.0, 1.0, -1.0, 1.0, 1.0, -1.0, -1.0, -1.0, 1.0, -1.0, 1.0],
    [1.0, -1.0, 1.0, -1.0, -1.0, 1.0, 1.0, -1.0, -1.0, -1.0, 1.0, 1.0, -1.0, -1.0, -1.0, -1.0],
];
/// Frames between updates of everything that moves inside, counted by the unit itself.
const GRID: usize = 16;

/// Reverberation.
pub struct Reverb {
    sr: f64,
    target: ReverbSettings,
    /// Duck and mix at the end of the last block.
    now: Option<[f64; 2]>,
    cut: [Svf; 2],
    cut_coefs: SvfCoefs,
    pre: Line,
    diffuse: [Line; 4],
    /// The sixteen lines side by side: one row per frame.
    lines: Vec<[f32; LINES]>,
    at: usize,
    filled: usize,
    damped: [f32; LINES],
    /// Per line: damping pole and gain of a round.
    loss: [[f32; LINES]; 2],
    /// Read positions and their steps along the grid.
    pos: [f64; LINES],
    step: [f64; LINES],
    late: f64,
    scale: f64,
    phase: [f64; LINES],
    left: usize,
    duck: Ducker,
    tail: Tail,
}

impl Reverb {
    pub fn new(sample_rate: f64) -> Self {
        let sr = sample_rate.max(8000.0);
        let frames = |ms: f64| (ms * 1e-3 * sr * SCALE[1]) as usize + 8;
        let mut reverb = Self {
            sr,
            target: ReverbSettings::default(),
            now: None,
            cut: [Svf::default(); 2],
            cut_coefs: SvfCoefs::new(250.0, 0.7, sr),
            pre: Line::new(frames(PRE + 48.0)),
            diffuse: from_fn(|i| Line::new(frames(DIFFUSE[0][i].max(DIFFUSE[1][i])))),
            lines: vec![[0.0; LINES]; frames(LENGTHS[LINES - 1] + 2.0).next_power_of_two()],
            at: 0,
            filled: 0,
            damped: [0.0; LINES],
            loss: [[0.0; LINES]; 2],
            pos: [0.0; LINES],
            step: [0.0; LINES],
            late: 0.0,
            scale: 0.0,
            phase: [0.0; LINES],
            left: 0,
            duck: Ducker::new(sr),
            tail: Tail::new(),
        };
        reverb.reset();
        reverb
    }

    pub fn set(&mut self, settings: &ReverbSettings) {
        self.target = *settings;
    }

    /// Works out the next `GRID` frames.
    fn steer(&mut self, jump: bool) {
        let s = &self.target;
        let to = SCALE[0] * (SCALE[1] / SCALE[0]).powf(unit(s.size));
        let blend = if jump { 1.0 } else { 1.0 - (-(GRID as f64) / (0.12 * self.sr)).exp() };
        self.scale += (to - self.scale) * blend;
        let ms = 1e-3 * self.sr;
        let decay = clamp(s.decay, 0.1, 20.0);
        let high_decay = decay * (0.75 - 0.68 * unit(s.damp));
        self.cut_coefs = SvfCoefs::new(clamp(s.lowcut, 20.0, 2000.0), 0.7, self.sr);
        for k in 0..LINES {
            let rate = WANDER_RATE[0] + (WANDER_RATE[1] - WANDER_RATE[0]) * k as f64 / LINES as f64;
            self.phase[k] = (self.phase[k] + rate * GRID as f64 / self.sr).fract();
            let to = (LENGTHS[k] * self.scale + WANDER * (TAU * self.phase[k]).sin()) * ms;
            if jump {
                self.pos[k] = to;
            }
            self.step[k] = (to - self.pos[k]) / GRID as f64;
            // 60 dB lost in `decay` seconds at the bottom, in `high_decay` at the top.
            let seconds = LENGTHS[k] * 1e-3 * self.scale;
            let low = 10f64.powf(-3.0 * seconds / decay);
            let ratio = 10f64.powf(-3.0 * seconds / high_decay) / low;
            let pole = (1.0 - ratio) / (1.0 + ratio);
            self.loss[0][k] = pole as f32;
            self.loss[1][k] = (low * (1.0 - pole)) as f32;
        }
        // Short lines and long decays pile up more: evened out, so that Size and Decay change
        // the space and not so much the loudness.
        self.late = 0.42 * (self.scale / decay).sqrt().min(2.0).powf(0.8);
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        pieces(l, r, |l, r| self.block(l, r));
    }

    fn block(&mut self, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let to = [unit(self.target.duck), unit(self.target.mix)];
        let fresh = self.now.is_none();
        let from = self.now.replace(to).unwrap_or(to);
        let [mut duck, mut mix] = [0, 1].map(|i| Lin::new(from[i], to[i], n));
        if fresh {
            self.steer(true);
            self.left = GRID;
        }
        let ms = 1e-3 * self.sr;
        let mask = self.lines.len() - 1;
        let mut peak = peak_of(l, r) as f32;
        for (l, r) in l.iter_mut().zip(r.iter_mut()) {
            if self.left == 0 {
                self.left = GRID;
                self.steer(false);
            }
            self.left -= 1;
            let dry = Pair::new(guard(*l), guard(*r));
            let x = Pair::new(self.cut[0].tick(&self.cut_coefs, dry.0[0] as f32).high, self.cut[1].tick(&self.cut_coefs, dry.0[1] as f32).high);
            self.pre.push(x);
            let unit_ms = self.scale * ms;

            let mut early = Pair::ZERO;
            for (side, taps) in EARLY.iter().enumerate() {
                for &(at, gain, from) in taps {
                    early.0[side] += gain * linear(&self.pre, (PRE * 0.5 + at) * unit_ms, from);
                }
            }
            let mut v = Pair([linear(&self.pre, PRE * unit_ms, 0), linear(&self.pre, PRE * unit_ms, 1)]);
            for (i, line) in self.diffuse.iter_mut().enumerate() {
                // Fixed lengths: these only smear.
                let held = Pair([line.tap((DIFFUSE[0][i] * ms) as usize).0[0], line.tap((DIFFUSE[1][i] * ms) as usize).0[1]]);
                let w = v + held * DIFFUSE_GAIN;
                line.push(w);
                v = held - w * DIFFUSE_GAIN;
            }

            // Read all lines first, then do the arithmetic side by side.
            let mut rows = [[0.0f32; LINES]; 4];
            let mut part = [0.0f32; LINES];
            for k in 0..LINES {
                self.pos[k] += self.step[k];
                let d = self.pos[k];
                let i = d as i32;
                part[k] = (d - f64::from(i)) as f32;
                let i = i as usize;
                if i + 2 < self.filled {
                    // The newest row is one frame back.
                    let first = (self.at + 2).wrapping_sub(i);
                    for (n, row) in rows.iter_mut().enumerate() {
                        row[k] = self.lines[first.wrapping_sub(n) & mask][k];
                    }
                }
            }
            let mut y = [0.0f32; LINES];
            for k in 0..LINES {
                let f = part[k];
                let (a, b, c) = (f + 1.0, f - 1.0, f - 2.0);
                y[k] = (a * f * b * rows[3][k] - f * b * c * rows[0][k]) * (1.0 / 6.0) + 0.5 * a * c * (b * rows[1][k] - f * rows[2][k]);
            }
            for k in 0..LINES {
                self.damped[k] = self.loss[1][k] * y[k] + self.loss[0][k] * self.damped[k];
            }
            y = self.damped;
            let late: [f64; 2] = from_fn(|side| f64::from(y.iter().zip(&OUT[side]).map(|(v, s)| v * s).sum::<f32>()));
            hadamard(&mut y);
            let (a, b) = (0.4 * v.0[0] as f32, 0.4 * v.0[1] as f32);
            for k in 0..LINES {
                y[k] += IN[0][k] * a + IN[1][k] * b;
                peak = peak.max(y[k].abs());
            }
            self.at = (self.at + 1) & mask;
            self.lines[self.at] = y;
            self.filled = (self.filled + 1).min(self.lines.len());

            let wet = early * 0.4 + Pair(late) * self.late;
            let out_pair = dry + wet * (mix.next() * self.duck.tick(dry, duck.next()));
            *l = out(out_pair.0[0]);
            *r = out(out_pair.0[1]);
        }
        self.cut.iter_mut().for_each(Svf::flush);
        self.duck.flush();
        for v in &mut self.damped {
            if !(v.abs() > 1e-25) {
                *v = 0.0;
            }
        }
        self.tail.feed(f64::from(peak), n);
        if self.idle() && self.filled > 0 && f64::from(peak) < SILENT * 0.1 {
            // What is left would sink into denormals.
            self.filled = 0;
            self.damped = [0.0; LINES];
        }
    }

    pub fn reset(&mut self) {
        self.now = None;
        self.cut.iter_mut().for_each(Svf::reset);
        self.pre.clear();
        self.diffuse.iter_mut().for_each(Line::clear);
        self.filled = 0;
        self.damped = [0.0; LINES];
        self.phase = from_fn(|k| k as f64 / LINES as f64);
        self.left = 0;
        self.duck.reset();
        self.tail = Tail::new();
    }

    pub fn idle(&self) -> bool {
        self.tail.over((0.2 * self.sr) as usize)
    }
}

#[inline(always)]
fn linear(line: &Line, d: f64, side: usize) -> f64 {
    let i = d as i32;
    let a = line.tap(i as usize).0[side];
    a + (line.tap(i as usize + 1).0[side] - a) * (d - f64::from(i))
}

/// The Hadamard transform, scaled to keep the energy.
#[inline(always)]
fn hadamard(x: &mut [f32; LINES]) {
    let mut h = 1;
    while h < LINES {
        for i in (0..LINES).step_by(2 * h) {
            for j in i..i + h {
                let (a, b) = (x[j], x[j + h]);
                (x[j], x[j + h]) = (a + b, a - b);
            }
        }
        h *= 2;
    }
    for v in x {
        *v *= 0.25;
    }
}
