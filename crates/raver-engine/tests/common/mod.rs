//! Playing the engine and measuring what comes out.
#![allow(dead_code)] // Each test file uses its own part.

use raver_engine::render::engine;
use raver_engine::{Engine, Note, Patch, Who};

pub mod loudness;

pub const SR: f64 = 48_000.0;

/// A single plain sine without anything around it.
pub fn bare() -> Patch {
    Patch::init().pick("osc1_wave", "Sine").with("osc1_level", 0.8).pick("filter", "Off").with("drift", 0.0).with("amp_vel", 0.0)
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

/// Holds `keys` for `seconds` and gives the left side.
pub fn hold(patch: &Patch, keys: &[u8], seconds: f64) -> Vec<f32> {
    let mut e = engine(patch, SR);
    keys.iter().for_each(|k| e.note_on(note(*k), 1.0));
    let [l, _] = run(&mut e, (seconds * SR) as usize);
    l
}

pub fn off(e: &mut Engine, key: u8) {
    e.note_off(Who::key(key));
}

pub fn hz(key: f64) -> f64 {
    440.0 * 2f64.powf((key - 69.0) / 12.0)
}

/// Size of the partial at `hz`, with a window so that others do not leak in.
pub fn partial(x: &[f32], hz: f64) -> f64 {
    let n = x.len() as f64;
    let (mut re, mut im) = (0.0, 0.0);
    for (i, y) in x.iter().enumerate() {
        let w = 1.0 - (std::f64::consts::TAU * i as f64 / n).cos();
        let t = std::f64::consts::TAU * hz * i as f64 / SR;
        re += w * f64::from(*y) * t.cos();
        im += w * f64::from(*y) * t.sin();
    }
    2.0 * re.hypot(im) / n
}

/// The pitch of a single sine as a key, from the time between its rises through nothing.
pub fn key_of(x: &[f32]) -> f64 {
    let ups: Vec<f64> = x
        .windows(2)
        .enumerate()
        .filter(|(_, w)| w[0] < 0.0 && w[1] >= 0.0)
        .map(|(i, w)| i as f64 + f64::from(-w[0] / (w[1] - w[0])))
        .collect();
    assert!(ups.len() > 1, "there is no pitch here");
    let hz = (ups.len() - 1) as f64 / (ups[ups.len() - 1] - ups[0]) * SR;
    69.0 + 12.0 * (hz / 440.0).log2()
}

pub fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, v| m.max(v.abs()))
}

pub fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

pub fn db(x: f32) -> f32 {
    20.0 * x.max(1e-9).log10()
}
