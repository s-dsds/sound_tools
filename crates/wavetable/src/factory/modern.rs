//! Tables for the clean sounds: the same mouths and metals without any overdrive of their own.
//! What lies between the peaks stays quiet, so that a filter and a distortion after them have
//! something to work with, and the grit is the player's to add.

use super::sound::*;
use super::{recipe, Recipe};

pub const ALL: &[Recipe] = &[
    recipe("Clean", "yoi_wide", "Wide Yoi", 64, yoi_wide),
    recipe("Clean", "yah_tight", "Tight Yah", 64, yah_tight),
    recipe("Clean", "talk_robot", "Comb Talk", 64, talk_robot),
    recipe("Clean", "metal_plate", "Metal Plate", 64, metal_plate),
    recipe("Clean", "reese_still", "Still Reese", 64, reese_still),
    recipe("Clean", "square_hollow", "Hollow Square", 64, square_hollow),
];

/// A mouth in front of a wave: three peaks on what is left of the wave itself, and above `top`
/// less and less.
fn throat(source: Sound, f: [f64; 3], gains: [f64; 3], top: f64) -> Sound {
    let peaks = [Peak(f[0], gains[0], 4.0), Peak(f[1], gains[1], 6.0), Peak(f[2], gains[2], 7.0)];
    source.tilt(1.0).peaks(0.35, &peaks).low(top, 0.7).bass(0.75)
}

/// "Yoi" with a big mouth: dark while it is shut at both ends.
fn yoi_wide(t: f64) -> Sound {
    let f = [track(&[300.0, 750.0, 350.0], t), track(&[800.0, 1900.0, 2400.0], t), 2900.0];
    let open = arch(t);
    let top = slide(1300.0, 9000.0, open) * slide(1.0, 1.6, t);
    throat(Sound::saw(), f, [15.0, 13.0 + 3.0 * open, 6.0 + 6.0 * open], top)
}

/// "Yah" through the teeth: the whole mouth 12 dB down but for its two peaks.
fn yah_tight(t: f64) -> Sound {
    let f = [slide(420.0, 700.0, ease(t)), slide(2300.0, 1450.0, ease(t)), 2700.0];
    let peaks = [Peak(f[0], 14.0, 7.0), Peak(f[1], 17.0, 9.0), Peak(f[2], 6.0, 6.0)];
    Sound::saw().tilt(1.0).peaks(db(-12.0), &peaks).low(slide(2200.0, 8000.0, t), 0.7).bass(0.75)
}

/// Five vowels, sung by every third harmonic louder than the two between.
fn talk_robot(t: f64) -> Sound {
    let f = [
        track(&[730.0, 530.0, 290.0, 500.0, 320.0], t),
        track(&[1150.0, 1850.0, 2300.0, 850.0, 650.0], t),
        track(&[2600.0, 2500.0, 3000.0, 2450.0, 2300.0], t),
    ];
    let comb = Sound::harmonics(|h| (if h % 3 == 0 { 1.0 } else { 0.3 } / h as f64, 0.0));
    throat(comb, f, [14.0, 15.0, 9.0], 7000.0)
}

/// A struck plate: four groups of partials, around the 7th, 11th, 17th and 23rd, that slide up by
/// a fifth, each at a speed of its own.
fn metal_plate(t: f64) -> Sound {
    let groups = [(7.0, 1.0, 1.9), (11.0, 0.9, 1.6), (17.0, 0.7, 1.45), (23.0, 0.55, 1.7)];
    Sound::harmonics(|h| {
        let n = h as f64;
        let weight: f64 = groups.iter().map(|(at, gain, up)| gain * bell((n / slide(*at, at * up, t)).log2() / 0.09)).sum();
        ((weight + 0.25 / n) / n.sqrt(), 0.0)
    })
    .bass(0.75)
}

/// Three saws that stand side by side, 0, 0.31 and 0.63 of a cycle apart, and turn against each
/// other once: a reese that only moves when it is moved.
fn reese_still(t: f64) -> Sound {
    let copies = [(0.0, 0.0), (0.31, 1.0), (0.63, -1.0)];
    copies.iter().fold(Sound::silent(), |s, (offset, way)| {
        let part = |h: usize| {
            // The high harmonics turn no faster than the eighth, or no ear could follow.
            let turns = if h <= 8 { h } else { 4 + h % 5 } as f64;
            // The fundamental hardly takes part: the low end stands still.
            let gain = if h == 1 && *way != 0.0 { 0.15 } else { 1.0 };
            (gain / h as f64, h as f64 * offset + way * turns * t)
        };
        s.plus(Sound::harmonics(part), 1.0)
    })
    .even()
}

/// A square with a gap an octave wide that travels up through it.
fn square_hollow(t: f64) -> Sound {
    let gap = slide(220.0, 3500.0, t);
    let square = Sound::harmonics(|h| (if h % 2 == 1 { 1.0 / h as f64 } else { 0.0 }, 0.0));
    square.tilt(1.0).dip(gap, 0.5, 0.97).peaks(1.0, &[Peak(gap * 1.9, 9.0, 5.0)]).low(9000.0, 0.7).bass(0.75)
}
