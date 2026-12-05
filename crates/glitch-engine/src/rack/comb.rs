//! Comb: a feedback comb tuned to a note, a resonator. It is fed only while its pad acts and
//! rings on after release. A one-pole low-pass in the loop damps the ringing (its delay is taken
//! off the loop so the note stays in tune), and a sine can sweep the delay: with high notes,
//! that is a flanger.

use super::{feed, Ctx, Slot};
use dsp_kit::delay::DelayLine;
use dsp_kit::filter::{one_pole_coef, OnePole};
use dsp_kit::smooth::coef;
use repeater_engine::DIVISIONS;
use std::f64::consts::TAU;

pub(super) const NOTE: usize = 0;
pub(super) const FEEDBACK: usize = 1;
pub(super) const DAMP: usize = 2;
pub(super) const WOBBLE: usize = 3;
pub(super) const WOBBLE_RATE: usize = 4;
pub(super) const MIX: usize = 5;

/// Lowest note, as a MIDI key.
const LOWEST_KEY: f64 = 24.0;
/// Most the wobble moves the delay, as a fraction of it.
const MAX_WOBBLE: f64 = 0.5;
/// Loop low-pass cutoff at Damp 0, and how many octaves lower it is at Damp 1.
const DAMP_TOP: f64 = 20_000.0;
const DAMP_OCTAVES: f64 = 6.0;
/// Time constant of the delay sliding to a new note.
const GLIDE_TIME: f64 = 0.01;
/// Shortest loop delay, in frames.
const MIN_DELAY: f64 = 2.0;

pub(super) struct Comb {
    lines: [DelayLine; 2],
    damp: [OnePole; 2],
    /// Loop delay in frames before the wobble, gliding to the note's.
    delay: f64,
    fresh: bool,
}

impl Comb {
    pub fn new(sample_rate: f64) -> Self {
        let longest = (sample_rate / key_hz(LOWEST_KEY) * (1.0 + MAX_WOBBLE)).ceil() as usize + 4;
        Self {
            lines: [DelayLine::new(longest), DelayLine::new(longest)],
            damp: [OnePole::default(); 2],
            delay: 0.0,
            fresh: true,
        }
    }

    pub fn reset(&mut self) {
        for line in &mut self.lines {
            line.clear();
        }
        self.damp = [OnePole::default(); 2];
        self.fresh = true;
    }

    /// Returns the loudest the comb rang and the longest delay it used, in frames.
    pub fn run(&mut self, l: &mut [f32], r: &mut [f32], slot: &mut Slot, ctx: &Ctx) -> Option<(f32, usize)> {
        let v = slot.values;
        let sr = ctx.sample_rate;
        let feedback = v[FEEDBACK];
        let freq = key_hz(f64::from(v[NOTE]));
        // Negative feedback resonates an octave down, on odd harmonics: half the delay keeps the
        // note.
        let period = sr / freq * if feedback < 0.0 { 0.5 } else { 1.0 };
        let cutoff = (DAMP_TOP * (-DAMP_OCTAVES * f64::from(v[DAMP])).exp2()).min(0.45 * sr);
        let a = one_pole_coef(cutoff, sr);
        let target = (period - phase_delay(a, TAU * freq / sr)).max(MIN_DELAY);
        if self.fresh {
            self.delay = target;
            self.fresh = false;
        }
        let glide = coef(GLIDE_TIME, sr);
        // White noise comes out about as loud as it went in.
        let gain = (1.0 - feedback * feedback).sqrt();
        let wobble = MAX_WOBBLE * f64::from(v[WOBBLE]);
        let rate = DIVISIONS[v[WOBBLE_RATE] as usize].1;
        let depth = v[MIX] * ctx.amount;
        let max = self.lines[0].max_delay() as f64;
        let mut peak = 0.0f32;
        let mut longest = 0.0f64;
        for i in 0..l.len() {
            let e = slot.engage();
            self.delay += (target - self.delay) * glide;
            let d = if wobble > 0.0 {
                self.delay * (1.0 + wobble * (TAU * ctx.cycles(i, rate, slot.start)).sin())
            } else {
                self.delay
            };
            let d = d.clamp(MIN_DELAY, max);
            longest = longest.max(d);
            let input = e * gain;
            for (x, (line, lp)) in [&mut l[i], &mut r[i]].into_iter().zip(self.lines.iter_mut().zip(&mut self.damp)) {
                let y = input * *x + feedback * lp.low(a, line.read_cubic(d));
                line.push(feed(y));
                peak = peak.max(y.abs());
                // While acting: a crossfade to the comb. After release: the input plus the tail.
                *x += depth * (y - e * *x);
            }
        }
        for lp in &mut self.damp {
            lp.flush();
        }
        Some((peak, longest.ceil() as usize))
    }
}

fn key_hz(key: f64) -> f64 {
    440.0 * ((key - 69.0) / 12.0).exp2()
}

/// Delay in frames of a one-pole low-pass with coefficient `a` at `w` radians per frame.
fn phase_delay(a: f32, w: f64) -> f64 {
    let b = 1.0 - f64::from(a);
    (b * w.sin()).atan2(1.0 - b * w.cos()) / w
}
