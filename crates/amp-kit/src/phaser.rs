//! Phasers: a sound added to itself after some allpasses, so that notches appear and wander.
//!
//! Two voicings. The four-stage pedal of seventies funk: two notches, a broad hump between them, the lamp
//! or transistor that sweeps it lingers at the bottom. And the slow twin of the dub studios: two phasers
//! of six stages, one after the other, whose sweeps run against each other, wide and deep.

use crate::grid::{Glide, Ramp, Steps, GRID};
use crate::{PhaserSettings, PhaserVoice};
use bass_fx::parts::{clamp, guard, out, peak_of, unit, warp, Pair, Tail};
use std::f64::consts::TAU;

const STAGES: [usize; 2] = [4, 6];
const MOST: usize = 6;
/// Octaves of the sweep to each side at full depth.
const SWING: [f64; 2] = [1.7, 2.1];
/// How the stages of one phaser lie around its middle, as in circuits whose capacitors differ.
const SPREAD: [[f64; MOST]; 2] = [[1.0, 1.0, 1.0, 1.0, 1.0, 1.0], [0.55, 0.75, 0.95, 1.1, 1.35, 1.7]];
/// Seconds one voice takes to fade out, and the next one to fade in.
const FADE: f64 = 0.006;

/// A chain of allpasses, and the way back from its end to its start, without a delay.
#[derive(Clone, Copy, Default)]
struct Chain {
    s: [Pair; MOST],
}

impl Chain {
    /// `g`: the middle of the sweep as a [`warp`], left and right.
    #[inline(always)]
    fn tick(&mut self, x: Pair, g: Pair, spread: &[f64], feedback: f64) -> Pair {
        // Each stage gives a x + b, with b out of its memory; so does the whole chain.
        let mut c = [Pair::ZERO; MOST];
        let (mut a, mut b) = (Pair::of(1.0), Pair::ZERO);
        for ((c, s), spread) in c.iter_mut().zip(&self.s).zip(spread) {
            let g = g * *spread;
            *c = Pair::of(1.0) / (g + 1.0);
            let own = Pair::of(1.0) - *c * 2.0;
            a = a * own;
            b = b * own + *s * *c * 2.0;
        }
        let into = (x + b * feedback) / (Pair::of(1.0) - a * feedback);
        let mut v = into;
        for ((s, c), _) in self.s.iter_mut().zip(&c).zip(spread) {
            // The low-pass inside a stage: what is not of it comes out turned over.
            let low = v + (*s - v) * *c;
            *s = low * 2.0 - *s;
            v = low * 2.0 - v;
        }
        v
    }
}

/// Phaser, stereo, in place.
pub struct Phaser {
    target: PhaserSettings,
    playing: PhaserVoice,
    clock: usize,
    /// Middle of the sweep (logarithm), depth, feedback, width, and what is heard of dry and wet.
    knobs: Glide<6>,
    /// 1, except around a change of voice.
    present: [f64; 2],
    turn: f64,
    /// Sweeps of both phasers at the start and the end of the step, left and right.
    at: [[[f64; 2]; 2]; 2],
    chains: [Chain; 2],
    fresh: bool,
    sr: f64,
    tail: Tail,
}

/// The sweep, -1..=1, for a place in its turn: it hangs around the bottom and hurries over the top, as a
/// lamp behind a light-sensitive resistor makes it.
fn sweep(turn: f64) -> f64 {
    let s = 0.5 + 0.5 * (TAU * turn).sin();
    2.0 * s.powf(1.35) - 1.0
}

impl Phaser {
    pub fn new(sample_rate: f64) -> Self {
        let sr = sample_rate.max(8000.0);
        Self {
            target: PhaserSettings::default(),
            playing: PhaserVoice::FourStage,
            clock: 0,
            knobs: Glide::new(0.02, sr),
            present: [1.0; 2],
            turn: 0.0,
            at: [[[0.1; 2]; 2]; 2],
            chains: [Chain::default(); 2],
            fresh: true,
            sr,
            tail: Tail::new(),
        }
    }

    pub fn set(&mut self, settings: &PhaserSettings) {
        self.target = *settings;
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        self.steps(l, r);
    }

    pub fn reset(&mut self) {
        self.knobs.reset();
        self.chains = [Chain::default(); 2];
        (self.clock, self.turn, self.fresh, self.present) = (0, 0.0, true, [1.0; 2]);
        self.tail = Tail::new();
    }

    pub fn idle(&self) -> bool {
        self.tail.over((0.1 * self.sr) as usize)
    }
}

impl Steps for Phaser {
    fn clock(&mut self) -> &mut usize {
        &mut self.clock
    }

    fn steer(&mut self) {
        let s = &self.target;
        let fresh = std::mem::take(&mut self.fresh);
        if fresh || self.present[1] == 0.0 && self.playing != s.voice {
            self.playing = s.voice;
            self.chains = [Chain::default(); 2];
        }
        self.present[0] = self.present[1];
        let step = GRID as f64 / (FADE * self.sr);
        self.present[1] =
            if self.playing == s.voice { (self.present[1] + step).min(1.0) } else { (self.present[1] - step).max(0.0) };

        let mix = unit(s.mix);
        // In the middle both are alike and the notches go all the way down.
        let wet = mix / (mix * mix + (1.0 - mix) * (1.0 - mix)).sqrt().max(0.75);
        let dry = (1.0 - mix) / (mix * mix + (1.0 - mix) * (1.0 - mix)).sqrt().max(0.75);
        self.knobs.step(&[clamp(s.center, 100.0, 4000.0).ln(), unit(s.depth), 0.86 * unit(s.feedback), unit(s.width), dry, wet]);
        let [center, depth, _, width, ..] = self.knobs.now;
        self.turn = (self.turn + clamp(s.rate, 0.02, 10.0) * GRID as f64 / self.sr).fract();
        let voice = self.playing as usize;
        let hz = |turn: f64| {
            let hz = (center + SWING[voice] * depth * sweep(turn) * std::f64::consts::LN_2).exp();
            warp(hz.min(0.2 * self.sr), self.sr)
        };
        let side = 0.25 * width;
        let now = match self.playing {
            PhaserVoice::FourStage => [[hz(self.turn), hz(self.turn + side)]; 2],
            // The second one sweeps against the first.
            PhaserVoice::DeepTwin => [[hz(self.turn), hz(self.turn + side)], [hz(self.turn + 0.5), hz(self.turn + 0.5 + side)]],
        };
        self.at = [if fresh { now } else { self.at[1] }, now];
        self.chains.iter_mut().flat_map(|c| &mut c.s).for_each(Pair::flush);
    }

    fn piece(&mut self, at: usize, l: &mut [f32], r: &mut [f32]) {
        let input = peak_of(l, r);
        let voice = self.playing as usize;
        let spread = &SPREAD[voice][..STAGES[voice]];
        let [was, now] = &self.at;
        let g: [[Ramp; 2]; 2] = std::array::from_fn(|c| std::array::from_fn(|s| Ramp::new(was[c][s], now[c][s], at)));
        let [feedback, dry, wet] = [2, 4, 5].map(|i| self.knobs.line(i, at));
        let present = Ramp::new(self.present[0], self.present[1], at);
        let deep = self.playing == PhaserVoice::DeepTwin;
        for (i, (l, r)) in l.iter_mut().zip(r.iter_mut()).enumerate() {
            let x = Pair::new(guard(*l), guard(*r));
            let feedback = feedback.at(i);
            let g = |c: usize| Pair([g[c][0].at(i), g[c][1].at(i)]);
            let (dry, wet) = (dry.at(i), wet.at(i));
            let mut y = x * dry + self.chains[0].tick(x, g(0), spread, feedback) * wet;
            if deep {
                y = y * dry + self.chains[1].tick(y, g(1), spread, feedback) * wet;
            }
            let y = x + (y - x) * present.at(i);
            (*l, *r) = (out(y.0[0]), out(y.0[1]));
        }
        self.tail.feed(input.max(peak_of(l, r)), l.len());
    }
}
