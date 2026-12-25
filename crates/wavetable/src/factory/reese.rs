//! Detuned saws, frozen: moving the position is the time in which they drift apart and back.
//!
//! In real detuned saws harmonic 100 beats a hundred times as fast as the fundamental, far too
//! fast for the number of frames. Here the speed stops growing after a while and becomes a
//! scatter, which sounds the same: no ear follows single beats up there. Every harmonic turns a
//! whole number of times, so the last frame runs into the first and a saw LFO loops.

use super::sound::*;
use super::{recipe, Recipe};

pub const ALL: &[Recipe] = &[
    recipe("Reese", "reese", "Reese", 128, reese),
    recipe("Reese", "reese_dark", "Dark Reese", 128, reese_dark),
    recipe("Reese", "reese_hollow", "Hollow Reese", 128, reese_hollow),
    recipe("Reese", "reese_octave", "Octave Reese", 128, reese_octave),
    recipe("Reese", "reese_phaser", "Neuro Reese", 128, reese_phaser),
    recipe("Reese", "reese_grit", "Gritty Reese", 128, reese_grit),
];

/// Whole turns harmonic `h` makes while the position goes through the table.
fn turns(h: usize, most: usize, seed: u64) -> f64 {
    if h <= most {
        h as f64
    } else {
        (most / 2) as f64 + (dice(h, seed) * (most / 2 + 1) as f64).floor()
    }
}

/// One saw in the middle, one drifting up, one down, with `depth` of the outer two.
fn drift(t: f64, depth: f64, wave: impl Fn(usize) -> f64) -> Sound {
    let mut s = Sound::silent();
    for (part, seed) in [(-1.0, 1), (0.0, 0), (1.0, 2)] {
        s = s.plus(
            Sound::harmonics(|h| {
                // The fundamental beats too, but never disappears.
                let gain = if part == 0.0 { 1.0 } else { depth * if h == 1 { 0.3 } else { 1.0 } };
                // Drifting copies never all meet at once, so they start scattered.
                let start = if part == 0.0 { 0.0 } else { dice(h, seed + 10) };
                (wave(h) * gain, start + part * turns(h, 14, seed) * t)
            }),
            1.0,
        );
    }
    s
}

fn saw(h: usize) -> f64 {
    1.0 / h as f64
}

fn reese(t: f64) -> Sound {
    drift(t, 0.8, saw).even()
}

fn reese_dark(t: f64) -> Sound {
    drift(t, 0.9, saw).low(420.0, 0.9).drive(2.5).low(1500.0, 0.8).even()
}

fn reese_hollow(t: f64) -> Sound {
    drift(t, 0.8, |h| if h % 2 == 1 { saw(h) } else { 0.12 * saw(h) }).even()
}

fn reese_octave(t: f64) -> Sound {
    drift(t, 0.8, |h| saw(h) * if h % 2 == 0 { 2.2 } else { 0.8 } * if h % 4 == 0 { 1.5 } else { 1.0 }).even()
}

/// A reese through a phaser of four gaps that goes up and down once.
fn reese_phaser(t: f64) -> Sound {
    let centre = slide(260.0, 1500.0, arch(t));
    let mut s = drift(t, 0.8, |h| saw(h) * (h as f64).powf(0.25));
    for k in 0..4 {
        let f = centre * 1.9f64.powi(k);
        s = s.dip(f, 0.22, 0.95).peaks(1.0, &[Peak(f * 1.38, 9.0, 7.0)]);
    }
    s.even()
}

fn reese_grit(t: f64) -> Sound {
    let s = drift(t, 0.8, saw).drive(4.0);
    s.peaks(0.8, &[Peak(750.0, 9.0, 2.5), Peak(2300.0, 9.0, 3.0)]).shape(|v| (2.6 * v).sin()).even().tilt(-0.5)
}

