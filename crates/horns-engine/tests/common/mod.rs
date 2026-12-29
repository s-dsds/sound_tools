//! Patches and measurements the tests share.
#![allow(dead_code)]

pub mod loudness;

use horns_engine::horn::hz;
use horns_engine::measure::{cents, pitch, rms};
use horns_engine::render::{engine, render, RenderNote};
use horns_engine::{Articulation, Engine, Patch};

pub const SR: f64 = 48_000.0;
pub const WHO: [&str; 3] = ["trumpet", "trombone", "sax"];

/// One player alone, still: no looseness, no vibrato, little noise.
pub fn alone(who: usize) -> Patch {
    let mut p = Patch::init().with("looseness", 0.0).with("air", 0.0);
    for (i, name) in WHO.iter().enumerate() {
        p = p
            .with(&format!("{name}_on"), f32::from(u8::from(i == who)))
            .with(&format!("{name}_pan"), 0.0)
            .with(&format!("{name}_vib_depth"), 0.0);
    }
    p
}

/// One note, held for `beats` seconds of `seconds`. The left side.
pub fn note(patch: &Patch, key: u8, velocity: f32, beats: f64, seconds: f64) -> Vec<f32> {
    let [left, _] = render(patch, SR, &[RenderNote::new(0.0, beats, key, velocity)], 60.0, seconds);
    left
}

pub fn played(patch: &Patch, key: u8, velocity: f32, beats: f64, seconds: f64, how: Articulation) -> Vec<f32> {
    let [left, _] = render(patch, SR, &[RenderNote::new(0.0, beats, key, velocity).played(how)], 60.0, seconds);
    left
}

/// The part of `x` from `from` to `to` seconds.
pub fn part(x: &[f32], from: f64, to: f64) -> &[f32] {
    &x[(from * SR) as usize..((to * SR) as usize).min(x.len())]
}

/// Semitones between `key` and what sounds around `at` seconds, within about four semitones of
/// `near` (semitones off the key).
pub fn off(x: &[f32], key: u8, at: f64, near: f64) -> Option<f64> {
    let expected = hz(f64::from(key) + near);
    let half = 4.0 / expected;
    pitch(part(x, (at - half).max(0.0), at + half), expected, SR).map(|f| 0.01 * cents(hz(f64::from(key)), f))
}

/// Level in pieces of `piece` seconds.
pub fn levels(x: &[f32], piece: f64) -> Vec<f64> {
    x.chunks((piece * SR) as usize).map(rms).collect()
}

pub fn run(e: &mut Engine, seconds: f64) -> [Vec<f32>; 2] {
    let n = (seconds * e.sample_rate()) as usize;
    let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
    e.process(&mut l, &mut r);
    [l, r]
}

pub fn playing(patch: &Patch) -> Engine {
    engine(patch, SR)
}

/// The instruments of the clean player: name, player, size of the saxophone, lowest and highest key.
pub const CLEAN: [(&str, usize, &str, u8, u8); 5] = [
    ("trumpet", 0, "Tenor", 52, 82),
    ("trombone", 1, "Tenor", 40, 74),
    ("tenor", 2, "Tenor", 44, 76),
    ("alto", 2, "Alto", 49, 81),
    ("baritone", 2, "Baritone", 36, 69),
];

/// One of them alone, still and without breath.
pub fn clean(n: usize) -> Patch {
    let (_, who, size, ..) = CLEAN[n];
    alone(who).pick("breath_tone", "Clean").pick("sax_reed", "Open").pick("sax_size", size)
}

/// When a note is there: the middle of the first stretch, a period or 4 ms long, that is half as
/// strong as the held note, in seconds.
pub fn there(x: &[f32], key: u8, held: f64) -> f64 {
    let size = ((1.0 / hz(f64::from(key))).max(0.004) * SR) as usize;
    let at = (0..x.len() - size).step_by(48).find(|at| rms(&x[*at..at + size]) > 0.5 * held).unwrap();
    (at + size / 2) as f64 / SR
}
