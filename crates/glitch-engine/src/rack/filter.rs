//! Filter: a resonant state-variable filter whose cutoff sweeps by a number of octaves over a
//! length in beats, once from the pad's start or (looped) over and over, locked to the song.
//! The band-pass is scaled by √Q, so a broadband sound keeps its loudness however narrow the
//! band (a unity-peak band-pass at high resonance lets almost nothing of a drum loop through).

use super::{Ctx, Slot};
use dsp_kit::filter::{Svf, SvfCoefs};
use repeater_engine::DIVISIONS;

pub(super) const MODE: usize = 0;
pub(super) const CUTOFF: usize = 1;
pub(super) const RESONANCE: usize = 2;
pub(super) const SWEEP: usize = 3;
pub(super) const TIME: usize = 4;
pub(super) const LOOP: usize = 5;
pub(super) const MIX: usize = 6;

const MIN_CUTOFF: f64 = 20.0;
/// Highest cutoff, as a fraction of the sample rate.
const MAX_CUTOFF: f64 = 0.45;
/// Q at Resonance 0, and how many times higher it is at Resonance 1.
const MIN_Q: f64 = 0.5;
const Q_RANGE: f64 = 50.0;

pub(super) struct Filter {
    svf: [Svf; 2],
}

impl Filter {
    pub fn new() -> Self {
        Self { svf: [Svf::default(); 2] }
    }

    pub fn reset(&mut self) {
        self.svf = [Svf::default(); 2];
    }

    pub fn run(&mut self, l: &mut [f32], r: &mut [f32], slot: &mut Slot, ctx: &Ctx) -> Option<(f32, usize)> {
        let v = slot.values;
        let sr = ctx.sample_rate;
        let mode = v[MODE] as usize;
        let q = MIN_Q * Q_RANGE.powf(f64::from(v[RESONANCE]));
        let cutoff = f64::from(v[CUTOFF]);
        let sweep = f64::from(v[SWEEP]);
        let time = DIVISIONS[v[TIME] as usize].1;
        let looped = v[LOOP] >= 0.5;
        let start = slot.start;
        let coefs_at = |i: usize| {
            let progress = if looped {
                super::fract(ctx.cycles(i, time, start))
            } else {
                ((ctx.beat(i) - start) / time).clamp(0.0, 1.0)
            };
            SvfCoefs::new((cutoff * (sweep * progress).exp2()).clamp(MIN_CUTOFF, MAX_CUTOFF * sr), q, sr)
        };
        let mut coefs = coefs_at(0);
        // `band` peaks at Q; this makes the peak √Q.
        let band_scale = (1.0 / q.sqrt()) as f32;
        let depth = v[MIX] * ctx.amount;
        for i in 0..l.len() {
            let e = slot.engage();
            if sweep != 0.0 {
                coefs = coefs_at(i);
            }
            let m = e * depth;
            for (x, svf) in [&mut l[i], &mut r[i]].into_iter().zip(&mut self.svf) {
                let o = svf.tick(&coefs, *x);
                let y = match mode {
                    0 => o.low,
                    1 => o.band * band_scale,
                    2 => o.high,
                    _ => o.notch(),
                };
                *x += m * (y - *x);
            }
        }
        for svf in &mut self.svf {
            svf.flush();
        }
        None
    }
}
