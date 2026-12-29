//! Playing the engine and measuring what comes out.
#![allow(dead_code)] // Each test file uses its own part.

use glass_engine::params::{self, op, OPS};
use glass_engine::render::engine;
use glass_engine::{factory_patches, Engine, Note, Patch, Who};

pub mod loudness;
pub mod spectrum;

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

/// Holds `key` for `seconds` and gives the left side.
pub fn hold(patch: &Patch, rate: f64, key: u8, velocity: f32, seconds: f64) -> Vec<f32> {
    let mut e = engine(patch, rate);
    e.note_on(note(key), velocity);
    let [l, _] = run(&mut e, (seconds * rate) as usize);
    l
}

pub fn off(e: &mut Engine, key: u8) {
    e.note_off(Who::key(key));
}

pub fn hz(key: f64) -> f64 {
    440.0 * 2f64.powf((key - 69.0) / 12.0)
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

/// The largest step from one sample to the next.
pub fn steepest(x: &[f32]) -> f32 {
    x.windows(2).fold(0.0, |m, w| m.max((w[1] - w[0]).abs()))
}

/// The same sound standing still: harmonic, in tune, and the same in the middle and at the sides.
pub fn still(patch: &Patch) -> Patch {
    let mut patch = patch.clone();
    for (key, value) in [("detune", 0.0), ("vibrato", 0.0), ("tremolo", 0.0)] {
        patch = patch.with(key, value);
    }
    patch
}

/// And with every operator held at the top of its envelope, so that a long window sees one steady sound.
pub fn organ(patch: &Patch) -> Patch {
    let mut patch = still(patch);
    for n in 0..OPS {
        let at = params::operator(n);
        for (offset, value) in [(op::DELAY, 0.0), (op::ATTACK, 5.0), (op::BREAK, 1.0), (op::SUSTAIN, 1.0)] {
            patch.values[at + offset] = value;
        }
    }
    patch
}
