//! The clean clipper, one step cleaner, for chains of drives.
//!
//! [`Clip`] takes the way from one sample to the next as straight. A pure sine hardly minds, but a
//! wave that was already bent, made bright and driven again passes the curve's edge in less than a
//! step, and then the small error of *when* it does becomes a floor of folded partials some 70 dB
//! down. [`FineClip`] finds the middle between two samples with a cubic, bends both halves, and
//! takes the average of its neighbours on the way back: about 15 dB less of that floor for twice
//! the work.

use crate::clip::{Clip, Curve};

/// One channel. The curve may change between samples.
#[derive(Clone, Copy, Debug, Default)]
pub struct FineClip {
    clip: Clip,
    /// The last samples, oldest first.
    past: [f64; 4],
    /// The second half of the step before.
    late: f64,
}

impl FineClip {
    /// Samples of the high rate from input to output.
    pub const LATENCY: f64 = 2.25;

    /// The average of `curve` around the last sample but one.
    #[inline]
    pub fn tick(&mut self, curve: Curve, x: f64) -> f64 {
        let [_, a, b, c] = self.past;
        self.past = [a, b, c, x];
        let middle = (9.0 * (b + c) - a - x) / 16.0;
        let first = self.clip.tick(curve, b);
        let second = self.clip.tick(curve, middle);
        0.25 * (std::mem::replace(&mut self.late, second) + second) + 0.5 * first
    }

    /// The same for a curve of one's own, given with its integral.
    #[inline]
    pub fn average(&mut self, x: f64, bend: impl Fn(f64) -> f64, area: impl Fn(f64) -> f64) -> f64 {
        let [_, a, b, c] = self.past;
        self.past = [a, b, c, x];
        let middle = (9.0 * (b + c) - a - x) / 16.0;
        let first = self.clip.average(b, &bend, &area);
        let second = self.clip.average(middle, &bend, &area);
        0.25 * (std::mem::replace(&mut self.late, second) + second) + 0.5 * first
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oversample::Down;
    use std::f64::consts::TAU;

    #[test]
    fn slow_waves_come_out_as_the_curve_says_and_as_late_as_it_says() {
        for curve in Curve::ALL {
            let mut clip = FineClip::default();
            let wave = |at: f64| 3.0 * (0.0005 * at).sin();
            for i in 0..20_000 {
                let y = clip.tick(curve, wave(f64::from(i)));
                let want = curve.bend(wave(f64::from(i) - FineClip::LATENCY));
                assert!(i < 8 || (y - want).abs() < 5e-4, "{curve:?} at {i}: {y}, not {want}");
            }
            clip.reset();
            assert_eq!(clip.tick(curve, 0.0), 0.0);
        }
    }

    #[test]
    fn a_curve_of_ones_own_is_treated_like_the_known_ones() {
        let (mut known, mut own) = (FineClip::default(), FineClip::default());
        for i in 0..2000 {
            let x = 4.0 * (0.21 * f64::from(i)).sin();
            let (a, b) = (known.tick(Curve::Tube, x), own.average(x, |x| Curve::Tube.bend(x), |x| Curve::Tube.area(x)));
            assert!((a - b).abs() < 1e-12, "{a} and {b}");
        }
    }

    /// Two drives of 32 dB with a bright filter between them, on a sine of about 1 kHz that takes a
    /// whole number of turns: what lies between its partials, in dB against them.
    fn two_drives(mut tick: impl FnMut(usize, f64) -> f64) -> f64 {
        const N: usize = 4096;
        const TURNS: usize = 89;
        let mut down = Down::new(8);
        let mut dark = 0.0;
        let mut out = Vec::new();
        for i in 0..3 * N {
            let steps: [f64; 8] = std::array::from_fn(|n| {
                let x = (TAU * ((TURNS * (8 * i + n)) % (8 * N)) as f64 / (8 * N) as f64).sin();
                dark += 0.2 * (tick(0, 40.0 * x) - dark);
                tick(1, 40.0 * dark)
            });
            out.push(down.run(&steps));
        }
        let last = &out[2 * N..];
        let (mut of, mut not) = (0.0, 0.0);
        for k in 1..N * 20 / 48 {
            let (mut re, mut im) = (0.0, 0.0);
            for (i, y) in last.iter().enumerate() {
                let (s, c) = (TAU * ((k * i) % N) as f64 / N as f64).sin_cos();
                re += y * c;
                im += y * s;
            }
            *(if k % TURNS == 0 { &mut of } else { &mut not }) += re * re + im * im;
        }
        10.0 * f64::log10(not / of)
    }

    #[test]
    fn a_chain_of_drives_stays_far_cleaner_than_with_the_plain_one() {
        for curve in [Curve::Soft, Curve::Hard, Curve::Tube] {
            let (mut plain, mut fine) = ([Clip::default(); 2], [FineClip::default(); 2]);
            let before = two_drives(|n, x| plain[n].tick(curve, x));
            let after = two_drives(|n, x| fine[n].tick(curve, x));
            println!("{curve:?}: plain {before:.1} dB, fine {after:.1} dB");
            assert!(after < -78.0 && after < before - 12.0, "{curve:?}: {before:.1} dB, then {after:.1} dB");
        }
    }
}
