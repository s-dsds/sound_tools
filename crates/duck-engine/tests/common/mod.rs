//! What the tests share: signals, the effect run over them, and measurements that do not use its own code.
#![allow(dead_code)]

use duck_engine::{Duck, Settings, Song};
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
}

pub fn amp(db: f64) -> f64 {
    10f64.powf(db / 20.0)
}

pub fn db(a: f64) -> f64 {
    20.0 * a.max(1e-12).log10()
}

pub fn sine(freq: f64, level: f64, frames: usize, sr: f64) -> Vec<f32> {
    (0..frames).map(|i| (amp(level) * (TAU * freq * i as f64 / sr).sin()) as f32).collect()
}

pub fn same(x: Vec<f32>) -> Stereo {
    [x.clone(), x]
}

pub fn noise(frames: usize, level: f64, seed: u64) -> Vec<f32> {
    let mut rng = Rng(seed);
    (0..frames).map(|_| (amp(level) * rng.next()) as f32).collect()
}

/// A kick from its very first sample on: a tone that falls from 220 to 50 Hz, held for `hold` seconds and let
/// go within 20 ms, `level` dB at its peak.
pub fn kick(level: f64, hold: f64, sr: f64) -> Vec<f32> {
    let mut phase = 0.0;
    (0..((hold + 0.02) * sr) as usize)
        .map(|i| {
            let t = i as f64 / sr;
            phase += TAU * (50.0 + 170.0 * (-t / 0.018).exp()) / sr;
            let end = (1.0 - (t - hold).max(0.0) / 0.02).max(0.0);
            (amp(level) * phase.sin() * end) as f32
        })
        .collect()
}

/// Noise over 6 kHz that dies away in 30 ms, `level` dB at its peak.
pub fn hat(level: f64, seed: u64, sr: f64) -> Vec<f32> {
    let mut rng = Rng(seed);
    let k = 1.0 - (-TAU * 6000.0 / sr).exp();
    let mut low = [0.0; 3];
    let raw: Vec<f64> = (0..(0.15 * sr) as usize)
        .map(|i| {
            let mut x = rng.next();
            for l in &mut low {
                *l += k * (x - *l);
                x -= *l;
            }
            x * (-(i as f64) / (0.03 * sr)).exp()
        })
        .collect();
    let top = raw.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    raw.iter().map(|v| (v / top * amp(level)) as f32).collect()
}

pub fn put(into: &mut [f32], at: usize, what: &[f32]) {
    into[at..].iter_mut().zip(what).for_each(|(a, b)| *a += b);
}

/// The effect with these settings over the whole of `x`, in blocks of `block` frames.
pub fn run_with(duck: &mut Duck, s: &Settings, x: &Stereo, key: Option<&[f32]>, song: Option<f64>, sr: f64, block: usize) -> Stereo {
    duck.set(s);
    let mut out = x.clone();
    let [l, r] = &mut out;
    for (i, (l, r)) in l.chunks_mut(block).zip(r.chunks_mut(block)).enumerate() {
        let at = i * block;
        let part = at..at + l.len();
        let song = song.map_or(Song::default(), |tempo| Song { beat: Some(at as f64 * tempo / 60.0 / sr), tempo });
        duck.process(l, r, key.map(|k| [&k[part.clone()], &k[part.clone()]]), &song);
    }
    out
}

/// What comes out, moved back by the latency (so shorter than the input).
pub fn run(s: &Settings, x: &Stereo, key: Option<&[f32]>, song: Option<f64>, sr: f64) -> Stereo {
    let mut duck = Duck::new(sr);
    let late = duck.latency();
    run_with(&mut duck, s, x, key, song, sr, 480).map(|c| c[late..].to_vec())
}

/// The gain over time, with one band: what becomes of a constant.
pub fn gain_curve(s: &Settings, frames: usize, key: Option<&[f32]>, song: Option<f64>, sr: f64) -> Vec<f64> {
    let y = run(s, &same(vec![1.0; frames]), key, song, sr);
    y[0].iter().map(|v| f64::from(*v)).collect()
}

/// Frames at which the gain leaves 1.
pub fn beginnings(gain: &[f64]) -> Vec<usize> {
    (1..gain.len()).filter(|i| gain[i - 1] == 1.0 && gain[*i] < 1.0).collect()
}

pub fn rms(x: &[f32]) -> f64 {
    (x.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>() / x.len() as f64).sqrt()
}

pub fn peak(x: &[f32]) -> f64 {
    x.iter().fold(0.0, |m, x| m.max(f64::from(x.abs())))
}

/// What is left of `x` over `freq`: eight poles, run forwards and back.
pub fn above(x: &[f64], freq: f64, sr: f64) -> Vec<f64> {
    let mut y = x.to_vec();
    for _ in 0..2 {
        for q in [0.509_796, 0.601_345, 0.899_976, 2.562_915] {
            let g = (std::f64::consts::PI * freq / sr).tan();
            let a = 1.0 / (1.0 + g * (g + 1.0 / q));
            let (mut one, mut two) = (0.0, 0.0);
            for v in &mut y {
                let v3 = *v - two;
                let v1 = a * (one + g * v3);
                let v2 = two + g * v1;
                (one, two) = (2.0 * v1 - one, 2.0 * v2 - two);
                *v = *v - v1 / q - v2;
            }
        }
        y.reverse();
    }
    y
}

/// Height of the part of `x` at `freq`, through a window that keeps other frequencies out.
pub fn tone(x: &[f32], freq: f64, sr: f64) -> f64 {
    let n = x.len() as f64;
    let (mut re, mut im, mut sum) = (0.0, 0.0, 0.0);
    for (i, x) in x.iter().enumerate() {
        let t = i as f64 / n;
        let w = 0.35875 - 0.48829 * (TAU * t).cos() + 0.14128 * (2.0 * TAU * t).cos() - 0.01168 * (3.0 * TAU * t).cos();
        let p = TAU * freq * i as f64 / sr;
        re += w * f64::from(*x) * p.cos();
        im += w * f64::from(*x) * p.sin();
        sum += w;
    }
    2.0 * re.hypot(im) / sum
}
