//! Helpers for the tests: plain sounds, and measuring.
#![allow(dead_code)] // Each test file uses its own part.

use bubble_engine::params::*;
use bubble_engine::{Engine, Patch};
use std::f64::consts::TAU;

pub const SR: f64 = 48_000.0;

/// The bare generator: no speaker, no valves, no leakage, soft contacts.
pub fn plain(bars: &str) -> Patch {
    Patch::default().bars(bars).with(ROTARY_ON, 0.0).with(DRIVE_ON, 0.0).with(LEAK, 0.0).with(CLICK, 0.0)
}

/// The bare combo with these tabs.
pub fn combo(tabs: &str) -> Patch {
    let mut patch = plain("000000000").with(MODEL, 1.0).with(COMBO_DRIFT, 0.0);
    for (i, c) in tabs.chars().enumerate() {
        patch = patch.with(TAB_16 + i, c.to_digit(10).unwrap() as f32);
    }
    patch
}

pub fn engine(patch: &Patch) -> Engine {
    let mut e = Engine::new(SR);
    e.values = patch.values;
    e
}

/// The next `seconds`, the left side.
pub fn run(e: &mut Engine, seconds: f64) -> Vec<f32> {
    both(e, seconds)[0].clone()
}

pub fn both(e: &mut Engine, seconds: f64) -> [Vec<f32>; 2] {
    let frames = (seconds * e.sample_rate()).round() as usize;
    let mut out = [vec![9.0; frames], vec![9.0; frames]];
    let [l, r] = &mut out;
    e.process(l, r);
    out
}

/// A held key, once its contacts have settled.
pub fn held(patch: &Patch, key: u8, seconds: f64) -> Vec<f32> {
    let mut e = engine(patch);
    e.note_on(key, 1.0);
    run(&mut e, 0.2);
    run(&mut e, seconds)
}

pub fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, v| m.max(v.abs()))
}

pub fn rms(x: &[f32]) -> f64 {
    (x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt()
}

pub fn db(ratio: f64) -> f64 {
    20.0 * ratio.max(1e-12).log10()
}

/// The amplitude of the sine of `hz` in it (under a Hann window).
pub fn tone(x: &[f32], hz: f64) -> f64 {
    let (mut re, mut im) = (0.0, 0.0);
    for (i, v) in x.iter().enumerate() {
        let window = 1.0 - (TAU * i as f64 / x.len() as f64).cos();
        let (s, c) = (TAU * hz * i as f64 / SR).sin_cos();
        re += window * f64::from(*v) * c;
        im += window * f64::from(*v) * s;
    }
    2.0 * re.hypot(im) / x.len() as f64
}

/// The pitch near `around` where there is most.
pub fn pitch(x: &[f32], around: f64) -> f64 {
    let cents = |c: i32| around * (f64::from(c) / 1200.0).exp2();
    let best = (-60..=60).max_by(|a, b| tone(x, cents(*a)).total_cmp(&tone(x, cents(*b)))).unwrap();
    cents(best)
}

/// The pitch of a sine in time: how far it is from `hz` in cents, every so many frames.
pub fn sway(x: &[f32], hz: f64) -> Vec<f64> {
    // The turn of the phase against a steady tone, over a few periods.
    let hop = (SR / 200.0) as usize;
    let long = (SR / hz).round() as usize * 4;
    let phases: Vec<f64> = (0..(x.len() - long) / hop)
        .map(|n| {
            let at = n * hop;
            let (mut re, mut im) = (0.0, 0.0);
            for (i, v) in x[at..at + long].iter().enumerate() {
                let w = 1.0 - (TAU * i as f64 / long as f64).cos();
                let (s, c) = (TAU * hz * (at + i) as f64 / SR).sin_cos();
                re += w * f64::from(*v) * c;
                im -= w * f64::from(*v) * s;
            }
            im.atan2(re)
        })
        .collect();
    let step = hop as f64 / SR;
    phases
        .windows(2)
        .map(|w| {
            let turn = (w[1] - w[0] + 3.0 * std::f64::consts::PI).rem_euclid(TAU) - std::f64::consts::PI;
            1200.0 * (1.0 + turn / (TAU * step * hz)).log2()
        })
        .collect()
}
