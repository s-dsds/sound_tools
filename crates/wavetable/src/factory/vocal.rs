//! Voices: pulses of air through the resonances of a throat.

use super::sound::*;
use super::{recipe, Recipe};
use std::f64::consts::PI;

pub const ALL: &[Recipe] = &[
    recipe("Vocal", "vowels", "A E I O U", 128, vowels),
    recipe("Vocal", "ah_oh", "Ah Oh", 64, ah_oh),
    recipe("Vocal", "ee_oo", "Ee Oo", 64, ee_oo),
    recipe("Vocal", "choir", "Choir", 64, choir),
    recipe("Vocal", "overtones", "Throat Singer", 128, overtones),
    recipe("Vocal", "small_mouth", "Small Mouth", 96, small_mouth),
    recipe("Vocal", "nasal", "Nasal", 64, nasal),
];

/// Frequencies of the first four resonances of a man's voice.
const A: [f64; 4] = [780.0, 1180.0, 2550.0, 3400.0];
const E: [f64; 4] = [480.0, 1850.0, 2550.0, 3500.0];
const I: [f64; 4] = [280.0, 2350.0, 3050.0, 3700.0];
const O: [f64; 4] = [480.0, 820.0, 2450.0, 3300.0];
const U: [f64; 4] = [300.0, 640.0, 2250.0, 3200.0];

/// Air through the vocal folds: opens slowly, snaps shut. The snap is what makes a voice bright.
fn folds(p: f64) -> f64 {
    let (open, shut) = (0.42, 0.13);
    if p < open {
        PI / open * 0.5 * (PI * p / open).sin()
    } else if p < open + shut {
        -PI / (2.0 * shut) * (PI * (p - open) / (2.0 * shut)).sin()
    } else {
        0.0
    }
}

/// `size` scales the head: below 1 it is a small one.
fn voice(f: [f64; 4], size: f64) -> Sound {
    let f = f.map(|v| v / size);
    let peaks = [Peak(f[0], 24.0, 7.0), Peak(f[1], 24.0, 11.0), Peak(f[2], 20.0, 13.0), Peak(f[3], 16.0, 13.0)];
    Sound::draw(folds).tilt(1.5).peaks(0.25, &peaks).drive(1.6).bass(0.6)
}

fn between(points: &[[f64; 4]], t: f64) -> [f64; 4] {
    std::array::from_fn(|k| {
        let line: Vec<f64> = points.iter().map(|p| p[k]).collect();
        track(&line, t)
    })
}

fn vowels(t: f64) -> Sound {
    voice(between(&[A, E, I, O, U], t), 1.0)
}

fn ah_oh(t: f64) -> Sound {
    voice(between(&[A, O], t), 1.0)
}

fn ee_oo(t: f64) -> Sound {
    voice(between(&[I, U], t), 1.0)
}

/// Many throats: broad resonances, and phases scattered so no pulse stands out.
fn choir(t: f64) -> Sound {
    let f = between(&[U, O, A], t);
    let peaks = [Peak(f[0], 20.0, 4.0), Peak(f[1], 20.0, 6.0), Peak(f[2], 14.0, 7.0), Peak(f[3], 10.0, 7.0)];
    Sound::harmonics(|h| ((0.6 + 0.8 * dice(h, 1)) / (h as f64).powf(0.9), dice(h, 2))).peaks(0.15, &peaks).bass(0.6)
}

/// One resonance so sharp that it picks out single harmonics, over a low drone.
fn overtones(t: f64) -> Sound {
    let f = slide(260.0, 2400.0, t);
    let peaks = [Peak(f, 32.0, 24.0), Peak(f * 2.02, 20.0, 20.0), Peak(230.0, 14.0, 4.0)];
    Sound::draw(folds).tilt(2.0).peaks(0.15, &peaks).drive(1.3).bass(0.6)
}

fn small_mouth(t: f64) -> Sound {
    voice(between(&[U, I, A, I, O], t), 0.66)
}

/// "Nyang": a nose that fills up. The gap near 900 Hz is what says nose.
fn nasal(t: f64) -> Sound {
    let f = between(&[I, E, A], t);
    voice(f, 1.0).peaks(1.0, &[Peak(260.0, 10.0, 3.0), Peak(2100.0, 12.0, 6.0)]).dip(slide(1500.0, 700.0, t), 0.35, 0.95).bass(0.6)
}
