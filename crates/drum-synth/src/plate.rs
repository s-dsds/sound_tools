//! A cymbal's modes: a dense field of inharmonic partials at pseudo-random frequencies.
//!
//! A thin plate has about as many modes in every hertz, so per octave their number doubles as
//! the frequency doubles: a cymbal is sparse and tonal at the bottom and a thicket at the top.
//! The field here draws its frequencies from a seed (the same seed, the same cymbal) with a
//! density that rises with frequency, spreads them evenly so none clump, gives each a random
//! level and sign, and lets the higher ones die faster.

use crate::dsp::{Modes, Rng};

/// How a field of modes is laid out.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Field {
    pub count: usize,
    /// Lowest and highest mode, Hz.
    pub low: f64,
    pub high: f64,
    /// Density: 1 = as many modes per hertz everywhere (a flat plate), towards 0 = as many per
    /// octave.
    pub density: f64,
    /// T60 of a mode at `t60_hz`; others ring for `t60 * (t60_hz / f)^t60_slope`, capped.
    pub t60: f64,
    pub t60_hz: f64,
    pub t60_slope: f64,
    pub t60_max: f64,
}

/// A mode of a field as it is laid out, before levels are chosen.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Partial {
    pub hz: f64,
    pub t60: f64,
    /// Random level around 1 (Rayleigh-like) and a random sign.
    pub level: f32,
    /// A second, independent random level, for the feed input.
    pub feed_level: f32,
}

/// Lays out the field. The same `rng` state gives the same cymbal.
pub(crate) fn partials<'a>(field: &Field, rng: &'a mut Rng) -> impl Iterator<Item = Partial> + 'a {
    let f = *field;
    let p = f.density.clamp(0.05, 1.0);
    let (lo, hi) = (f.low.powf(p), f.high.powf(p));
    (0..f.count).map(move |k| {
        let u = (k as f64 + f64::from(rng.unit())) / f.count as f64;
        let hz = (lo + u * (hi - lo)).powf(1.0 / p);
        let spread = 0.75 + 0.5 * f64::from(rng.unit());
        let t60 = (f.t60 * (f.t60_hz / hz).powf(f.t60_slope) * spread).min(f.t60_max);
        let sign = if rng.next() & 1 == 0 { 1.0 } else { -1.0 };
        Partial { hz, t60, level: sign * rayleigh(rng), feed_level: rayleigh(rng) }
    })
}

/// Random amplitude with a Rayleigh distribution, mean 1: what a sum of many random-phase
/// contributions gives.
fn rayleigh(rng: &mut Rng) -> f32 {
    let u = rng.unit().max(1e-6);
    ((-2.0 * u.ln()).sqrt() / 1.2533).min(2.5)
}

/// A band-shaped level: rises `rise` dB per octave up to `peak` Hz, falls `fall` dB per octave
/// above it.
pub(crate) fn band_level(hz: f64, peak: f64, rise: f64, fall: f64) -> f32 {
    let octaves = (hz / peak).log2();
    let db = if octaves < 0.0 { rise * octaves } else { -fall * octaves };
    10f64.powf(db / 20.0) as f32
}

/// Level that makes up for how few modes there are per octave low down, so that levels set by
/// [`band_level`] describe the energy per octave rather than per mode: the number of modes in an
/// octave grows as f^density.
pub(crate) fn sparse_boost(hz: f64, reference: f64, density: f64) -> f32 {
    (hz / reference).powf(-0.5 * density.clamp(0.05, 1.0)) as f32
}

/// Adds every partial with the given strike and feed levels.
pub(crate) fn add(
    modes: &mut Modes,
    partial: &Partial,
    strike: f32,
    feed: f32,
    sample_rate: f64,
) {
    modes.add(partial.hz, partial.t60, strike * partial.level, feed * partial.feed_level, sample_rate);
}
