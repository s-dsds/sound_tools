//! Gate: opens for the first part of each step and closes for the rest, on the beat grid. Shape
//! turns the square steps into plucks that die away from the start of each step.

use super::{slew, Ctx, Slot, EDGE_TIME};
use repeater_engine::DIVISIONS;

pub(super) const RATE: usize = 0;
pub(super) const DUTY: usize = 1;
pub(super) const SHAPE: usize = 2;
pub(super) const DEPTH: usize = 3;

/// How fast a plucked step dies away: e^-5 (-43 dB) down by the end of the open part.
const PLUCK: f64 = 5.0;

pub(super) struct Gate {
    /// Opening of the gate, with smoothed edges.
    open: f32,
}

impl Gate {
    pub fn new() -> Self {
        Self { open: 1.0 }
    }

    pub fn reset(&mut self) {
        self.open = 1.0;
    }

    pub fn run(&mut self, l: &mut [f32], r: &mut [f32], slot: &mut Slot, ctx: &Ctx) -> Option<(f32, usize)> {
        let v = slot.values;
        let period = DIVISIONS[v[RATE] as usize].1;
        let duty = f64::from(v[DUTY]);
        let shape = f64::from(v[SHAPE]);
        let depth = v[DEPTH] * ctx.amount;
        let edge = (1.0 / (EDGE_TIME * ctx.sample_rate)) as f32;
        for (i, (l, r)) in l.iter_mut().zip(r.iter_mut()).enumerate() {
            let e = slot.engage();
            let phase = super::fract(ctx.cycles(i, period, slot.start));
            let target = if phase < duty { (1.0 - shape) + shape * (-PLUCK * phase / duty).exp() } else { 0.0 };
            self.open = slew(self.open, target as f32, edge);
            let g = 1.0 - e * depth * (1.0 - self.open);
            *l *= g;
            *r *= g;
        }
        None
    }
}
