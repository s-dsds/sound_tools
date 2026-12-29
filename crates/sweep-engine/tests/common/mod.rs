//! Playing the engine and measuring what comes out.
#![allow(dead_code)] // Each test file uses its own part.

use std::f64::consts::TAU;
use sweep_engine::presets::factory;
use sweep_engine::{Engine, Note, Patch, RenderNote, render};

pub mod loudness;

pub const SR: f64 = 48_000.0;
pub fn sound(name: &str) -> Patch {
    factory().iter().find(|p| p.patch.name == name).unwrap_or_else(|| panic!("no sound {name}")).patch.clone()
}

pub fn note(key: u8) -> Note {
    Note { key, channel: 0, id: None }
}

pub fn run(e: &mut Engine, frames: usize) -> [Vec<f32>; 2] {
    let (mut l, mut r) = (vec![0.0; frames], vec![0.0; frames]);
    e.process(&mut l, &mut r);
    [l, r]
}

pub fn ms(t: f64) -> usize {
    (t * SR / 1000.0).round() as usize
}

/// One note at beat 0 of a song at `bpm`.
pub fn play(patch: &Patch, key: u8, bpm: f64, seconds: f64) -> [Vec<f32>; 2] {
    render(patch, SR, &[RenderNote { beat: 0.0, beats: 0.5, key, velocity: 1.0 }], bpm, seconds)
}

/// The first frame that belongs to nothing: after it all is under `db`.
pub fn last_over(x: &[Vec<f32>; 2], limit: f64) -> usize {
    let limit = 10f64.powf(limit / 20.0) as f32;
    x[0].iter().zip(&x[1]).rposition(|(l, r)| l.abs() > limit || r.abs() > limit).map_or(0, |i| i + 1)
}

pub fn hz(key: f64) -> f64 {
    440.0 * 2f64.powf((key - 69.0) / 12.0)
}

pub fn mid([l, r]: &[Vec<f32>; 2]) -> Vec<f64> {
    l.iter().zip(r).map(|(l, r)| 0.5 * (f64::from(*l) + f64::from(*r))).collect()
}

pub fn side([l, r]: &[Vec<f32>; 2]) -> Vec<f64> {
    l.iter().zip(r).map(|(l, r)| 0.5 * (f64::from(*l) - f64::from(*r))).collect()
}

pub fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, v| m.max(v.abs()))
}

pub fn rms(x: &[f64]) -> f64 {
    (x.iter().map(|v| v * v).sum::<f64>() / x.len().max(1) as f64).sqrt()
}

pub fn db(x: f64) -> f64 {
    20.0 * x.max(1e-12).log10()
}

/// Power per bin of `x` (as many as a power of two, zeros behind it) through a window whose own
/// leaks lie 92 dB down.
pub fn spectrum(x: &[f64], n: usize) -> Vec<f64> {
    let mut weight = 0.0;
    let mut a: Vec<(f64, f64)> = (0..n)
        .map(|i| {
            let t = TAU * i as f64 / n as f64;
            let w = 0.35875 - 0.48829 * t.cos() + 0.14128 * (2.0 * t).cos() - 0.01168 * (3.0 * t).cos();
            weight += w * w;
            (w * x.get(i).copied().unwrap_or(0.0), 0.0)
        })
        .collect();
    fft(&mut a);
    a[..n / 2].iter().map(|(re, im)| 2.0 * (re * re + im * im) / (weight * n as f64)).collect()
}

fn fft(a: &mut [(f64, f64)]) {
    let n = a.len();
    assert!(n.is_power_of_two());
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            a.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let turns: Vec<(f64, f64)> = (0..len / 2).map(|k| (-TAU * k as f64 / len as f64).sin_cos()).collect();
        for part in a.chunks_exact_mut(len) {
            let (low, high) = part.split_at_mut(len / 2);
            for ((x, y), (s, c)) in low.iter_mut().zip(high).zip(&turns) {
                let t = (y.0 * c - y.1 * s, y.0 * s + y.1 * c);
                *y = (x.0 - t.0, x.1 - t.1);
                *x = (x.0 + t.0, x.1 + t.1);
            }
        }
        len *= 2;
    }
}

/// Power of `x` between two frequencies, averaged over windows of 4096 half over each other.
pub fn band(x: &[f64], from: f64, to: f64) -> f64 {
    const N: usize = 4096;
    let bin = |hz: f64| ((hz * N as f64 / SR) as usize).min(N / 2);
    let mut sum = (0.0, 0.0);
    for at in (0..x.len().saturating_sub(N) + 1).step_by(N / 2) {
        sum.0 += spectrum(&x[at..], N)[bin(from)..bin(to)].iter().sum::<f64>();
        sum.1 += 1.0;
    }
    sum.0 / f64::max(sum.1, 1.0)
}

pub fn cents(a: f64, b: f64) -> f64 {
    1200.0 * (a / b).log2()
}

/// Everything over `hz`, by a steep straight-phase filter: for how much of a click there is.
pub fn energy_over(x: &[f64], hz: f64, from: usize, to: usize) -> f64 {
    const HALF: usize = 64;
    let taps: Vec<f64> = (0..=2 * HALF)
        .map(|i| {
            let t = i as f64 - HALF as f64;
            let low = if t == 0.0 { 2.0 * hz / SR } else { (TAU * hz / SR * t).sin() / (std::f64::consts::PI * t) };
            let w = 0.5 + 0.5 * (std::f64::consts::PI * t / (HALF + 1) as f64).cos();
            (if t == 0.0 { 1.0 } else { 0.0 }) - w * low
        })
        .collect();
    (from..to)
        .map(|i| {
            let y: f64 = taps.iter().enumerate().map(|(k, t)| t * (i + HALF).checked_sub(k).and_then(|j| x.get(j)).copied().unwrap_or(0.0)).sum();
            y * y
        })
        .sum()
}
