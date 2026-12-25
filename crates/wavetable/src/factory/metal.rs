//! Metal. A wavetable can only hold harmonics, but at bass notes they lie so close together that
//! a few far apart ones, chosen off the usual ratios, ring like a plate or a bell.

use super::sound::*;
use super::{recipe, Recipe};

pub const ALL: &[Recipe] = &[
    recipe("Metal", "metal_fm", "Metal FM", 96, metal_fm),
    recipe("Metal", "bell_fm", "Bell FM", 96, bell_fm),
    recipe("Metal", "clang", "Clang", 96, clang),
    recipe("Metal", "gong", "Gong", 128, gong),
    recipe("Metal", "tin", "Tin", 96, tin),
    recipe("Metal", "scrape", "Scrape", 96, scrape),
    recipe("Metal", "ring_mod", "Ring Modulator", 96, ring_mod),
];

/// Sine `carrier` (a harmonic) modulated by sine `modulator`.
fn pair(carrier: f64, modulator: f64, index: f64) -> impl Fn(f64) -> f64 {
    move |p| sine(carrier * p + index / std::f64::consts::TAU * sine(modulator * p))
}

fn metal_fm(t: f64) -> Sound {
    let (a, b) = (pair(5.0, 7.0, 0.3 + 6.0 * t), pair(8.0, 13.0, 0.2 + 4.0 * ease(t)));
    Sound::draw(|p| a(p) + 0.8 * b(p)).bass(0.6)
}

fn bell_fm(t: f64) -> Sound {
    let (a, b, c) = (pair(7.0, 10.0, 3.5 * arch(t) + 0.4), pair(19.0, 27.0, 0.3 + 2.5 * t), pair(2.0, 5.0, 1.2 * (1.0 - t)));
    Sound::draw(|p| a(p) + 0.6 * b(p) + 0.7 * c(p)).bass(0.5)
}

/// Struck pipe: a dense modulator, its index falling as a hammer blow would.
fn clang(t: f64) -> Sound {
    let index = 9.0 * (1.0 - t).powf(1.5) + 0.3;
    let (a, b) = (pair(11.0, 3.0, index), pair(17.0, 29.0, 0.4 * index));
    Sound::draw(|p| a(p) + 0.7 * b(p)).drive(1.5).bass(0.5)
}

/// Sixty partials, each swelling and fading on its own.
fn gong(t: f64) -> Sound {
    shimmer(t, 0.21, 1.1, 1)
}

/// The same idea, high and thin.
fn tin(t: f64) -> Sound {
    let centre = slide(1400.0, 3800.0, arch(t));
    shimmer(t, 0.3, 0.3, 7).peaks(0.4, &[Peak(centre, 16.0, 5.0), Peak(centre * 1.83, 14.0, 7.0)]).bass(0.4)
}

/// `density`: the share of harmonics that sound. `fall`: how fast higher ones get quieter.
fn shimmer(t: f64, density: f64, fall: f64, seed: u64) -> Sound {
    Sound::harmonics(|h| {
        if h < 3 || h > 260 || dice(h, seed) > density {
            return (0.0, 0.0);
        }
        let speed = 1.0 + (dice(h, seed + 1) * 5.0).floor();
        let swell = 0.5 + 0.5 * sine(speed * t + dice(h, seed + 2));
        (swell * swell * (h as f64).powf(-fall), dice(h, seed + 3))
    })
    .bass(0.5)
}

/// Noise frozen into a cycle, seen through a narrow moving slot.
fn scrape(t: f64) -> Sound {
    let f = slide(500.0, 5200.0, t);
    let noise = Sound::harmonics(|h| ((0.2 + dice(h, 11)) / (h as f64).powf(0.4), dice(h, 12)));
    noise.peaks(0.06, &[Peak(f, 18.0, 6.0), Peak(f * 1.41, 16.0, 9.0), Peak(f * 0.53, 12.0, 6.0)]).drive(2.0).bass(0.5)
}

/// A saw times a sine that climbs from harmonic to harmonic: its spectrum mirrored around a
/// moving centre.
fn ring_mod(t: f64) -> Sound {
    let centre = slide(3.0, 64.0, t);
    let lines = Sound::harmonics(|h| (bell((h as f64 - centre) / (0.6 + 0.12 * centre)), 0.25));
    let mut body = Sound::silent().plus(lines.clone(), 0.4);
    // Every line gets sidebands at odd distances, falling off like the harmonics of a square.
    let square = |p: f64| if p < 0.5 { 1.0 } else { -1.0 };
    body = body.plus(lines.times(|p| square((3.0 * p).fract())), 1.0);
    body.bass(0.5)
}
