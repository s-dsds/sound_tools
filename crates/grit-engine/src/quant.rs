//! The converters: a value in, the nearest value the machine can hold out.

/// How the codes are spread over the range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Law {
    /// Equal steps, with one at zero, so that silence stays silent. Two's complement: one step more
    /// below zero than above.
    Linear,
    /// The segmented mu = 255 law of ITU-T G.711: a sign, eight chords of doubling step size, and the
    /// rest of the bits for equal steps within a chord. At 8 bits these are G.711's own values.
    Companded,
}

/// What happens to a sound that is too loud for the converter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clip {
    /// Cut off flat.
    Hard,
    /// Straight up to three quarters, then rounded: an input stage that gives in just before the end.
    Knee,
    /// Rounded from a third on.
    Round,
}

impl Clip {
    #[inline]
    pub fn apply(self, x: f32) -> f32 {
        let from: f32 = match self {
            Clip::Hard => return x.clamp(-1.0, 1.0),
            Clip::Knee => 0.75,
            Clip::Round => 0.35,
        };
        let size = x.abs();
        if size <= from {
            return x;
        }
        let room = 1.0 - from;
        (from + room * ((size - from) / room).tanh()).copysign(x)
    }
}

pub const MIN_BITS: u32 = 4;
pub const MAX_BITS: u32 = 16;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quantiser {
    law: Law,
    /// Steps between zero and full scale (linear), or in one chord (companded).
    count: f32,
    /// Loudest value a companded code stands for, before scaling to 1.
    top: f32,
}

impl Quantiser {
    /// `bits` is held within 4 to 16.
    pub fn new(law: Law, bits: u32) -> Self {
        let bits = bits.clamp(MIN_BITS, MAX_BITS) as i32;
        match law {
            Law::Linear => Self { law, count: 2f32.powi(bits - 1), top: 1.0 },
            Law::Companded => {
                let count = 2f32.powi(bits - 4);
                Self { law, count, top: (4.0 * count - 1.0) * 128.0 - (2.0 * count + 1.0) }
            }
        }
    }

    /// The nearest value there is a code for. Not finite counts as silence.
    #[inline]
    pub fn quantise(&self, x: f32) -> f32 {
        if !x.is_finite() {
            return 0.0;
        }
        let n = self.count;
        match self.law {
            Law::Linear => (x * n).round().clamp(-n, n - 1.0) / n,
            Law::Companded => {
                // G.711, table 2: with the bias added, a chord begins at 2n times a power of two.
                let biased = x.abs().min(1.0) * self.top + 2.0 * n + 1.0;
                let mut size = 1.0;
                while size < 128.0 && biased >= 4.0 * n * size {
                    size *= 2.0;
                }
                let step = (biased / (2.0 * size) - n).floor().clamp(0.0, n - 1.0);
                (((2.0 * step + 2.0 * n + 1.0) * size - (2.0 * n + 1.0)) / self.top).copysign(x) + 0.0
            }
        }
    }

    /// Distance to the next value near `x`, for drawing.
    pub fn step_at(&self, x: f32) -> f32 {
        match self.law {
            Law::Linear => 1.0 / self.count,
            Law::Companded => {
                let biased = x.abs().min(1.0) * self.top + 2.0 * self.count + 1.0;
                2.0 * 2f32.powf((biased / (2.0 * self.count)).log2().floor().clamp(0.0, 7.0)) / self.top
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::f64::consts::TAU;

    fn values(law: Law, bits: u32) -> BTreeSet<i64> {
        let q = Quantiser::new(law, bits);
        let n = 1 << 21;
        (0..=n).map(|i| (f64::from(q.quantise((f64::from(i) / f64::from(n) * 2.0 - 1.0) as f32)) * 1e9).round() as i64).collect()
    }

    /// Signal to noise of a sine of this height, in dB.
    fn ratio(law: Law, bits: u32, height: f64) -> f64 {
        let q = Quantiser::new(law, bits);
        let (mut signal, mut noise) = (0.0, 0.0);
        for i in 0..200_000 {
            let x = height * (TAU * 0.012_345_678_9 * f64::from(i)).sin();
            let y = f64::from(q.quantise(x as f32));
            signal += x * x;
            noise += (y - x) * (y - x);
        }
        10.0 * (signal / noise).log10()
    }

    #[test]
    fn a_linear_converter_has_two_to_the_bits_values() {
        for bits in MIN_BITS..=MAX_BITS {
            assert_eq!(values(Law::Linear, bits).len(), 1 << bits, "{bits} bits");
        }
    }

    #[test]
    fn a_companded_converter_has_one_value_less_for_its_two_zeros() {
        for bits in [4, 6, 8, 12] {
            assert_eq!(values(Law::Companded, bits).len(), (1 << bits) - 1, "{bits} bits");
        }
    }

    #[test]
    fn the_noise_of_a_linear_converter_is_that_of_theory_at_every_bit_depth() {
        // A step q leaves an error spread evenly over q: q squared / 12, or 6.02 dB for each bit.
        for bits in 6..=MAX_BITS {
            let top = 1.0 - 1.0 / f64::from(1u32 << (bits - 1));
            let want = 6.0206 * f64::from(bits) + 1.761 + 20.0 * top.log10();
            let got = ratio(Law::Linear, bits, top);
            // A sine lingers at its ends, which with few steps is not quite even.
            let allowed = if bits < 9 { 1.0 } else { 0.3 };
            assert!((got - want).abs() < allowed, "{bits} bits: {got:.2} dB for {want:.2}");
        }
        // Few steps are not spread quite so evenly.
        for bits in 4..6 {
            let got = ratio(Law::Linear, bits, 0.87);
            assert!((got - 6.0206 * f64::from(bits) - 0.55).abs() < 1.5, "{bits} bits: {got:.2} dB");
        }
    }

    #[test]
    fn companding_keeps_its_distance_to_the_noise_over_forty_decibels() {
        // N. S. Jayant and P. Noll, "Digital Coding of Waveforms", 1984: 6.02 b + 4.77 - 20 log ln 256.
        let want = 6.0206 * 8.0 + 4.77 - 20.0 * 256f64.ln().log10();
        for db in [0.0, -6.0, -12.0, -20.0, -30.0] {
            let got = ratio(Law::Companded, 8, 0.99 * 10f64.powf(db / 20.0));
            assert!((got - want).abs() < 2.5, "at {db} dB: {got:.1} dB for {want:.1}");
        }
        assert!(ratio(Law::Linear, 8, 0.0316) < 22.0, "equal steps lose it when it gets quiet");
    }

    #[test]
    fn eight_companded_bits_give_the_values_of_the_standard() {
        // G.711 table 2a, decoder output values: 8031, 7775 ... 99, 93 ... 2, 0.
        let q = Quantiser::new(Law::Companded, 8);
        for value in [8031.0f32, 7775.0, 4191.0, 3999.0, 99.0, 93.0, 2.0, 0.0] {
            let x = value / 8031.0;
            assert!((q.quantise(x) - x).abs() < 1e-7, "{value}");
            assert!((q.quantise(-x) + x).abs() < 1e-7, "-{value}");
        }
    }

    #[test]
    fn converting_twice_changes_nothing_and_silence_stays_silence() {
        for law in [Law::Linear, Law::Companded] {
            for bits in MIN_BITS..=MAX_BITS {
                let q = Quantiser::new(law, bits);
                assert_eq!(q.quantise(0.0).to_bits(), 0);
                assert_eq!(q.quantise(-1e-9).abs(), 0.0);
                assert_eq!(q.quantise(f32::NAN), 0.0);
                for i in 0..=1000 {
                    let once = q.quantise(i as f32 / 500.0 - 1.0);
                    assert!((q.quantise(once) - once).abs() < 1e-7, "{law:?} {bits}: {once}");
                }
            }
        }
    }

    #[test]
    fn every_way_of_clipping_leaves_quiet_sounds_alone_and_ends_at_full_scale() {
        for clip in [Clip::Hard, Clip::Knee, Clip::Round] {
            assert_eq!(clip.apply(0.3), 0.3);
            assert_eq!(clip.apply(-0.3), -0.3);
            assert!((clip.apply(-9.0) + 1.0).abs() < 1e-3);
            let mut last = -2.0;
            for i in -400..=400 {
                let y = clip.apply(i as f32 / 100.0);
                assert!(y >= last && y.abs() <= 1.0);
                last = y;
            }
        }
        assert!(Clip::Knee.apply(1.0) < 1.0 && Clip::Round.apply(0.7) < Clip::Knee.apply(0.7));
    }
}
