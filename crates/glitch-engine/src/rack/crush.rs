//! Crush: sample-and-hold (a lower sample rate, aliasing included) and bit reduction. Hold
//! lengths are counted at 48 kHz, so a setting sounds the same at any sample rate; jitter makes
//! each hold randomly longer or shorter, by up to an octave either way.

use super::{Ctx, Slot};

pub(super) const BITS: usize = 0;
pub(super) const RATE: usize = 1;
pub(super) const JITTER: usize = 2;
pub(super) const MIX: usize = 3;

const REFERENCE_RATE: f64 = 48_000.0;
/// Start of the jitter's random sequence, so the same performance crushes the same way.
const SEED: u32 = 0x2545_F491;

pub(super) struct Crush {
    held: [f32; 2],
    /// Through the current hold, 0..1; a new sample is taken at 1.
    phase: f64,
    /// Phase per frame for the current hold.
    step: f64,
    rng: u32,
}

impl Crush {
    pub fn new() -> Self {
        Self { held: [0.0; 2], phase: 1.0, step: 1.0, rng: SEED }
    }

    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// 0..1, xorshift.
    fn random(&mut self) -> f64 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        f64::from(self.rng) / f64::from(u32::MAX)
    }

    pub fn run(&mut self, l: &mut [f32], r: &mut [f32], slot: &mut Slot, ctx: &Ctx) -> Option<(f32, usize)> {
        let v = slot.values;
        // Mid-tread steps of 2 / 2^bits: silence stays silent.
        let quantum = (1.0 - v[BITS]).exp2();
        let hold = f64::from(v[RATE]) * ctx.sample_rate / REFERENCE_RATE;
        let jitter = f64::from(v[JITTER]);
        let depth = v[MIX] * ctx.amount;
        for (l, r) in l.iter_mut().zip(r.iter_mut()) {
            let e = slot.engage();
            if self.phase >= 1.0 {
                self.phase -= 1.0;
                if self.phase >= 1.0 {
                    self.phase = 0.0;
                }
                self.held = [(*l / quantum).round() * quantum, (*r / quantum).round() * quantum];
                let octaves = if jitter > 0.0 { jitter * (2.0 * self.random() - 1.0) } else { 0.0 };
                self.step = 1.0 / (hold * octaves.exp2());
            }
            self.phase += self.step;
            let m = e * depth;
            *l += m * (self.held[0] - *l);
            *r += m * (self.held[1] - *r);
        }
        None
    }
}
