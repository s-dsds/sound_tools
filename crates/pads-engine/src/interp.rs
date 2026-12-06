//! Reading samples between their frames: Kaiser-windowed sinc kernels tabulated per phase
//! (polyphase), 20 taps at speeds up to 1, widened in steps of a third of an octave for faster
//! reads so what would alias is filtered out. The tables are built once per process and shared.
//!
//! [`dsp_kit::interp::Sinc`] evaluates its kernel tap by tap at any stretch, which suits the
//! continuously changing speeds of scratching but costs about ten times more; here a voice's
//! speed changes slowly, so it picks one of a few kernel widths at control rate.

use std::sync::OnceLock;

/// Zero crossings on each side of the kernel at speeds up to 1.
const ZC: f64 = 10.0;
/// Kernel phases per frame; the weights between two are interpolated.
const PHASES: usize = 64;
/// Kernel widths are 2^(k / STEPS) for k in 0..LEVELS: up to 16 times.
const STEPS: f64 = 3.0;
const LEVELS: usize = 13;
/// Cutoff as a fraction of the file's Nyquist frequency, at speeds up to 1.
const CUTOFF: f64 = 0.9;
const KAISER_BETA: f64 = 8.0;

/// The kernel at one width.
struct Level {
    /// A multiple of 4.
    taps: usize,
    /// Taps before the frame at or before the read position.
    before: usize,
    /// `PHASES + 1` rows of `taps` weights, each row summing to 1.
    table: Vec<f32>,
}

pub(crate) struct Interp {
    levels: &'static [Level],
}

impl Interp {
    /// Builds the tables on first use; allocates then, so not on the audio thread.
    pub fn new() -> Self {
        static LEVELS_TABLE: OnceLock<Vec<Level>> = OnceLock::new();
        Self { levels: LEVELS_TABLE.get_or_init(|| (0..LEVELS).map(build).collect()) }
    }

    /// The kernel width for reading at `speed` (frames of the file per output frame): the
    /// nearest third of an octave at or above 1.
    pub fn level(speed: f64) -> usize {
        let s = speed.abs();
        if !(s > 1.0) {
            return 0;
        }
        ((s.log2() * STEPS).round().min(LEVELS as f64 - 1.0)) as usize
    }

    /// One stereo frame at fractional position `pos` (in frames of the file), with the kernel
    /// of `level`. Frames outside the file count as silence; mono files read the same on both
    /// sides.
    #[inline]
    pub fn read(&self, channels: &[Vec<f32>], pos: f64, level: usize) -> [f32; 2] {
        let Some(left) = channels.first() else { return [0.0; 2] };
        let right = channels.get(1).unwrap_or(left);
        if !pos.is_finite() {
            return [0.0; 2];
        }
        let lv = &self.levels[level.min(LEVELS - 1)];
        let base = pos.floor();
        let x = (pos - base) * PHASES as f64;
        let p = (x as usize).min(PHASES - 1);
        let t = (x - p as f64) as f32;
        let taps = lv.taps;
        let a = &lv.table[p * taps..(p + 1) * taps];
        let b = &lv.table[(p + 1) * taps..(p + 2) * taps];
        let len = left.len().min(right.len()) as i64;
        let first = base as i64 - lv.before as i64;
        if first >= 0 && first + taps as i64 <= len {
            let f = first as usize;
            return dot(a, b, t, &left[f..f + taps], &right[f..f + taps]);
        }
        if first + taps as i64 <= 0 || first >= len {
            return [0.0; 2];
        }
        let mut acc = [0.0f32; 2];
        for j in 0..taps {
            let i = first + j as i64;
            if (0..len).contains(&i) {
                let w = a[j] + t * (b[j] - a[j]);
                acc[0] += w * left[i as usize];
                acc[1] += w * right[i as usize];
            }
        }
        acc
    }
}

/// The weighted sums of `l` and `r`, the weights interpolated `t` of the way from `a` to `b`.
/// In lanes of four, which the compiler turns into vector code.
#[inline(always)]
fn dot(a: &[f32], b: &[f32], t: f32, l: &[f32], r: &[f32]) -> [f32; 2] {
    let (mut sum_l, mut sum_r) = ([0.0f32; 4], [0.0f32; 4]);
    for (((a, b), l), r) in a.chunks_exact(4).zip(b.chunks_exact(4)).zip(l.chunks_exact(4)).zip(r.chunks_exact(4)) {
        for k in 0..4 {
            let w = a[k] + t * (b[k] - a[k]);
            sum_l[k] += w * l[k];
            sum_r[k] += w * r[k];
        }
    }
    [(sum_l[0] + sum_l[1]) + (sum_l[2] + sum_l[3]), (sum_r[0] + sum_r[1]) + (sum_r[2] + sum_r[3])]
}

fn build(k: usize) -> Level {
    let stretch = (k as f64 / STEPS).exp2();
    let half = ZC * stretch;
    let cutoff = CUTOFF / stretch;
    let taps = (2 * half.ceil() as usize).next_multiple_of(4);
    let before = taps / 2 - 1;
    let i0_beta = bessel_i0(KAISER_BETA);
    let mut table = Vec::with_capacity((PHASES + 1) * taps);
    for p in 0..=PHASES {
        let frac = p as f64 / PHASES as f64;
        let row: Vec<f64> = (0..taps)
            .map(|j| {
                let d = j as f64 - before as f64 - frac;
                if d.abs() >= half {
                    return 0.0;
                }
                let x = std::f64::consts::PI * cutoff * d;
                let sinc = if x.abs() < 1e-12 { 1.0 } else { x.sin() / x };
                let r = d / half;
                sinc * bessel_i0(KAISER_BETA * (1.0 - r * r).sqrt()) / i0_beta
            })
            .collect();
        // Each phase sums to exactly 1, so the gain does not ripple with the position.
        let sum: f64 = row.iter().sum();
        table.extend(row.iter().map(|w| (w / sum) as f32));
    }
    Level { taps, before, table }
}

fn bessel_i0(x: f64) -> f64 {
    let mut sum = 1.0;
    let mut term = 1.0;
    let q = x * x / 4.0;
    for k in 1..50 {
        term *= q / (k * k) as f64;
        sum += term;
        if term < 1e-14 * sum {
            break;
        }
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f64 = 48_000.0;

    fn sine(freq: f64, n: usize) -> Vec<f32> {
        (0..n).map(|i| (std::f64::consts::TAU * freq * i as f64 / SR).sin() as f32).collect()
    }

    #[test]
    fn whole_positions_at_unity_read_the_file_and_dc_stays_one() {
        let interp = Interp::new();
        let data = vec![sine(3000.0, 1000)];
        for i in 100..200 {
            let [l, r] = interp.read(&data, i as f64, 0);
            assert!((l - data[0][i]).abs() < 1e-4, "{i}: {l} vs {}", data[0][i]);
            assert_eq!(l, r);
        }
        let dc = vec![vec![1.0f32; 2000]];
        for level in 0..LEVELS {
            for frac in [0.0, 0.123, 0.5, 0.987] {
                let [l, _] = interp.read(&dc, 1000.0 + frac, level);
                assert!((l - 1.0).abs() < 1e-5, "level {level} frac {frac}: {l}");
            }
        }
    }

    #[test]
    fn sines_are_rebuilt_between_frames_up_to_high_frequencies() {
        let interp = Interp::new();
        for (freq, tolerance) in [(100.0, 1e-4), (1000.0, 1e-4), (8000.0, 2e-3), (15_000.0, 0.03)] {
            let data = vec![sine(freq, 4000)];
            let worst = (0..300)
                .map(|i| {
                    let pos = 1000.0 + i as f64 * 0.37;
                    let want = (std::f64::consts::TAU * freq * pos / SR).sin() as f32;
                    (interp.read(&data, pos, 0)[0] - want).abs()
                })
                .fold(0.0f32, f32::max);
            assert!(worst < tolerance, "{freq} Hz: {worst}");
        }
    }

    #[test]
    fn fast_reads_filter_out_what_would_alias() {
        let interp = Interp::new();
        // 15 kHz read at 4x would land at 60 kHz.
        let data = vec![sine(15_000.0, 8000)];
        let level = Interp::level(4.0);
        assert_eq!(level, 6);
        let peak = (0..500).map(|i| interp.read(&data, 1000.0 + i as f64 * 4.0, level)[0].abs()).fold(0.0f32, f32::max);
        assert!(peak < 0.003, "{peak}");
        // While 2 kHz at 4x (8 kHz) passes.
        let data = vec![sine(2000.0, 8000)];
        let power = (0..500).map(|i| f64::from(interp.read(&data, 1000.0 + i as f64 * 4.0, level)[0]).powi(2)).sum::<f64>() / 500.0;
        assert!((power.sqrt() * 2f64.sqrt() - 1.0).abs() < 0.03, "{power}");
    }

    #[test]
    fn levels_follow_the_speed() {
        assert_eq!(Interp::level(0.5), 0);
        assert_eq!(Interp::level(1.0), 0);
        assert_eq!(Interp::level(1.1), 0);
        assert_eq!(Interp::level(1.3), 1);
        assert_eq!(Interp::level(2.0), 3);
        assert_eq!(Interp::level(-2.0), 3);
        assert_eq!(Interp::level(1000.0), LEVELS - 1);
        assert_eq!(Interp::level(f64::NAN), 0);
        assert_eq!(Interp::level(f64::INFINITY), LEVELS - 1);
    }

    #[test]
    fn edges_and_outside_read_as_silence_around_the_file() {
        let interp = Interp::new();
        let data = vec![vec![1.0f32; 100], vec![0.5f32; 100]];
        assert_eq!(interp.read(&data, -500.0, 0), [0.0; 2]);
        assert_eq!(interp.read(&data, 5000.0, 0), [0.0; 2]);
        assert_eq!(interp.read(&[], 10.0, 0), [0.0; 2]);
        assert_eq!(interp.read(&data, f64::NAN, 0), [0.0; 2]);
        // Half the kernel outside: about half the level.
        let [l, r] = interp.read(&data, -0.5, 0);
        assert!((l - 0.5).abs() < 0.05 && (r - 0.25).abs() < 0.03, "{l} {r}");
        let [l, _] = interp.read(&data, 0.0, 0);
        assert!((l - 1.0).abs() < 0.1, "{l}");
        let [l, _] = interp.read(&data, 99.0, LEVELS - 1);
        assert!(l.is_finite() && l > 0.2 && l < 0.8, "{l}");
    }
}
