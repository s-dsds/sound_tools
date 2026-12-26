//! One channel of a desk of the seventies: a transformer, a few transistors, three knobs of tone.
//!
//! ```text
//! in ─ transformer ─ transistors ─ low cut ─ low ─ mid ─ high ─ what the desk itself sounds like ─ out
//! ```
//!
//! Two desks. The British one is forward: thick around 250 Hz and present around 1.5 kHz, and its
//! transformers round off loud lows. The Jamaican one was built at home from what there was: narrow at the
//! top, heavy at the bottom, and its transistors hand over from one to the other with a small gap, so it
//! is a little rough even when it is quiet.

use crate::grid::{Glide, Steps, GRID};
use crate::mono::rate;
use crate::section::{in_row, Coefs, Section};
use crate::ConsoleSettings;
use bass_fx::parts::{clamp, db, guard, out, peak_of, unit, Half, Pair, Tail};
use std::f64::consts::TAU;

/// What a desk sounds like with its knobs at rest.
struct Voice {
    /// How much its transistors lean to one side, and the gap where they hand over.
    lean: f64,
    gap: f64,
    /// How early the transformer is full of lows.
    iron: f64,
    /// Bottom shelf (Hz, dB), body (Hz, Q, dB), presence (Hz, Q, dB), and where it ends (Hz).
    bottom: [f64; 2],
    body: [f64; 3],
    front: [f64; 3],
    end: f64,
    /// Corners of the Low and High knobs, and sharpness of Mid.
    knobs: [f64; 3],
}

const VOICES: [Voice; 2] = [
    Voice {
        lean: 0.18,
        gap: 0.0,
        iron: 1.3,
        bottom: [60.0, 0.8],
        body: [260.0, 0.6, 1.4],
        front: [1500.0, 0.55, 2.0],
        end: 19_000.0,
        knobs: [100.0, 7000.0, 0.8],
    },
    Voice {
        lean: 0.42,
        gap: 0.11,
        iron: 2.4,
        bottom: [105.0, 3.2],
        body: [420.0, 0.7, -1.6],
        front: [2200.0, 0.8, 1.2],
        end: 7200.0,
        knobs: [80.0, 4500.0, 1.1],
    },
];

const FILTERS: usize = 8;
/// Level (peak) for which Drive keeps the loudness.
const USUAL: f64 = 0.28;

/// Channel strip, stereo, in place.
pub struct Console {
    sr: f64,
    target: ConsoleSettings,
    clock: usize,
    /// Gains in and out, once everything has settled.
    goal: [f64; 2],
    /// Everything filters and curves are made of.
    make: Glide<21>,
    /// Gain in and out, lean, gap, and how full the iron is.
    knobs: Glide<5>,
    up: Half<4>,
    down: Half<4>,
    lows: Pair,
    dc: Pair,
    filters: [Section; FILTERS],
    c: [Coefs; FILTERS],
    tail: Tail,
}

/// A transistor stage: a wide shoulder, a lean, a gap in the middle. 1 at most.
#[inline(always)]
fn stage(x: Pair, lean: f64, gap: f64) -> Pair {
    let q = x * x;
    let t = x + q / (q + 1.0).map(f64::sqrt) * lean;
    let y = t / (t * t + 1.0).map(f64::sqrt);
    y - y * gap / (y.map(f64::abs) * 14.0 + 1.0)
}

/// Gain that brings a sine of the usual level back to its loudness.
fn makeup(gain: f64, lean: f64, gap: f64) -> f64 {
    const STEPS: usize = 16;
    let (mut before, mut sum, mut after) = (0.0, 0.0, 0.0);
    for i in 0..STEPS {
        let x = USUAL * (TAU * (i as f64 + 0.5) / STEPS as f64).sin();
        let y = stage(Pair::of(gain * x), lean, gap).0[0];
        (before, sum, after) = (before + x * x, sum + y, after + y * y);
    }
    (before / (after - sum * sum / STEPS as f64)).sqrt()
}

impl Console {
    pub fn new(sample_rate: f64) -> Self {
        let sr = sample_rate.max(8000.0);
        let half = Half::new(0.075);
        Self {
            sr,
            target: ConsoleSettings::default(),
            clock: 0,
            goal: [1.0; 2],
            make: Glide::new(0.015, sr),
            knobs: Glide::new(0.006, sr),
            up: half.clone(),
            down: half,
            lows: Pair::ZERO,
            dc: Pair::ZERO,
            filters: [Section::default(); FILTERS],
            c: [Coefs::FLAT; FILTERS],
            tail: Tail::new(),
        }
    }

    pub fn set(&mut self, settings: &ConsoleSettings) {
        self.target = *settings;
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        self.steps(l, r);
    }

    pub fn reset(&mut self) {
        self.make.reset();
        self.knobs.reset();
        self.up.reset();
        self.down.reset();
        (self.lows, self.dc) = (Pair::ZERO, Pair::ZERO);
        self.filters = [Section::default(); FILTERS];
        self.clock = 0;
        self.tail = Tail::new();
    }

    pub fn idle(&self) -> bool {
        self.tail.over((0.08 * self.sr) as usize)
    }
}

impl Steps for Console {
    fn clock(&mut self) -> &mut usize {
        &mut self.clock
    }

    fn steer(&mut self) {
        let s = &self.target;
        let v = &VOICES[s.voice as usize];
        let to = [
            clamp(s.lowcut, 20.0, 600.0).ln(),
            clamp(s.low, -15.0, 15.0),
            clamp(s.mid_hz, 200.0, 6000.0).ln(),
            clamp(s.mid, -15.0, 15.0),
            clamp(s.high, -15.0, 15.0),
            unit(s.drive),
            clamp(s.level, -24.0, 24.0),
            v.lean,
            v.gap,
            v.iron,
            v.bottom[0].ln(),
            v.bottom[1],
            v.body[0].ln(),
            v.body[2],
            v.front[0].ln(),
            v.front[2],
            v.end.ln(),
            v.knobs[0].ln(),
            v.knobs[1].ln(),
            v.knobs[2],
            v.body[1],
        ];
        if self.make.step(&to) {
            let sr = self.sr;
            let [cut, low, mid_hz, mid, high, drive, level, lean, gap, _, own @ ..] = self.make.now;
            let [bottom, b, body, bd, front, f, end, lk, hk, mk, q] = own;
            self.c = [
                Coefs::high(cut.exp(), 0.71, sr),
                Coefs::low_shelf(lk.exp(), low, sr),
                // Sharper the further it is turned, as those circuits are.
                Coefs::bell([mid_hz.exp(); 2], mk, [mid; 2], sr),
                Coefs::high_shelf(hk.exp(), [high; 2], sr),
                Coefs::low_shelf(bottom.exp(), b, sr),
                Coefs::bell([body.exp(); 2], q, [bd; 2], sr),
                Coefs::bell([front.exp(); 2], 0.6, [f; 2], sr),
                Coefs::low([end.exp(); 2], 0.68, sr),
            ];
            let gain = 0.3 * 24.0f64.powf(drive);
            self.goal = [gain, makeup(gain, lean, gap) * db(level)];
        }
        let [lean, gap, iron] = [self.make.now[7], self.make.now[8], self.make.now[9]];
        self.knobs.step(&[self.goal[0], self.goal[1], lean, gap, iron]);
        self.up.flush();
        self.down.flush();
        self.lows.flush();
        self.dc.flush();
        self.filters.iter_mut().for_each(Section::flush);
    }

    fn piece(&mut self, at: usize, l: &mut [f32], r: &mut [f32]) {
        let input = peak_of(l, r);
        let [gain, back, lean, gap, iron] = std::array::from_fn(|i| self.knobs.line(i, at));
        let (low, dc) = (rate(1.0 / (TAU * 140.0), self.sr), rate(1.0 / (TAU * 8.0), self.sr));
        let mut frames = [Pair::ZERO; GRID];
        let frames = &mut frames[..l.len()];
        for (i, (to, (l, r))) in frames.iter_mut().zip(l.iter().zip(r.iter())).enumerate() {
            let x = Pair::new(guard(*l), guard(*r)) * gain.at(i);
            // The iron is full of lows long before anything else is loud.
            self.lows += (x - self.lows) * low;
            let much = iron.at(i);
            let lows = self.lows * much;
            let x = x - self.lows + lows / (lows * lows + 1.0).map(f64::sqrt) * (1.0 / much);
            let (lean, gap) = (lean.at(i), gap.at(i));
            let two = self.up.up(x).map(|x| stage(x, lean, gap));
            let y = self.down.down(two) * back.at(i);
            self.dc += (y - self.dc) * dc;
            *to = y - self.dc;
        }
        in_row(&mut self.filters, &self.c, frames);
        for (y, (l, r)) in frames.iter().zip(l.iter_mut().zip(r.iter_mut())) {
            (*l, *r) = (out(y.0[0]), out(y.0[1]));
        }
        self.tail.feed(input.max(peak_of(l, r)), l.len());
    }
}
