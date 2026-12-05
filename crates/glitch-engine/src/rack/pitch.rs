//! Pitch: a delay-line pitch shifter. Two taps slide through a short delay line at the speed
//! that gives the new pitch; each jumps back when it reaches the end of its grain, while it is
//! faded out, and the two overlap by half a grain with complementary Hann fades. Feedback puts
//! the shifted sound back into the line, so each trip round shifts it again (dives and rises).

use super::{feed, Ctx, Slot};
use dsp_kit::delay::DelayLine;
use std::f64::consts::PI;

pub(super) const SHIFT: usize = 0;
pub(super) const GRAIN: usize = 1;
pub(super) const FEEDBACK: usize = 2;
pub(super) const MIX: usize = 3;

/// Longest grain.
const MAX_GRAIN_TIME: f64 = 0.2;
/// Shortest grain, in frames.
const MIN_GRAIN: f64 = 4.0;
/// Shortest tap delay, in frames.
const MIN_DELAY: f64 = 1.0;

pub(super) struct Pitch {
    lines: [DelayLine; 2],
    /// Position of the first tap through its grain, 0..1; the second is half a grain on.
    phase: f64,
    max_grain: f64,
}

impl Pitch {
    pub fn new(sample_rate: f64) -> Self {
        let max_grain = (MAX_GRAIN_TIME * sample_rate).ceil();
        let len = (max_grain + MIN_DELAY) as usize + 2;
        Self { lines: [DelayLine::new(len), DelayLine::new(len)], phase: 0.0, max_grain }
    }

    pub fn reset(&mut self) {
        for line in &mut self.lines {
            line.clear();
        }
        self.phase = 0.0;
    }

    pub fn run(&mut self, l: &mut [f32], r: &mut [f32], slot: &mut Slot, ctx: &Ctx) -> Option<(f32, usize)> {
        let v = slot.values;
        let ratio = (f64::from(v[SHIFT]) / 12.0).exp2();
        let grain = (f64::from(v[GRAIN]) * 1e-3 * ctx.sample_rate).clamp(MIN_GRAIN, self.max_grain);
        // The taps' delay grows by 1 - ratio frames per frame, so they read at `ratio`.
        let step = (1.0 - ratio) / grain;
        let feedback = v[FEEDBACK];
        let depth = v[MIX] * ctx.amount;
        for (l, r) in l.iter_mut().zip(r.iter_mut()) {
            let e = slot.engage();
            self.phase = super::fract(self.phase + step);
            let other = super::fract(self.phase + 0.5);
            let (d1, d2) = (MIN_DELAY + self.phase * grain, MIN_DELAY + other * grain);
            // sin² and cos² of the same angle: the fades always sum to one.
            let s = (PI * self.phase).sin();
            let w = (s * s) as f32;
            let m = e * depth;
            for (x, line) in [l, r].into_iter().zip(&mut self.lines) {
                let y = w * line.read_cubic(d1) + (1.0 - w) * line.read_cubic(d2);
                line.push(feed(*x + feedback * y));
                *x += m * (y - *x);
            }
        }
        None
    }
}
