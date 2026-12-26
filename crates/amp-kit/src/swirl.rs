//! Two copies of a sound that drift apart and together again.
//!
//! *Two Tapes*: flanging as it was found, two machines playing the same tape, with a thumb on the reel of
//! one of them. The copy that moves passes the one that stands still, and in that moment the comb sweeps
//! up out of hearing and comes back down on the other side. For that the one that stands has to be a
//! little late itself, by 2.6 ms.
//!
//! *Chorus*: the bucket-brigade box on every British record of the eighties. Two short copies a side, dark
//! and without lows, that sway against each other, so that the pitch as a whole stays where it is.

use crate::grid::{Glide, Ramp, Steps, GRID};
use crate::mono::rate;
use crate::{SwirlSettings, SwirlVoice};
use bass_fx::parts::{clamp, guard, out, peak_of, soft2, unit, Line, Pair, Tail};
use std::f64::consts::TAU;

/// Seconds the standing tape is late, and how far the other one gets away from it.
const STANDS: f64 = 0.0026;
const AWAY: f64 = 0.0024;
/// Seconds of the two copies of the chorus, and how far they sway.
const COPIES: [f64; 2] = [0.0061, 0.0094];
const SWAY: f64 = 0.0021;
/// Seconds one voice takes to fade out, and the next one to fade in.
const FADE: f64 = 0.006;

/// Flanger and chorus, stereo, in place.
pub struct Swirl {
    sr: f64,
    target: SwirlSettings,
    playing: SwirlVoice,
    clock: usize,
    fresh: bool,
    /// Depth, feedback, width, and what is heard of dry and wet.
    knobs: Glide<5>,
    present: [f64; 2],
    turn: f64,
    /// Delays in frames, left and right, of both copies, at the start and the end of the step.
    at: [[[f64; 2]; 2]; 2],
    line: Line,
    back: Pair,
    dark: [Pair; 2],
    lows: Pair,
    tail: Tail,
}

impl Swirl {
    pub fn new(sample_rate: f64) -> Self {
        let sr = sample_rate.max(8000.0);
        Self {
            sr,
            target: SwirlSettings::default(),
            playing: SwirlVoice::TwoTapes,
            clock: 0,
            fresh: true,
            knobs: Glide::new(0.02, sr),
            present: [1.0; 2],
            turn: 0.0,
            at: [[[2.0; 2]; 2]; 2],
            line: Line::new((0.015 * sr) as usize),
            back: Pair::ZERO,
            dark: [Pair::ZERO; 2],
            lows: Pair::ZERO,
            tail: Tail::new(),
        }
    }

    pub fn set(&mut self, settings: &SwirlSettings) {
        self.target = *settings;
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        self.steps(l, r);
    }

    pub fn reset(&mut self) {
        self.knobs.reset();
        self.line.clear();
        (self.back, self.dark, self.lows) = (Pair::ZERO, [Pair::ZERO; 2], Pair::ZERO);
        (self.clock, self.turn, self.fresh, self.present) = (0, 0.0, true, [1.0; 2]);
        self.tail = Tail::new();
    }

    pub fn idle(&self) -> bool {
        self.tail.over((0.08 * self.sr) as usize)
    }
}

impl Steps for Swirl {
    fn clock(&mut self) -> &mut usize {
        &mut self.clock
    }

    fn steer(&mut self) {
        let s = &self.target;
        let mut fresh = std::mem::take(&mut self.fresh);
        if fresh || self.present[1] == 0.0 && self.playing != s.voice {
            self.playing = s.voice;
            fresh = true;
        }
        self.present[0] = self.present[1];
        let step = GRID as f64 / (FADE * self.sr);
        self.present[1] =
            if self.playing == s.voice { (self.present[1] + step).min(1.0) } else { (self.present[1] - step).max(0.0) };
        let mix = unit(s.mix);
        let size = (mix * mix + (1.0 - mix) * (1.0 - mix)).sqrt().max(0.75);
        self.knobs.step(&[unit(s.depth), 0.9 * unit(s.feedback), unit(s.width), (1.0 - mix) / size, mix / size]);
        let [depth, _, width, ..] = self.knobs.now;
        self.turn = (self.turn + clamp(s.rate, 0.02, 8.0) * GRID as f64 / self.sr).fract();
        let sine = |turn: f64| (TAU * turn).sin();
        let now = match self.playing {
            SwirlVoice::TwoTapes => {
                // It lingers where the two meet: that is where the thumb feels its way.
                let away = |turn: f64| {
                    let s = sine(turn);
                    (STANDS + AWAY * depth * s * (0.25 + 0.75 * s.abs())) * self.sr
                };
                [[away(self.turn), away(self.turn + 0.2 * width)], [STANDS * self.sr; 2]]
            }
            SwirlVoice::Chorus => {
                let sway = |copy: usize, turn: f64| {
                    // Nearly a triangle, so that the pitch stands still between two turns.
                    let s = sine(turn);
                    (COPIES[copy] + SWAY * depth * s * (1.2 - 0.2 * s * s)) * self.sr
                };
                let side = 0.5 * width;
                let t = self.turn;
                [[sway(0, t), sway(0, t + side)], [sway(1, t + 0.5), sway(1, t + 0.5 + side)]]
            }
        };
        self.at = [if fresh { now } else { self.at[1] }, now];
        self.dark.iter_mut().for_each(Pair::flush);
        self.lows.flush();
        self.back.flush();
    }

    fn piece(&mut self, at: usize, l: &mut [f32], r: &mut [f32]) {
        let mut peak = peak_of(l, r);
        let [was, now] = &self.at;
        let d: [[Ramp; 2]; 2] = std::array::from_fn(|c| std::array::from_fn(|s| Ramp::new(was[c][s], now[c][s], at)));
        let [feedback, dry, wet] = [1, 3, 4].map(|i| self.knobs.line(i, at));
        let present = Ramp::new(self.present[0], self.present[1], at);
        let chorus = self.playing == SwirlVoice::Chorus;
        let (dark, low) = (rate(1.0 / (TAU * 9000.0), self.sr), rate(1.0 / (TAU * 160.0), self.sr));
        for (i, (l, r)) in l.iter_mut().zip(r.iter_mut()).enumerate() {
            let x = Pair::new(guard(*l), guard(*r));
            let present = present.at(i);
            let into = soft2(x + self.back * (feedback.at(i) * present), 2.0, 0.5);
            self.line.push(into);
            let copy = |c: usize| self.line.read_apart(d[c][0].at(i), d[c][1].at(i));
            let (first, second) = (copy(0), copy(1));
            let y = if chorus {
                let mut v = (first + second) * 0.75;
                for s in &mut self.dark {
                    *s += (v - *s) * dark;
                    v = *s;
                }
                self.back = v;
                self.lows += (v - self.lows) * low;
                // The lows of the dry sound stay alone, or a bass would swim.
                x * (0.5 + 0.5 * dry.at(i)) + (v - self.lows) * wet.at(i)
            } else {
                self.back = first;
                second * dry.at(i) + first * wet.at(i)
            };
            let y = x + (y - x) * present;
            (*l, *r) = (out(y.0[0]), out(y.0[1]));
            peak = peak.max(into.0[0].abs()).max(into.0[1].abs());
        }
        self.tail.feed(peak.max(peak_of(l, r)), l.len());
    }
}
