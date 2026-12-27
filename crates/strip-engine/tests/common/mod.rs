//! What the tests share: signals, the strip run over them, and measurements that do not use its own code.
#![allow(dead_code)]

use std::f64::consts::{PI, TAU};
use strip_engine::{Settings, Strip};

pub const SR: f64 = 48_000.0;

pub type Stereo = [Vec<f32>; 2];

pub struct Rng(pub u64);

impl Rng {
    /// -1 to 1.
    pub fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as f64 / (1u64 << 30) as f64 - 1.0
    }
}

pub fn amp(db: f64) -> f64 {
    10f64.powf(db / 20.0)
}

pub fn db(a: f64) -> f64 {
    20.0 * a.max(1e-12).log10()
}

pub fn sine(freq: f64, level: f64, frames: usize) -> Vec<f32> {
    (0..frames).map(|i| (amp(level) * (TAU * freq * i as f64 / SR).sin()) as f32).collect()
}

pub fn same(x: Vec<f32>) -> Stereo {
    [x.clone(), x]
}

pub fn silence(frames: usize) -> Stereo {
    same(vec![0.0; frames])
}

/// Noise that falls by 3 dB per octave (Kellet's sum of one-poles), `rms` dB loud.
pub fn pink(frames: usize, rms: f64, seed: u64) -> Vec<f32> {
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
    let g = amp(rms) / (raw.iter().map(|x| x * x).sum::<f64>() / frames as f64).sqrt();
    raw.iter().map(|x| (x * g) as f32).collect()
}

/// A strip with these settings over the whole of `x`, in blocks of `block` frames.
pub fn run_with(strip: &mut Strip, settings: &Settings, x: &Stereo, key: Option<&Stereo>, block: usize) -> Stereo {
    strip.set(settings);
    let mut out = x.clone();
    let [l, r] = &mut out;
    for (i, (l, r)) in l.chunks_mut(block).zip(r.chunks_mut(block)).enumerate() {
        let part = i * block..i * block + l.len();
        strip.process(l, r, key.map(|k| [&k[0][part.clone()], &k[1][part.clone()]]));
    }
    out
}

/// What comes out, moved back by the latency (so shorter than the input).
pub fn run(settings: &Settings, x: &Stereo, key: Option<&Stereo>) -> Stereo {
    let mut strip = Strip::new(SR);
    let late = strip.latency();
    run_with(&mut strip, settings, x, key, 480).map(|c| c[late..].to_vec())
}

pub fn rms(x: &[f32]) -> f64 {
    (x.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>() / x.len() as f64).sqrt()
}

pub fn peak(x: &[f32]) -> f64 {
    x.iter().fold(0.0, |m, x| m.max(f64::from(x.abs())))
}

pub fn difference(a: &[f32], b: &[f32]) -> f64 {
    a.iter().zip(b).fold(0.0, |m, (a, b)| m.max(f64::from((a - b).abs())))
}

/// Height of the part of `x` at `freq`, through a window that keeps other frequencies out.
pub fn tone(x: &[f32], freq: f64) -> f64 {
    let n = x.len() as f64;
    let (mut re, mut im, mut sum) = (0.0, 0.0, 0.0);
    for (i, x) in x.iter().enumerate() {
        let t = i as f64 / n;
        // Blackman and Harris: side lobes 92 dB down.
        let w = 0.35875 - 0.48829 * (TAU * t).cos() + 0.14128 * (2.0 * TAU * t).cos() - 0.01168 * (3.0 * TAU * t).cos();
        let p = TAU * freq * i as f64 / SR;
        re += w * f64::from(*x) * p.cos();
        im += w * f64::from(*x) * p.sin();
        sum += w;
    }
    2.0 * re.hypot(im) / sum
}

/// The highest point of the wave between the samples, by plain sums of 200 sincs under a cosine window, at 12
/// places in each gap that has a sample near the highest.
pub fn true_peak(x: &[f32]) -> f64 {
    const HALF: isize = 100;
    const LOOKS: isize = 12;
    let near = 0.6 * peak(x);
    let mut top = peak(x);
    let taps: Vec<Vec<f64>> = (1..LOOKS)
        .map(|look| {
            let at = look as f64 / LOOKS as f64;
            (-HALF + 1..=HALF)
                .map(|i| {
                    let d = i as f64 - at;
                    (PI * d).sin() / (PI * d) * (0.5 * PI * d / (HALF as f64 + 1.0)).cos().powi(2)
                })
                .collect()
        })
        .collect();
    let get = |i: isize| if i < 0 { 0.0 } else { x.get(i as usize).map_or(0.0, |v| f64::from(*v)) };
    for i in 0..x.len() as isize {
        if (i - 2..=i + 3).any(|j| get(j).abs() > near) {
            for taps in &taps {
                let y: f64 = taps.iter().enumerate().map(|(k, t)| t * get(i + k as isize - HALF + 1)).sum();
                top = top.max(y.abs());
            }
        }
    }
    top
}
