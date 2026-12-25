//! Numbers: bits, steps, phase distortion, folding.

use super::sound::*;
use super::{recipe, Recipe};

pub const ALL: &[Recipe] = &[
    recipe("Digital", "bits", "Bit Depth", 64, bits),
    recipe("Digital", "patterns", "Bit Patterns", 128, patterns),
    recipe("Digital", "crush", "Sample Steps", 96, crush),
    recipe("Digital", "sine_fold", "Folded Sine", 64, sine_fold),
    recipe("Digital", "cz_resonance", "Phase Resonance", 128, cz_resonance),
    recipe("Digital", "cz_saw", "Phase Saw", 64, cz_saw),
    recipe("Digital", "climb", "Harmonic Climb", 128, climb),
];

/// A saw-like wave on fewer and fewer levels.
fn bits(t: f64) -> Sound {
    let levels = slide(24.0, 1.0, t);
    Sound::draw(|p| {
        let v = 0.75 * sine(p) + 0.45 * sine(2.0 * p) + 0.25 * sine(5.0 * p);
        (v * levels + 0.5).floor() / levels
    })
}

/// Steps whose bits come from counters, sliding from one pattern (and number of steps) to the next.
fn patterns(t: f64) -> Sound {
    const RULES: [fn(u32) -> u32; 9] = [
        |i| i,
        |i| i ^ (i << 1),
        |i| i.wrapping_mul(3) ^ (i >> 1),
        |i| i.wrapping_mul(5) & 0b1011,
        |i| i.wrapping_mul(7) ^ 0b0101,
        |i| (i * i) ^ i,
        |i| i.wrapping_mul(11) ^ (i << 2),
        |i| i.wrapping_mul(13) & 0b1101,
        |i| (i * 9) ^ (i >> 2) ^ 0b0110,
    ];
    const STEPS: [f64; 9] = [8.0, 32.0, 12.0, 48.0, 16.0, 64.0, 20.0, 40.0, 10.0];
    let x = t * (RULES.len() - 1) as f64;
    let (k, mix) = (x as usize, ease(x.fract()));
    let level = |rule: usize, p: f64| {
        let rule = rule.min(RULES.len() - 1);
        f64::from(RULES[rule]((p * STEPS[rule]) as u32) & 15) / 7.5 - 1.0
    };
    Sound::draw(|p| level(k, p) * (1.0 - mix) + level(k + 1, p) * mix).tilt(1.5).bass(0.6)
}

/// A bright wave held for longer and longer steps.
fn crush(t: f64) -> Sound {
    let steps = slide(90.0, 3.0, t);
    Sound::draw(|p| {
        let q = ((p * steps).floor() + 0.5) / steps;
        (1.0 - 2.0 * q.min(1.0)) + 0.6 * sine(5.0 * q) + 0.6 * (steps / 20.0).min(1.0) * sine(9.0 * q)
    })
    .tilt(1.5)
    .bass(0.6)
}

/// A sine folded back up to twenty times.
fn sine_fold(t: f64) -> Sound {
    let gain = 0.5 + 34.0 * t.powf(1.5);
    Sound::draw(|p| (gain * sine(p) + 0.5 * t).sin()).bass(0.7)
}

/// The resonance of the phase distortion synths: a sine restarted with every cycle, under a
/// window that falls to zero, so its pitch can be anything.
fn cz_resonance(t: f64) -> Sound {
    // Nearly even steps: the wave must not slip by more than a cycle from frame to frame.
    let ratio = 1.0 + 79.0 * t.powf(1.4);
    Sound::draw(|p| (1.0 - p) * (1.0 - (std::f64::consts::TAU * ratio * p).cos())).bass(0.6)
}

/// A sine whose first half is squeezed together until it is a saw, twice.
fn cz_saw(t: f64) -> Sound {
    let knee = slide(0.5, 0.004, t);
    let bent = |p: f64| if p < knee { 0.5 * p / knee } else { 0.5 + 0.5 * (p - knee) / (1.0 - knee) };
    Sound::draw(|p| -(std::f64::consts::TAU * bent(p)).cos() - 0.5 * t * (std::f64::consts::TAU * 2.0 * bent((p * 2.0).fract())).cos())
}

/// A cluster of harmonics walking up the series, its octave above it.
fn climb(t: f64) -> Sound {
    let centre = slide(1.0, 72.0, t);
    Sound::harmonics(|h| {
        let at = |c: f64| bell((h as f64 / c).log2() / 0.16) + 0.25 * bell((h as f64 / c).log2() / 0.7);
        (at(centre) + 0.5 * at(2.0 * centre) + 0.25 * at(4.0 * centre), 0.0)
    })
    .bass(0.6)
}
