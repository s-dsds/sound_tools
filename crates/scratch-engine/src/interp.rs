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
        let len = left.len() as i64;
        let stretch = speed.abs().clamp(1.0, MAX_STRETCH);
        let half = ZC as f64 * stretch;
        let first = ((pos - half).ceil() as i64).max(0);
        let last = ((pos + half).floor() as i64).min(len - 1);
        if first > last || !pos.is_finite() {
            return [0.0; 2];
        }
        let step = RES as f64 / stretch;
        let gain = (1.0 / stretch) as f32;
        let (first, last) = (first as usize, last as usize);
        let mut x = (first as f64 - pos) * step;

        let table = &self.table[..];
        let max_index = (ZC * RES) as f64;
        let mut acc_l = 0.0f32;
        let mut acc_r = 0.0f32;
        match channels.get(1) {
            Some(right) => {
                for (l, r) in left[first..=last].iter().zip(&right[first..=last]) {
                    let w = weight(table, x.abs().min(max_index));
                    acc_l += l * w;
                    acc_r += r * w;
                    x += step;
                }
            }
            None => {
                for l in &left[first..=last] {
                    acc_l += l * weight(table, x.abs().min(max_index));
                    x += step;
                }
                acc_r = acc_l;
            }
        }
        [acc_l * gain, acc_r * gain]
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
}
