//! One cycle of a wave as its harmonics, and the tools the recipes shape it with.

use crate::fft::{analyse, synthesise, Fft};
use crate::table::FRAME;
use std::f64::consts::{PI, TAU};
use std::sync::LazyLock;

pub const HARMONICS: usize = FRAME / 2;
/// The note formants are placed for (F1).
pub const NOTE_HZ: f64 = 43.653_528_9;

/// Formulas are drawn finer than a frame, so what a frame cannot hold is dropped, not folded.
const FINE: usize = 4 * FRAME;
static FINE_FFT: LazyLock<Fft> = LazyLock::new(|| Fft::new(FINE));
static FRAME_FFT: LazyLock<Fft> = LazyLock::new(|| Fft::new(FRAME));

#[derive(Clone)]
pub struct Sound(Vec<[f64; 2]>);

/// A resonance: centre in Hz, gain in dB, sharpness.
#[derive(Clone, Copy)]
pub struct Peak(pub f64, pub f64, pub f64);

impl Sound {
    pub fn silent() -> Self {
        Self(vec![[0.0; 2]; HARMONICS])
    }

    /// From one cycle as a function of the phase 0..1.
    pub fn draw(f: impl Fn(f64) -> f64) -> Self {
        let cycle: Vec<f64> = (0..FINE).map(|i| f(i as f64 / FINE as f64)).collect();
        Self(analyse(&FINE_FFT, &cycle, HARMONICS))
    }

    /// From harmonics given as amplitude and phase (in cycles, of a sine).
    pub fn harmonics(f: impl Fn(usize) -> (f64, f64)) -> Self {
        let mut s = Self::silent();
        for (h, v) in s.0.iter_mut().enumerate().skip(1) {
            let (a, p) = f(h);
            let (sin, cos) = (TAU * p).sin_cos();
            *v = [a * sin, -a * cos];
        }
        s
    }

    pub fn saw() -> Self {
        Self::harmonics(|h| (0.6 / h as f64, 0.0))
    }

    /// High for `width` of the cycle, its middle always in the same place.
    pub fn pulse(width: f64) -> Self {
        Self::harmonics(|h| (1.2 / h as f64 * (PI * h as f64 * width).sin(), 0.25))
    }

    /// Multiplies every harmonic by a gain that depends on its frequency when played at F1.
    pub fn gain(mut self, f: impl Fn(f64) -> f64) -> Self {
        for (h, v) in self.0.iter_mut().enumerate().skip(1) {
            let g = f(h as f64 * NOTE_HZ);
            *v = [v[0] * g, v[1] * g];
        }
        self
    }

    pub fn tilt(self, db_per_octave: f64) -> Self {
        self.gain(|hz| db(db_per_octave * (hz / NOTE_HZ).log2()))
    }

    fn filter(mut self, f: impl Fn(f64) -> [f64; 2]) -> Self {
        for (h, v) in self.0.iter_mut().enumerate().skip(1) {
            let g = f(h as f64 * NOTE_HZ);
            *v = [v[0] * g[0] - v[1] * g[1], v[0] * g[1] + v[1] * g[0]];
        }
        self
    }

    /// Resonances side by side, on top of `dry` of the wave itself. They ring like real ones: the
    /// phase turns as well, so every pulse of the wave leaves a decaying tail.
    pub fn peaks(self, dry: f64, peaks: &[Peak]) -> Self {
        self.filter(|hz| {
            peaks.iter().fold([dry, 0.0], |sum, Peak(centre, gain, q)| {
                // jx / (1 - r^2 + jx), 1 at the centre.
                let r = hz / centre;
                let (x, y) = (r / q, 1.0 - r * r);
                let k = db(*gain) * x / (x * x + y * y);
                [sum[0] + k * x, sum[1] + k * y]
            })
        })
    }

    /// Low pass with a resonance, 12 dB per octave.
    pub fn low(self, hz: f64, q: f64) -> Self {
        self.filter(|f| {
            let r = f / hz;
            let (re, im) = (1.0 - r * r, r / q);
            let d = re * re + im * im;
            [re / d, -im / d]
        })
    }

    /// A dip `depth` 0..=1 deep and `octaves` wide.
    pub fn dip(self, hz: f64, octaves: f64, depth: f64) -> Self {
        self.gain(|f| 1.0 - depth * bell((f / hz).log2() / octaves))
    }

    /// Bends the wave itself, after bringing its peak to 1.
    pub fn shape(self, f: impl Fn(f64) -> f64) -> Self {
        let cycle = synthesise(&FINE_FFT, &self.0);
        let scale = 1.0 / peak(&cycle).max(1e-9);
        let bent: Vec<f64> = cycle.iter().map(|v| f(v * scale)).collect();
        Self(analyse(&FINE_FFT, &bent, HARMONICS))
    }

    pub fn drive(self, amount: f64) -> Self {
        self.shape(|v| (v * amount).tanh())
    }

    /// Multiplies by a function of the phase.
    pub fn times(self, f: impl Fn(f64) -> f64) -> Self {
        let cycle = synthesise(&FINE_FFT, &self.0);
        let bent: Vec<f64> = cycle.iter().enumerate().map(|(i, v)| v * f(i as f64 / FINE as f64)).collect();
        Self(analyse(&FINE_FFT, &bent, HARMONICS))
    }

    pub fn plus(mut self, other: Sound, gain: f64) -> Self {
        for (a, b) in self.0.iter_mut().zip(&other.0) {
            *a = [a[0] + b[0] * gain, a[1] + b[1] * gain];
        }
        self
    }

    /// Brings the wave to loudness 1, so mixes and gains mean the same for every wave.
    pub fn even(mut self) -> Self {
        let scale = 1.0 / self.loudness().max(1e-9);
        self.0.iter_mut().for_each(|v| *v = [v[0] * scale, v[1] * scale]);
        self
    }

    /// Replaces the fundamental: `level` against a wave of loudness 1. It is the same in every
    /// frame, so the bass stands still while everything above it moves.
    pub fn bass(self, level: f64) -> Self {
        let mut s = self.even();
        s.0[1] = [0.0, -level * std::f64::consts::SQRT_2];
        s
    }

    /// About how loud it is: a mean power in which lows and extreme highs count less.
    fn loudness(&self) -> f64 {
        let power = |(h, v): (usize, &[f64; 2])| {
            let hz = h as f64 * NOTE_HZ;
            let low = hz * hz / (hz * hz + 150.0 * 150.0);
            let high = 1.0 / (1.0 + (hz / 9000.0).powi(2));
            (v[0] * v[0] + v[1] * v[1]) * 0.5 * low * high
        };
        self.0.iter().enumerate().skip(1).map(power).sum::<f64>().sqrt()
    }

    /// The finished frame: every one equally loud, with spikes rounded off so that a table's level
    /// is not set by its spikiest frame.
    pub fn frame(self) -> Vec<f32> {
        const LEVEL: f64 = 0.28;
        let cycle = synthesise(&FRAME_FFT, &self.even().0);
        cycle.iter().map(|v| limit(v * LEVEL) as f32).collect()
    }

    /// Amplitude of a harmonic.
    #[cfg(test)]
    pub fn size(&self, h: usize) -> f64 {
        self.0[h][0].hypot(self.0[h][1])
    }
}

/// Untouched up to 0.6, then bending over toward 1.
fn limit(v: f64) -> f64 {
    let x = v.abs();
    if x <= 0.6 {
        v
    } else {
        (0.6 + 0.4 * ((x - 0.6) / 0.4).tanh()).copysign(v)
    }
}

fn peak(cycle: &[f64]) -> f64 {
    cycle.iter().fold(0.0, |m, v| m.max(v.abs()))
}

pub fn db(v: f64) -> f64 {
    10f64.powf(v / 20.0)
}

/// 1 at 0, falling to nothing around 2.
pub fn bell(x: f64) -> f64 {
    (-x * x).exp()
}

/// From `a` to `b` in even pitch steps.
pub fn slide(a: f64, b: f64, t: f64) -> f64 {
    a * (b / a).powf(t.clamp(0.0, 1.0))
}

/// Slow, fast, slow.
pub fn ease(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// 0 at both ends, 1 in the middle, rounded everywhere.
pub fn arch(t: f64) -> f64 {
    0.5 - 0.5 * (TAU * t).cos()
}

/// A smooth curve through evenly spaced points (in even pitch steps).
pub fn track(points: &[f64], t: f64) -> f64 {
    let x = t.clamp(0.0, 1.0) * (points.len() - 1) as f64;
    let i = (x as usize).min(points.len().saturating_sub(2));
    slide(points[i], points[(i + 1).min(points.len() - 1)], ease(x - i as f64))
}

/// A fixed random number 0..1 for a harmonic.
pub fn dice(h: usize, seed: u64) -> f64 {
    let mut z = (h as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ seed.wrapping_mul(0xd1b5_4a32_d192_ed03);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
}

pub fn sine(cycles: f64) -> f64 {
    (TAU * cycles).sin()
}
