//! Playing the engine and measuring what comes out.
#![allow(dead_code)] // Each test file uses its own part.

use std::f64::consts::TAU;
use stomp_engine::presets::factory;
use stomp_engine::render::engine;
use stomp_engine::{Engine, Note, Patch, Who};

pub mod loudness;

pub const SR: f64 = 48_000.0;
pub const F2: u8 = 29;
pub const G2: u8 = 31;
pub const AS2: u8 = 34;
pub const G3: u8 = 43;
pub const G5: u8 = 67;
pub const C7: u8 = 84;

pub fn sound(name: &str) -> Patch {
    factory().iter().find(|p| p.patch.name == name).unwrap_or_else(|| panic!("no sound {name}")).patch.clone()
}

/// The same, as long as its key is held.
pub fn held(patch: &Patch) -> Patch {
    patch.clone().with("one_shot", 0.0)
}

/// Not one overtone that moves: what is left is the note and what the drives make of it.
pub fn still(patch: &Patch) -> Patch {
    let to = patch.values[stomp_engine::params::SCREAM_TO];
    held(patch).with("scream_from", to).with("chop_depth", 0.0).with("bend", 0.0)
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

pub fn off(e: &mut Engine, key: u8) {
    e.note_off(Who::key(key));
}

/// `key` held for `on` ms, with silence up to `all` ms.
pub fn hit(patch: &Patch, key: u8, on: f64, all: f64) -> [Vec<f32>; 2] {
    let mut e = engine(patch, SR);
    e.note_on(note(key), 1.0);
    let [mut l, mut r] = run(&mut e, ms(on));
    off(&mut e, key);
    let [l2, r2] = run(&mut e, ms(all - on));
    l.extend(l2);
    r.extend(r2);
    [l, r]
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

/// Energy between 20 Hz and 20 kHz on no multiple of `f0`, against that which is, in dB.
pub fn not_of(x: &[f64], f0: f64) -> f64 {
    let n = 1 << x.len().ilog2();
    let step = SR / n as f64;
    let (mut of, mut not) = (0.0, 0.0);
    for (i, p) in spectrum(&x[..n], n).iter().enumerate() {
        let at = i as f64 * step;
        if (20.0..20_000.0).contains(&at) {
            let nearest = (at / f0).round().max(1.0) * f0;
            *(if (at - nearest).abs() < 8.0 * step { &mut of } else { &mut not }) += p;
        }
    }
    10.0 * (not / of).log10()
}

pub const EDGES: [f64; 10] = [40.0, 60.0, 120.0, 300.0, 800.0, 2000.0, 5000.0, 8000.0, 12_000.0, 16_000.0];

/// The bands of a hit against all of it, in dB: two windows of a third of a second, half over each other.
pub fn bands(x: &[f64]) -> [f64; 9] {
    const N: usize = 16_384;
    let two = [spectrum(x, N), spectrum(&x[N / 2..], N)];
    let sum = |from: f64, to: f64| -> f64 {
        let bin = |hz: f64| (hz * N as f64 / SR) as usize;
        two.iter().map(|p| p[bin(from)..bin(to).min(N / 2)].iter().sum::<f64>()).sum()
    };
    let all = sum(20.0, 24_000.0);
    std::array::from_fn(|i| 10.0 * (sum(EDGES[i], EDGES[i + 1]) / all).log10())
}

/// Samples of three turns of `f0`.
pub fn turns(f0: f64) -> usize {
    (3.0 * SR / f0).round() as usize
}

/// How far what is at `f0` in the three turns from `at` on is ahead of a cosine from the start.
pub fn phase(x: &[f64], f0: f64, at: usize) -> f64 {
    let n = turns(f0);
    let (mut re, mut im) = (0.0, 0.0);
    for i in 0..n {
        let w = 1.0 - (TAU * i as f64 / n as f64).cos();
        let (s, c) = (TAU * f0 * (at + i) as f64 / SR).sin_cos();
        re += w * x[at + i] * c;
        im -= w * x[at + i] * s;
    }
    im.atan2(re)
}

/// The frequency at `f0` from how far its phase gets in a millisecond, averaged from `from` to `to` ms.
/// Windows are three turns long.
pub fn pitch(x: &[f64], f0: f64, from: f64, to: f64) -> f64 {
    let n = turns(f0);
    let phase = |at: usize| phase(x, f0, at);
    let starts: Vec<usize> = (0..).map(|i| ms(from) + 48 * i).take_while(|s| s + n <= ms(to)).collect();
    let mut ahead = 0.0;
    for pair in starts.windows(2) {
        let d = phase(pair[1]) - phase(pair[0]);
        ahead += d - TAU * (d / TAU).round();
    }
    let seconds = 0.001 * (starts.len() - 1) as f64;
    f0 + ahead / TAU / seconds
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
