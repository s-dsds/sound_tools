//! Drive: gain into a shaper that morphs from soft clipping (tanh) to a wavefolder (sine), with
//! an optional offset for lopsided shaping (even harmonics), DC removed afterwards. The shaper
//! is antialiased to first order (it outputs the mean of the curve between consecutive inputs),
//! and the output is scaled so that a typical level comes out as loud as it went in.

use super::{Ctx, Slot};
use dsp_kit::filter::DcBlocker;

pub(super) const DRIVE: usize = 0;
pub(super) const FOLD: usize = 1;
pub(super) const BIAS: usize = 2;
pub(super) const MIX: usize = 3;

/// Input level that comes out as loud as it went in, whatever the drive: quieter parts come up,
/// louder ones are held down.
const REFERENCE: f64 = 0.25;
/// Offset at Bias 1, in the shaper's input units.
const MAX_BIAS: f64 = 1.0;
const DC_CUTOFF: f64 = 10.0;
/// Shaper inputs are clamped to this, far past where anything changes.
const MAX_INPUT: f64 = 1.0e4;
/// Below this step between inputs, the antialiased shaper falls back to the plain curve.
const MIN_STEP: f64 = 1e-6;

pub(super) struct Drive {
    /// Previous shaper input of each channel.
    last: [f64; 2],
    fresh: bool,
    dc: [DcBlocker; 2],
}

/// The curve, blended between soft clipping and folding.
#[derive(Clone, Copy)]
struct Shaper {
    fold: f64,
}

impl Shaper {
    #[inline]
    fn curve(self, u: f64) -> f64 {
        (1.0 - self.fold) * u.tanh() + self.fold * u.sin()
    }

    /// An antiderivative of [`Shaper::curve`].
    #[inline]
    fn integral(self, u: f64) -> f64 {
        let a = u.abs();
        let log_cosh = a + (-2.0 * a).exp().ln_1p() - std::f64::consts::LN_2;
        (1.0 - self.fold) * log_cosh + self.fold * (1.0 - u.cos())
    }
}

impl Drive {
    pub fn new(sample_rate: f64) -> Self {
        Self { last: [0.0; 2], fresh: true, dc: [DcBlocker::new(DC_CUTOFF, sample_rate); 2] }
    }

    pub fn reset(&mut self) {
        self.fresh = true;
        for dc in &mut self.dc {
            dc.reset();
        }
    }

    pub fn run(&mut self, l: &mut [f32], r: &mut [f32], slot: &mut Slot, ctx: &Ctx) -> Option<(f32, usize)> {
        let v = slot.values;
        let gain = 10f64.powf(f64::from(v[DRIVE]) / 20.0);
        let shaper = Shaper { fold: f64::from(v[FOLD]) };
        let bias = MAX_BIAS * f64::from(v[BIAS]);
        let offset = shaper.curve(bias);
        let makeup = REFERENCE / (gain * REFERENCE).tanh();
        if self.fresh {
            // As if coming from silence.
            self.last = [bias; 2];
            self.fresh = false;
        }
        let mut area = [shaper.integral(self.last[0]), shaper.integral(self.last[1])];
        let depth = v[MIX] * ctx.amount;
        for i in 0..l.len() {
            let e = slot.engage();
            let m = e * depth;
            for (c, x) in [&mut l[i], &mut r[i]].into_iter().enumerate() {
                let u = (gain * f64::from(*x) + bias).clamp(-MAX_INPUT, MAX_INPUT);
                let step = u - self.last[c];
                let here = shaper.integral(u);
                let shaped = if step.abs() > MIN_STEP {
                    (here - area[c]) / step
                } else {
                    shaper.curve(0.5 * (u + self.last[c]))
                };
                self.last[c] = u;
                area[c] = here;
                let y = self.dc[c].tick(((shaped - offset) * makeup) as f32);
                *x += m * (y - *x);
            }
        }
        for dc in &mut self.dc {
            dc.flush();
        }
        None
    }
}
