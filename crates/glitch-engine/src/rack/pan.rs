//! Pan: moves the sound to the left for one step and to the right for the next, on the beat
//! grid; Shape turns the hard flips into a sine sweep. Equal-power: the sound collapses towards
//! mono as it moves out, so a hard-panned side carries everything, 3 dB up.

use super::{slew, Ctx, Slot, EDGE_TIME};
use repeater_engine::DIVISIONS;
use std::f64::consts::{FRAC_PI_4, PI, SQRT_2};

pub(super) const RATE: usize = 0;
pub(super) const SHAPE: usize = 1;
pub(super) const DEPTH: usize = 2;

pub(super) struct Pan {
    /// Hard-flip position, -1 (left)..1 (right), with smoothed edges.
    flip: f32,
}

impl Pan {
    pub fn new() -> Self {
        Self { flip: 0.0 }
    }

    pub fn reset(&mut self) {
        self.flip = 0.0;
    }

    pub fn run(&mut self, l: &mut [f32], r: &mut [f32], slot: &mut Slot, ctx: &Ctx) -> Option<(f32, usize)> {
        let v = slot.values;
        let period = DIVISIONS[v[RATE] as usize].1;
        let shape = v[SHAPE];
        let depth = v[DEPTH] * ctx.amount;
        let edge = (2.0 / (EDGE_TIME * ctx.sample_rate)) as f32;
        for (i, (l, r)) in l.iter_mut().zip(r.iter_mut()).enumerate() {
            let e = slot.engage();
            // Steps since the origin: even ones on the left, odd ones on the right.
            let steps = ctx.cycles(i, period, slot.start);
            let side = if super::fract(0.5 * steps) < 0.5 { -1.0 } else { 1.0 };
            self.flip = slew(self.flip, side, edge);
            let sweep = -(PI * steps).sin() as f32;
            let p = ((1.0 - shape) * self.flip + shape * sweep) * e * depth;
            if p == 0.0 {
                continue;
            }
            let w = 0.5 * p.abs();
            let (ml, mr) = (*l + w * (*r - *l), *r + w * (*l - *r));
            let angle = (f64::from(p) + 1.0) * FRAC_PI_4;
            *l = ml * (SQRT_2 * angle.cos()) as f32;
            *r = mr * (SQRT_2 * angle.sin()) as f32;
        }
        None
    }
}
