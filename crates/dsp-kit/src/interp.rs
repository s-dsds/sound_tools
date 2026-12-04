//! Band-limited reading of a sample at an arbitrary, continuously changing speed.
//!
//! A Kaiser-windowed sinc whose width is stretched with the playback speed, so fast scratches
//! are low-passed instead of aliasing, while slow ones stay full-band.

/// Zero crossings on each side of the kernel at unity speed.
const ZC: usize = 12;
/// Table resolution, in points per zero crossing.
const RES: usize = 256;
/// Above this speed the kernel stops widening (cost grows linearly with it).
pub const MAX_STRETCH: f64 = 16.0;
/// Cutoff as a fraction of Nyquist; leaves room for the transition band.
const CUTOFF: f64 = 0.92;
const KAISER_BETA: f64 = 9.0;

pub struct Sinc {
    /// One side of the kernel, `ZC * RES + 2` points, scaled so the kernel integrates to 1.
    table: Vec<f32>,
}

impl Default for Sinc {
    fn default() -> Self {
        Self::new()
    }
}

impl Sinc {
    pub fn new() -> Self {
        let n = ZC * RES;
        let mut table: Vec<f64> = (0..=n + 1)
            .map(|i| {
                if i >= n {
                    return 0.0;
                }
                let t = i as f64 / RES as f64;
                let x = std::f64::consts::PI * t * CUTOFF;
                let sinc = if x.abs() < 1e-9 { 1.0 } else { x.sin() / x };
                let r = t / ZC as f64;
                CUTOFF * sinc * bessel_i0(KAISER_BETA * (1.0 - r * r).max(0.0).sqrt()) / bessel_i0(KAISER_BETA)
            })
            .collect();
        // Normalise the (two-sided) integral to exactly 1 so the DC gain is 1 at any stretch.
        let integral: f64 = (table[0] + 2.0 * table[1..].iter().sum::<f64>()) / RES as f64;
        for v in &mut table {
            *v /= integral;
        }
        Self { table: table.into_iter().map(|v| v as f32).collect() }
    }

    /// Reads one stereo frame at fractional position `pos` (in source samples).
    ///
    /// `speed` is the magnitude of the read speed in source samples per output sample; it only
    /// selects how much low-passing is applied. Positions outside the sample read as silence.
    #[inline]
    pub fn read(&self, channels: &[Vec<f32>], pos: f64, speed: f64) -> [f32; 2] {
        let Some(left) = channels.first() else { return [0.0; 2] };
        let Some((first, last, mut acc)) = self.begin(pos, speed, 0, left.len() as i64 - 1) else {
            return [0.0; 2];
        };
        let (first, last) = (first as usize, last as usize);
        match channels.get(1) {
            Some(right) => {
                acc.add(&left[first..=last], &right[first..=last]);
                acc.finish()
            }
            None => {
                acc.add_mono(&left[first..=last]);
                let [l, _] = acc.finish();
                [l, l]
            }
        }
    }

    /// Places the kernel for a read at `pos` and `speed` over the frames `lo..=hi`; frames
    /// outside that range count as silence.
    ///
    /// Returns the first and last frame the read draws on and an [`Accumulator`] that expects
    /// exactly those frames, in order, possibly split over several slices. `None` when the read
    /// draws on nothing (or `pos` is not finite), which reads as silence.
    #[inline]
    pub fn begin(&self, pos: f64, speed: f64, lo: i64, hi: i64) -> Option<(i64, i64, Accumulator<'_>)> {
        if !pos.is_finite() {
            return None;
        }
        let stretch = stretch(speed);
        let half = ZC as f64 * stretch;
        let first = ((pos - half).ceil() as i64).max(lo);
        let last = ((pos + half).floor() as i64).min(hi);
        if first > last {
            return None;
        }
        let step = RES as f64 / stretch;
        let acc = Accumulator {
            table: &self.table,
            x: (first as f64 - pos) * step,
            step,
            gain: (1.0 / stretch) as f32,
            acc: [0.0; 2],
        };
        Some((first, last, acc))
    }
}

/// How far, in frames, a read at `speed` reaches on each side of its position.
#[inline]
pub fn reach(speed: f64) -> f64 {
    ZC as f64 * stretch(speed)
}

#[inline(always)]
fn stretch(speed: f64) -> f64 {
    let stretch = speed.abs().clamp(1.0, MAX_STRETCH);
    if stretch.is_nan() {
        1.0
    } else {
        stretch
    }
}

/// One read in progress, from [`Sinc::begin`]: frames are added in order, then
/// [`Accumulator::finish`] gives the result.
pub struct Accumulator<'a> {
    table: &'a [f32],
    /// Table position of the next frame.
    x: f64,
    step: f64,
    gain: f32,
    acc: [f32; 2],
}

impl Accumulator<'_> {
    /// Adds the next `left.len().min(right.len())` stereo frames.
    #[inline]
    pub fn add(&mut self, left: &[f32], right: &[f32]) {
        let max_index = (ZC * RES) as f64;
        let [mut acc_l, mut acc_r] = self.acc;
        let mut x = self.x;
        for (l, r) in left.iter().zip(right) {
            let w = weight(self.table, x.abs().min(max_index));
            acc_l += l * w;
            acc_r += r * w;
            x += self.step;
        }
        self.acc = [acc_l, acc_r];
        self.x = x;
    }

    /// Adds the next `data.len()` frames to the left channel only.
    #[inline]
    pub fn add_mono(&mut self, data: &[f32]) {
        let max_index = (ZC * RES) as f64;
        let mut acc_l = self.acc[0];
        let mut x = self.x;
        for l in data {
            acc_l += l * weight(self.table, x.abs().min(max_index));
            x += self.step;
        }
        self.acc[0] = acc_l;
        self.x = x;
    }

    #[inline]
    pub fn finish(&self) -> [f32; 2] {
        [self.acc[0] * self.gain, self.acc[1] * self.gain]
    }
}

#[inline(always)]
fn weight(table: &[f32], x: f64) -> f32 {
    let i = x as usize;
    let f = (x - i as f64) as f32;
    // `table` has ZC * RES + 2 points and callers clamp x to ZC * RES.
    let a = table[i];
    let b = table[i + 1];
    a + (b - a) * f
}

fn bessel_i0(x: f64) -> f64 {
    let mut sum = 1.0;
    let mut term = 1.0;
    let q = x * x / 4.0;
    for k in 1..40 {
        term *= q / (k * k) as f64;
        sum += term;
        if term < 1e-12 * sum {
            break;
        }
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(freq: f64, sr: f64, n: usize) -> Vec<f32> {
        (0..n).map(|i| (std::f64::consts::TAU * freq * i as f64 / sr).sin() as f32).collect()
    }

    #[test]
    fn dc_gain_is_unity_at_any_speed_and_phase() {
        let sinc = Sinc::new();
        let data = vec![vec![1.0f32; 4000]];
        for speed in [0.0, 0.3, 1.0, 1.7, 4.0, 16.0, 50.0] {
            for frac in [0.0, 0.123, 0.5, 0.987] {
                let [l, r] = sinc.read(&data, 2000.0 + frac, speed);
                assert!((l - 1.0).abs() < 2e-3, "speed {speed} frac {frac}: {l}");
                assert_eq!(l, r);
            }
        }
    }

    #[test]
    fn reconstructs_a_sine_between_samples() {
        let sinc = Sinc::new();
        let sr = 48_000.0;
        let data = vec![sine(1000.0, sr, 4000)];
        for i in 0..200 {
            let pos = 1000.0 + i as f64 * 0.37;
            let want = (std::f64::consts::TAU * 1000.0 * pos / sr).sin() as f32;
            let got = sinc.read(&data, pos, 1.0)[0];
            assert!((got - want).abs() < 2e-3, "pos {pos}: {got} vs {want}");
        }
    }

    #[test]
    fn fast_reading_removes_what_would_alias() {
        let sinc = Sinc::new();
        // 15 kHz read at 4x would land at 60 kHz: far above Nyquist, so it must be filtered out.
        let data = vec![sine(15_000.0, 48_000.0, 8000)];
        let peak = (0..500)
            .map(|i| sinc.read(&data, 1000.0 + i as f64 * 4.0, 4.0)[0].abs())
            .fold(0.0f32, f32::max);
        assert!(peak < 0.01, "aliasing left: {peak}");
    }

    #[test]
    fn outside_is_silent() {
        let sinc = Sinc::new();
        let data = vec![vec![1.0f32; 100], vec![1.0f32; 100]];
        assert_eq!(sinc.read(&data, -500.0, 1.0), [0.0; 2]);
        assert_eq!(sinc.read(&data, 5000.0, 1.0), [0.0; 2]);
        assert_eq!(sinc.read(&[], 10.0, 1.0), [0.0; 2]);
        assert_eq!(sinc.read(&data, f64::NAN, 1.0), [0.0; 2]);
    }

    #[test]
    fn reading_in_two_pieces_matches_reading_in_one() {
        let sinc = Sinc::new();
        let left = sine(1234.5, 48_000.0, 2000);
        let right = sine(321.0, 48_000.0, 2000);
        let data = vec![left.clone(), right.clone()];
        for (pos, speed) in [(1000.25, 1.0), (999.0, 3.3), (1001.7, 0.4), (5.5, 16.0)] {
            let whole = sinc.read(&data, pos, speed);
            let (first, last, _) = sinc.begin(pos, speed, 0, 1999).unwrap();
            let (first, last) = (first as usize, last as usize);
            for split in first..=last + 1 {
                let (_, _, mut acc) = sinc.begin(pos, speed, 0, 1999).unwrap();
                acc.add(&left[first..split], &right[first..split]);
                acc.add(&left[split..=last], &right[split..=last]);
                assert_eq!(acc.finish(), whole, "pos {pos} speed {speed} split {split}");
            }
        }
    }

    #[test]
    fn mono_reads_match_stereo_reads() {
        let sinc = Sinc::new();
        let data = sine(700.0, 48_000.0, 1000);
        let mono = sinc.read(&[data.clone()], 500.3, 2.0);
        let stereo = sinc.read(&[data.clone(), data], 500.3, 2.0);
        assert_eq!(mono, stereo);
    }

    #[test]
    fn a_non_finite_speed_still_reads_a_number() {
        let sinc = Sinc::new();
        let data = vec![vec![0.5f32; 100]];
        for speed in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let [l, r] = sinc.read(&data, 50.5, speed);
            assert!(l.is_finite() && r.is_finite(), "speed {speed}");
        }
        assert_eq!(reach(f64::NAN), reach(1.0));
        assert_eq!(reach(-100.0), reach(MAX_STRETCH));
    }
}
