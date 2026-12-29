//! What the tests share: signals, the effect run over them, and measurements that do not use its own code.
#![allow(dead_code)]

use sway_engine::params::*;
use sway_engine::{Settings, Sway};
use std::f64::consts::TAU;

pub const SR: f64 = 48_000.0;
pub type Stereo = [Vec<f32>; 2];

pub struct Rng(pub u64);

impl Rng {
    /// -1 to 1.
    pub fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as f64 / (1u64 << 30) as f64 - 1.0
    }

    /// Spread as noise in nature is.
    pub fn bell(&mut self) -> f64 {
        (0..12).map(|_| self.next()).sum::<f64>() * 0.5
    }
}

pub fn db(a: f64) -> f64 {
    20.0 * a.max(1e-12).log10()
}

pub fn amp(db: f64) -> f64 {
    10f64.powf(db / 20.0)
}

pub fn rms(x: &[f32]) -> f64 {
    (x.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt()
}

pub fn peak(x: &[f32]) -> f64 {
    x.iter().fold(0.0, |m, x| m.max(f64::from(x.abs())))
}

pub fn sine(hz: f64, level: f64, frames: usize, sr: f64) -> Vec<f32> {
    (0..frames).map(|i| (amp(level) * (TAU * hz * i as f64 / sr).sin()) as f32).collect()
}

/// Noise that falls by 3 dB per octave, `level` dB loud.
pub fn pink(frames: usize, level: f64, seed: u64) -> Vec<f32> {
    let mut rng = Rng(seed);
    let mut b = [0.0; 3];
    let raw: Vec<f64> = (0..frames)
        .map(|_| {
            let w = rng.next();
            b[0] = 0.99765 * b[0] + w * 0.0990460;
            b[1] = 0.96300 * b[1] + w * 0.2965164;
            b[2] = 0.57000 * b[2] + w * 1.0526913;
            b.iter().sum::<f64>() + w * 0.1848
        })
        .collect();
    let g = amp(level) / (raw.iter().map(|x| x * x).sum::<f64>() / frames as f64).sqrt();
    raw.iter().map(|x| (x * g) as f32).collect()
}

/// One kind with nothing cut away and nothing kept back.
pub fn open(kind: usize) -> Settings {
    Settings::default().with(KIND, kind as f32).with(LOW_KEEP, 20.0)
}

pub fn run_at(sr: f64, s: &Settings, mut x: Stereo) -> Stereo {
    let mut sway = Sway::new(sr);
    sway.set(s);
    let [l, r] = &mut x;
    sway.process(l, r);
    x
}

/// Amplitude and phase of every bin of the answer to one click that comes `at` seconds after the start, on both
/// sides. The movement is slow against such an answer: it is the effect as it stands at that moment.
pub fn moment(s: &Settings, at: f64, n: usize) -> [Vec<[f64; 2]>; 2] {
    let mut sway = Sway::new(SR);
    sway.set(s);
    let (mut l, mut r) = (vec![0.0; (at * SR) as usize], vec![0.0; (at * SR) as usize]);
    sway.process(&mut l, &mut r);
    let mut x = [vec![0.0; n], vec![0.0; n]];
    (x[0][0], x[1][0]) = (1.0, 1.0);
    let [l, r] = &mut x;
    sway.process(l, r);
    x.map(|x| {
        let (mut re, mut im) = (x.iter().map(|v| f64::from(*v)).collect::<Vec<_>>(), vec![0.0; n]);
        fft(&mut re, &mut im, false);
        re.into_iter().zip(im).take(n / 2).map(|(a, b)| [a, b]).collect()
    })
}

pub fn size([a, b]: [f64; 2]) -> f64 {
    a.hypot(b)
}

/// The sum and the difference of both sides, halved.
pub fn mid_side(x: &Stereo) -> Stereo {
    [1.0, -1.0].map(|sign| x[0].iter().zip(&x[1]).map(|(l, r)| 0.5 * (l + sign * r)).collect())
}

/// In place, a power of two long.
pub fn fft(re: &mut [f64], im: &mut [f64], back: bool) {
    let n = re.len();
    assert!(n.is_power_of_two() && im.len() == n);
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let table: Vec<(f64, f64)> = (0..n / 2).map(|k| (if back { TAU } else { -TAU } * k as f64 / n as f64).sin_cos()).collect();
    let mut len = 2;
    while len <= n {
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (s, c) = table[k * (n / len)];
                let (a, b) = (start + k, start + k + len / 2);
                let (x, y) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                (re[b], im[b]) = (re[a] - x, im[a] - y);
                (re[a], im[a]) = (re[a] + x, im[a] + y);
            }
        }
        len *= 2;
    }
    if back {
        re.iter_mut().chain(im).for_each(|v| *v /= n as f64);
    }
}

/// Power per bin of `x` under a raised cosine, `n` samples long (a power of two).
pub fn spectrum(x: &[f32], n: usize) -> Vec<f64> {
    let mut re: Vec<f64> =
        (0..n).map(|i| f64::from(x.get(i).copied().unwrap_or(0.0)) * (0.5 - 0.5 * (TAU * i as f64 / n as f64).cos())).collect();
    let mut im = vec![0.0; n];
    fft(&mut re, &mut im, false);
    (0..n / 2).map(|i| re[i] * re[i] + im[i] * im[i]).collect()
}

/// Power between two heights.
pub fn band(power: &[f64], from: f64, to: f64, sr: f64) -> f64 {
    let n = 2.0 * power.len() as f64;
    power[(from * n / sr) as usize..(to * n / sr) as usize].iter().sum()
}

pub fn correlation(a: &[f32], b: &[f32]) -> f64 {
    let dot: f64 = a.iter().zip(b).map(|(a, b)| f64::from(*a) * f64::from(*b)).sum();
    dot / (rms(a) * rms(b) * a.len() as f64)
}
