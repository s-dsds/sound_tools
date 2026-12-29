//! Playing the engine and measuring what comes out.
#![allow(dead_code)] // Each test file uses its own part.

use piano_engine::render::engine;
use piano_engine::{factory_patches, Engine, Note, Patch, Who};

pub mod loudness;
pub mod spectrum;

#[allow(unused_imports)]
pub use spectrum::Spectrum;

pub const SR: f64 = 48_000.0;

pub fn note(key: u8) -> Note {
    Note { key, channel: 0, id: None }
}

pub fn sound(name: &str) -> Patch {
    factory_patches().into_iter().find(|p| p.name == name).unwrap_or_else(|| panic!("no sound {name}"))
}

pub fn run(e: &mut Engine, frames: usize) -> [Vec<f32>; 2] {
    let (mut l, mut r) = (vec![0.0; frames], vec![0.0; frames]);
    e.process(&mut l, &mut r);
    [l, r]
}

pub fn mono([l, r]: &[Vec<f32>; 2]) -> Vec<f32> {
    l.iter().zip(r).map(|(l, r)| 0.5 * (l + r)).collect()
}

/// Holds `key` for `seconds`: both sides together.
pub fn hold(patch: &Patch, rate: f64, key: u8, velocity: f32, seconds: f64) -> Vec<f32> {
    let mut e = engine(patch, rate);
    e.note_on(note(key), velocity);
    mono(&run(&mut e, (seconds * rate) as usize))
}

pub fn off(e: &mut Engine, key: u8) {
    e.note_off(Who::key(key));
}

/// A piece of a sound at 48 kHz, by seconds.
pub fn part(x: &[f32], from: f64, to: f64) -> &[f32] {
    &x[(from * SR) as usize..((to * SR) as usize).min(x.len())]
}

pub fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, v| m.max(v.abs()))
}

pub fn rms(x: &[f32]) -> f64 {
    (x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt()
}

pub fn db(x: f64) -> f64 {
    20.0 * x.max(1e-12).log10()
}

/// Level of a stretch, dB.
pub fn level(x: &[f32], from: f64, to: f64) -> f64 {
    db(rms(part(x, from, to)))
}

/// The strings alone: no wood, nothing rings along, in tune.
pub fn bare(size: f32) -> Patch {
    ["ringing", "knock", "board", "detune"].iter().fold(Patch::init().with("size", size), |p, k| p.with(k, 0.0))
}

/// The turning vector of `x` at `hz`, from frame `from` over `n` frames under a Hann window.
fn vector(x: &[f32], hz: f64, rate: f64, from: usize, n: usize) -> (f64, f64) {
    let (mut re, mut im) = (0.0, 0.0);
    for i in 0..n {
        let w = 1.0 - (std::f64::consts::TAU * i as f64 / n as f64).cos();
        let (s, c) = (std::f64::consts::TAU * hz * (from + i) as f64 / rate).sin_cos();
        re += w * f64::from(x[from + i]) * c;
        im -= w * f64::from(x[from + i]) * s;
    }
    (re / n as f64, im / n as f64)
}

/// Amplitude of the tone at `hz`.
pub fn tone(x: &[f32], hz: f64, rate: f64) -> f64 {
    let (re, im) = vector(x, hz, rate, 0, x.len());
    2.0 * re.hypot(im)
}

/// The frequency near `near`, from how its phase turns between two stretches.
pub fn frequency(x: &[f32], near: f64, rate: f64) -> f64 {
    let mut hz = near;
    for part in [16, 6, 2] {
        let (hop, n) = (x.len() / 2 / part, x.len() / 2);
        let (a, b) = (vector(x, hz, rate, 0, n), vector(x, hz, rate, hop, n));
        let turn = (b.0 * a.1 - b.1 * a.0).atan2(b.0 * a.0 + b.1 * a.1);
        hz -= turn * rate / (std::f64::consts::TAU * hop as f64);
    }
    hz
}
