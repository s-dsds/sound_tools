//! Ring: multiplies the sound by a carrier. The carrier morphs from a sine to a near-square (a
//! sine through ever harder saturation, which aliases far less than a true square); Spread
//! offsets the right channel's carrier by up to half a cycle.

use super::{Ctx, Slot};
use std::f64::consts::TAU;

pub(super) const FREQ: usize = 0;
pub(super) const SHAPE: usize = 1;
pub(super) const DEPTH: usize = 2;
pub(super) const SPREAD: usize = 3;

/// Saturation of the carrier at Shape 1.
const MAX_SQUARENESS: f32 = 12.0;

pub(super) struct Ring {
    /// Carrier phase in cycles, 0..1.
    phase: f64,
}

impl Ring {
    pub fn new() -> Self {
        Self { phase: 0.0 }
    }

    pub fn reset(&mut self) {
        self.phase = 0.0;
    }

    pub fn run(&mut self, l: &mut [f32], r: &mut [f32], slot: &mut Slot, ctx: &Ctx) -> Option<(f32, usize)> {
        let v = slot.values;
        let step = f64::from(v[FREQ]) / ctx.sample_rate;
        let squareness = MAX_SQUARENESS * v[SHAPE];
        let norm = if squareness > 1e-3 { 1.0 / squareness.tanh() } else { 1.0 };
        let carrier = |phase: f64| {
            let s = (TAU * phase).sin() as f32;
            if squareness > 1e-3 {
                (squareness * s).tanh() * norm
            } else {
                s
            }
        };
        let offset = 0.5 * f64::from(v[SPREAD]);
        let depth = v[DEPTH] * ctx.amount;
        for (l, r) in l.iter_mut().zip(r.iter_mut()) {
            let e = slot.engage();
            let (cl, cr) = (carrier(self.phase), carrier(self.phase + offset));
            self.phase = super::fract(self.phase + step);
            let m = e * depth;
            *l += m * (*l * cl - *l);
            *r += m * (*r * cr - *r);
        }
        None
    }
}
