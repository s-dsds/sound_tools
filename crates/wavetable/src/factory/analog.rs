//! What circuits make: saws, pulses, stacks, sync, a resonant filter.

use super::sound::*;
use super::{recipe, Recipe};

pub const ALL: &[Recipe] = &[
    recipe("Analog", "saw_square", "Saw to Square", 32, saw_square),
    recipe("Analog", "pwm", "Pulse Width", 64, pwm),
    recipe("Analog", "sine_saw", "Sine to Saw", 64, sine_saw),
    recipe("Analog", "sine_square", "Sine to Square", 64, sine_square),
    recipe("Analog", "saw_octaves", "Saw Octaves", 64, saw_octaves),
    recipe("Analog", "saw_fifths", "Saw Fifths", 64, saw_fifths),
    recipe("Analog", "sync_saw", "Sync Saw", 128, sync_saw),
    recipe("Analog", "acid_sweep", "Acid Sweep", 64, acid_sweep),
    recipe("Analog", "hoover", "Hoover", 64, hoover),
];

/// Even harmonics fade out; odd ones stay, so nothing cancels on the way.
fn saw_square(t: f64) -> Sound {
    Sound::harmonics(|h| (if h % 2 == 0 { 1.0 - t } else { 1.0 } / h as f64, 0.0))
}

fn pwm(t: f64) -> Sound {
    Sound::pulse(0.5 - 0.47 * t)
}

/// The harmonics come in one after the other, like a filter opening without resonance.
fn sine_saw(t: f64) -> Sound {
    let open = slide(0.7, 1400.0, t);
    Sound::harmonics(|h| (1.0 / h as f64 / (1.0 + (h as f64 / open).powi(4)), 0.0)).bass(1.0)
}

/// Overdriving a sine: warm at first, a square in the end.
fn sine_square(t: f64) -> Sound {
    let drive = slide(0.4, 60.0, t);
    Sound::draw(|p| (drive * sine(p)).tanh())
}

/// Saws an octave, two and three octaves up join in one by one.
fn saw_octaves(t: f64) -> Sound {
    stack(t, &[2, 4, 8])
}

/// The same with fifths between the octaves: an organ of saws.
fn saw_fifths(t: f64) -> Sound {
    stack(t, &[3, 4, 6, 9, 12])
}

fn stack(t: f64, ratios: &[usize]) -> Sound {
    Sound::harmonics(|h| {
        let upper: f64 = ratios
            .iter()
            .enumerate()
            .filter(|(_, r)| h % **r == 0)
            .map(|(i, r)| ease(t * ratios.len() as f64 - i as f64) * 0.9 * (*r as f64).sqrt())
            .sum();
        ((1.0 + upper) / h as f64, 0.0)
    })
}

/// A slave saw climbing three octaves. The restart is softened so frames mix without buzz.
fn sync_saw(t: f64) -> Sound {
    let ratio = slide(1.0, 8.0, t);
    Sound::draw(|p| {
        let x = (p * ratio).fract();
        let fade = 1.0 - ease((p - 0.9) / 0.1);
        (1.0 - 2.0 * x) * fade
    })
    .gain(|hz| 1.0 / (1.0 + (hz / 9000.0).powi(2)))
    .bass(0.5)
}

/// A saw through a filter that is close to whistling.
fn acid_sweep(t: f64) -> Sound {
    let cut = slide(110.0, 5200.0, t);
    Sound::saw().low(cut, 7.0).low(cut * 1.05, 1.0).drive(2.2).bass(0.8)
}

/// The rave stab: pulses in three octaves whose widths move against each other, over a saw.
fn hoover(t: f64) -> Sound {
    let octave = |ratio: usize, width: f64| {
        Sound::harmonics(|h| {
            let n = h / ratio;
            (if h % ratio == 0 { (std::f64::consts::PI * n as f64 * width).sin() / n as f64 } else { 0.0 }, 0.25)
        })
    };
    Sound::saw()
        .plus(octave(1, 0.5 - 0.45 * t), 1.0)
        .plus(octave(2, 0.06 + 0.44 * t), 1.1)
        .plus(octave(4, 0.5 - 0.4 * arch(t)), 0.9)
        .tilt(1.0)
        .bass(0.7)
}
