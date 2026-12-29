//! How the club sounds are measured: by what is in each band and nothing beside it, which filters
//! would smear.
#![allow(dead_code)]

use drum_synth::analysis::*;
use drum_synth::*;

pub const RATE: f64 = 48_000.0;

pub fn sound(name: &str) -> Sound {
    factory_sounds().into_iter().find(|(n, _)| *n == name).unwrap_or_else(|| panic!("no factory sound {name}")).1
}

/// A hit as middle and side.
pub struct Heard {
    pub left: Vec<f32>,
    pub right: Vec<f32>,
    pub middle: Vec<f32>,
    pub side: Vec<f32>,
}

pub fn hear(sound: &Sound, hit: Hit, seconds: f64) -> Heard {
    let (left, right) = render(sound, hit, RATE, seconds);
    let half = |sign: f32| left.iter().zip(&right).map(|(l, r)| 0.5 * (l + sign * r)).collect();
    Heard { middle: half(1.0), side: half(-1.0), left, right }
}

/// Power at each frequency, with its place in Hz. Cut short, a sound is let out over 5 ms.
pub fn powers(x: &[f32], seconds: f64) -> Vec<(f64, f64)> {
    let n = ((seconds * RATE) as usize).min(x.len());
    let len = (2 * n).next_power_of_two().max(1 << 15);
    let mut data: Vec<(f64, f64)> = x[..n].iter().map(|v| (f64::from(*v), 0.0)).collect();
    for (i, v) in data.iter_mut().rev().take(240).enumerate() {
        v.0 *= if n < x.len() { i as f64 / 240.0 } else { 1.0 };
    }
    data.resize(len, (0.0, 0.0));
    fft(&mut data);
    data[..len / 2].iter().enumerate().map(|(k, (re, im))| (k as f64 * RATE / len as f64, (re * re + im * im) / len as f64)).collect()
}

/// Energy between two frequencies.
pub fn within(p: &[(f64, f64)], low: f64, high: f64) -> f64 {
    p.iter().filter(|(hz, _)| (low..high).contains(hz)).map(|p| p.1).sum::<f64>().max(1e-30)
}

/// The share of a band in the whole, dB.
pub fn share(p: &[(f64, f64)], low: f64, high: f64) -> f64 {
    ratio(within(p, low, high), within(p, 0.0, f64::INFINITY))
}

pub fn ratio(a: f64, b: f64) -> f64 {
    10.0 * (a / b).log10()
}
