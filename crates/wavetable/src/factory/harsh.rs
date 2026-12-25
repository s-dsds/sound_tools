//! For the parts that are meant to hurt a little.

use super::sound::*;
use super::{recipe, Recipe};
use std::f64::consts::TAU;

pub const ALL: &[Recipe] = &[
    recipe("Harsh", "screech", "Screech", 96, screech),
    recipe("Harsh", "tear", "Tear", 96, tear),
    recipe("Harsh", "laser", "Laser", 128, laser),
    recipe("Harsh", "chainsaw", "Chainsaw", 96, chainsaw),
    recipe("Harsh", "siren", "Two Whistles", 128, siren),
    recipe("Harsh", "razor", "Razor", 96, razor),
    recipe("Harsh", "scream", "Scream", 96, scream),
];

/// A very sharp resonance driven into clipping, so it has overtones of its own.
fn screech(t: f64) -> Sound {
    let f = track(&[900.0, 2900.0, 1700.0, 3900.0], t);
    Sound::saw().tilt(2.0).peaks(0.2, &[Peak(f, 34.0, 18.0), Peak(f * 1.06, 30.0, 18.0)]).drive(6.0).tilt(-1.0).bass(0.5)
}

/// Fabric: folds upon folds, off centre, so odd and even harmonics fight.
fn tear(t: f64) -> Sound {
    let gain = 1.0 + 24.0 * t * t;
    let f = slide(700.0, 3600.0, t);
    Sound::draw(|p| {
        let v = sine(p) + 0.4 * sine(3.0 * p + 0.1);
        (gain * v + 0.8).sin() + 0.5 * (1.7 * gain * v).sin() + 0.4 * (5.0 * v + 3.0 * sine(7.0 * p)).sin()
    })
    .peaks(0.7, &[Peak(f, 12.0, 4.0)])
    .drive(2.5)
    .bass(0.5)
}

/// Each cycle is a zap: a sine that starts high and dives. The position sets how high.
fn laser(t: f64) -> Sound {
    let turns = 1.5 + 24.5 * t.powf(1.3);
    Sound::draw(|p| {
        let dive = 1.0 - (-5.0 * p).exp();
        (TAU * turns * dive / (1.0 - (-5.0f64).exp())).sin() * (1.0 - p).powf(0.7) * ease(p * 40.0)
    })
    .drive(1.8)
    .bass(0.5)
}

/// Eleven teeth per turn, no two alike, and a motor that labours.
fn chainsaw(t: f64) -> Sound {
    let teeth = Sound::draw(|p| {
        let k = (p * 11.0) as usize % 11;
        let x = (p * 11.0).fract();
        let bite = 0.4 + 0.6 * sine(2.0 * t + dice(k, 5)).abs();
        (1.0 - 2.0 * x) * bite
    });
    let f = slide(600.0, 2600.0, arch(t));
    teeth.plus(Sound::saw(), 1.2).peaks(0.6, &[Peak(f, 16.0, 5.0), Peak(f * 1.7, 14.0, 6.0)]).drive(3.0).bass(0.6)
}

/// One whistle goes up while the other comes down.
fn siren(t: f64) -> Sound {
    let (up, down) = (slide(500.0, 3600.0, t), slide(3000.0, 420.0, t));
    Sound::saw().tilt(1.5).peaks(0.12, &[Peak(up, 30.0, 16.0), Peak(down, 26.0, 16.0)]).drive(2.0).bass(0.5)
}

/// Needle pulses, a comb pulled through them.
fn razor(t: f64) -> Sound {
    let delay = slide(0.24, 0.012, t);
    Sound::harmonics(|h| {
        let comb = 0.5 + 0.5 * (TAU * h as f64 * delay).cos();
        ((0.08 + comb * comb) * (h as f64).powf(-0.35) / (1.0 + (h as f64 / 160.0).powi(2)), 0.0)
    })
    .bass(0.5)
}

/// Three resonances at the intervals of a scream, clipped hard, shaking as they rise.
fn scream(t: f64) -> Sound {
    let f = slide(700.0, 1500.0, t) * 2f64.powf(0.12 * sine(4.0 * t));
    let peaks = [Peak(f, 24.0, 10.0), Peak(f * 2.13, 28.0, 14.0), Peak(f * 3.3, 24.0, 14.0)];
    Sound::saw().tilt(2.0).peaks(0.2, &peaks).shape(|v| (6.0 * v).clamp(-1.0, 1.0)).peaks(0.5, &peaks.map(|p| Peak(p.0, 8.0, 5.0))).bass(0.45)
}
