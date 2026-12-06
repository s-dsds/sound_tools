//! A struck drum head as a set of modes: where they sit, how loud each one is for a given strike
//! point, how fast each one dies.
//!
//! The modes of an ideal circular membrane sit at the zeros of the Bessel functions: mode (m, n)
//! has m nodal diameters and n nodal circles, its frequency is proportional to the n-th zero of
//! J_m, and struck at a fraction `r` of the radius from the centre it is excited in proportion
//! to J_m(j_mn·r). A centre hit therefore excites only the (0, n) modes (1, 2.30, 3.60…);
//! moving out brings in (1, 1) at 1.59, (2, 1) at 2.14 and the rest.
//!
//! Real drums are not ideal: the air in the shell and a second head pull the low modes into a
//! more harmonic series (towards 1, 1.5, 2, 2.44), and higher modes lose energy faster to the
//! air. `loading` and `damping` cover both.

use crate::dsp::{bessel_j, Modes, Rng};

/// (m, n, n-th zero of J_m), in order of frequency.
const MEMBRANE: [(u32, u32, f64); 24] = [
    (0, 1, 2.404_826),
    (1, 1, 3.831_706),
    (2, 1, 5.135_622),
    (0, 2, 5.520_078),
    (3, 1, 6.380_162),
    (1, 2, 7.015_587),
    (4, 1, 7.588_342),
    (2, 2, 8.417_244),
    (0, 3, 8.653_728),
    (5, 1, 8.771_484),
    (3, 2, 9.761_023),
    (6, 1, 9.936_110),
    (1, 3, 10.173_468),
    (4, 2, 11.064_709),
    (7, 1, 11.086_370),
    (2, 3, 11.619_841),
    (0, 4, 11.791_534),
    (8, 1, 12.225_092),
    (5, 2, 12.338_604),
    (3, 3, 13.015_201),
    (1, 4, 13.323_692),
    (9, 1, 13.354_300),
    (6, 2, 13.589_290),
    (0, 5, 14.930_918),
];

/// Most modes a membrane can have.
pub(crate) const MAX_SKIN_MODES: usize = MEMBRANE.len();

/// How a head is built and struck.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Head {
    /// Fundamental, Hz.
    pub f0: f64,
    /// Strike point: 0 = centre, 1 = rim.
    pub strike: f64,
    /// 0 = ideal membrane, 1 = two heads and an air-filled shell.
    pub loading: f64,
    /// T60 of the fundamental, seconds.
    pub t60: f64,
    /// Mode k rings for t60 / ratio_k^damping: higher modes die faster.
    pub damping: f64,
    /// dB per octave applied to the levels of the modes above the fundamental.
    pub tilt: f64,
    /// Level of every mode but the fundamental.
    pub upper: f32,
    /// Overall level: the fundamental rings at this amplitude after a unit-area strike.
    pub level: f32,
    /// Modes to use (up to [`MAX_SKIN_MODES`]).
    pub count: usize,
    /// The second head: each of the lowest two modes gets a twin this much higher (ratio - 1)
    /// at `twin_level` of its level, so the two beat slowly.
    pub twin_detune: f64,
    pub twin_level: f32,
    /// Above the table, the head's modes are too many to list: `dense` more at random
    /// frequencies from the top of the table up to `dense_top` times the fundamental, at about
    /// `dense_level` (relative to the fundamental, before tilt), ringing for about `dense_t60`.
    /// The same `seed` lays them out the same way.
    pub dense: usize,
    pub dense_top: f64,
    pub dense_level: f32,
    pub dense_t60: f64,
    pub seed: u32,
}

/// Frequency ratio of mode `k` of a head with this loading.
pub(crate) fn ratio(k: usize, loading: f64) -> f64 {
    let (m, _, zero) = MEMBRANE[k];
    let ideal = zero / MEMBRANE[0].2;
    // Air and a second head pull the (m, 1) family together and push the circles up a little.
    let exponent = if m == 0 { 1.0 + 0.04 * loading } else { 1.0 - 0.12 * loading };
    ideal.powf(exponent)
}

/// How much of mode k reaches a listener in front of the drum: the breathing (0, n) modes push
/// air best, modes with nodal diameters partly cancel themselves.
fn radiation(m: u32) -> f64 {
    match m {
        0 => 1.0,
        1 => 0.75,
        2 => 0.55,
        _ => 0.45,
    }
}

/// Adds the head's modes, all struck by the strike input. Returns how many modes went in.
pub(crate) fn add_head(modes: &mut Modes, head: &Head, sample_rate: f64) -> usize {
    let before = modes.len();
    let count = head.count.min(MAX_SKIN_MODES);
    // The fundamental's own excitation, to measure the others against.
    let base = bessel_j(0, MEMBRANE[0].2 * head.strike).abs().max(1e-3);
    for k in 0..count {
        let (m, _, zero) = MEMBRANE[k];
        let r = ratio(k, head.loading);
        let shape = bessel_j(m, zero * head.strike) / base;
        let tilt = 10f64.powf(head.tilt * r.log2() / 20.0);
        let mut level = shape * radiation(m) * tilt;
        if k > 0 {
            level *= f64::from(head.upper);
        }
        // Alternate signs so the modes do not all line up into one spike at the strike.
        let sign = if k % 2 == 0 { 1.0 } else { -1.0 };
        let t60 = head.t60 / r.powf(head.damping);
        let gain = (level * sign) as f32 * head.level;
        modes.add(head.f0 * r, t60, gain, 0.0, sample_rate);
        if k < 2 && head.twin_level > 0.0 {
            let twin = gain * head.twin_level;
            modes.add(head.f0 * r * (1.0 + head.twin_detune), t60 * 0.9, twin, 0.0, sample_rate);
        }
    }
    if head.dense > 0 {
        let mut rng = Rng::new(head.seed);
        let low = ratio(MAX_SKIN_MODES - 1, head.loading) * 1.04;
        let top = head.dense_top.max(low * 1.1);
        for k in 0..head.dense {
            // As many modes per hertz everywhere: evenly spread in frequency, each jittered.
            let u = (k as f64 + f64::from(rng.unit())) / head.dense as f64;
            let r = low + u * (top - low);
            // Half the tilt: these modes are reached by the edge of the strike more than by its body.
            let tilt = 10f64.powf(0.5 * head.tilt * (r / low).log2() / 20.0);
            let level = f64::from(head.dense_level) * tilt * f64::from(0.3 + 1.4 * rng.unit());
            let sign = if rng.next() & 1 == 0 { 1.0 } else { -1.0 };
            let t60 = head.dense_t60 * (low / r).sqrt() * f64::from(0.7 + 0.6 * rng.unit());
            modes.add(head.f0 * r, t60, (level * sign) as f32 * head.level, 0.0, sample_rate);
        }
    }
    modes.len() - before
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_membrane_table_is_in_order_and_starts_with_the_textbook_ratios() {
        for pair in MEMBRANE.windows(2) {
            assert!(pair[0].2 < pair[1].2);
        }
        let ideal: Vec<f64> = (0..4).map(|k| ratio(k, 0.0)).collect();
        for (got, want) in ideal.iter().zip([1.0, 1.59, 2.14, 2.30]) {
            assert!((got - want).abs() < 0.01, "{ideal:?}");
        }
        let loaded: Vec<f64> = (0..3).map(|k| ratio(k, 1.0)).collect();
        assert!((loaded[1] - 1.5).abs() < 0.03 && (loaded[2] - 1.95).abs() < 0.05, "{loaded:?}");
    }
}
