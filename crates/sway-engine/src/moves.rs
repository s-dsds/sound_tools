//! Where everything stands at a moment of the movement. A turn runs from 0 to 1 and begins again.

use crate::gain;
use std::f64::consts::TAU;

/// Left and right.
pub const LEFT: usize = 0;
pub const RIGHT: usize = 1;

/// The voices of the chorus: ms, place in the turn, side. The right ones wait a little longer: with 7 and 11 ms on
/// both sides all delays meet twice in every turn, and at those moments the sound would fall into the middle.
pub const CHORUS: [(f64, f64, usize); 4] = [(7.0, 0.0, LEFT), (11.0, 0.5, LEFT), (8.1, 0.25, RIGHT), (12.2, 0.75, RIGHT)];
const CHORUS_SWING: f64 = 3.0;

/// The voices of the ensemble, likewise; those on the right follow each other the other way round.
pub const ENSEMBLE: [(f64, f64, usize); 6] = [
    (5.5, 0.0, LEFT), (8.0, 1.0 / 3.0, LEFT), (12.5, 2.0 / 3.0, LEFT),
    (6.4, 0.0, RIGHT), (9.3, 2.0 / 3.0, RIGHT), (11.3, 1.0 / 3.0, RIGHT),
];
/// Swing of the slow and the quick movement, ms.
const ENSEMBLE_SWING: [f64; 2] = [2.2, 0.18];
/// The quick one turns so many times as fast, but never faster than this many Hz.
const QUICK: f64 = 5.8 / 0.6;
const QUICKEST: f64 = 7.5;

/// Octaves of a sweep to each side at full depth.
const SWEEP: f64 = 2.0;
/// The all-passes go no further, Hz.
const LOWEST: f64 = 40.0;
const HIGHEST: f64 = 16_000.0;

/// Delays of the flanger, ms: the shortest, the longest, that of the dry sound when it goes through zero, and how far
/// it then swings to each side.
pub const FLANGER: [f64; 2] = [0.3, 8.0];
pub const ZERO: f64 = 1.5;
const THROUGH: f64 = 1.2;

/// The longest delay of all, seconds.
pub const LONGEST: f64 = 0.0165;

/// The rotor: distance as a delay and its swing (ms), half of the swing of the levels of horn and drum and of the
/// top of the horn (dB), half the angle between the microphones (turns).
pub const ROTOR_WAY: f64 = 1.0;
const ROTOR_SWING: f64 = 0.35;
const HORN: f64 = 2.0;
const DRUM: f64 = 1.5;
const SHELF: f64 = 3.0;
const APART: f64 = 55.0 / 360.0;
/// Hz of horn and drum, slow and fast, and the seconds in which they get most of the way (95 %) from one to the other.
pub const ROTOR_HZ: [[f64; 2]; 2] = [[0.8, 0.7], [6.7, 5.8]];
pub const ROTOR_GLIDE: [f64; 2] = [1.0, 4.0];

fn sine(turn: f64) -> f64 {
    (TAU * turn).sin()
}

/// From -1 to 1 and back in straight lines whose corners are round.
pub fn sweep(turn: f64) -> f64 {
    const ROUND: f64 = 0.95;
    (ROUND * sine(turn)).asin() / ROUND.asin()
}

/// Seconds of the voices.
pub fn chorus(turn: f64, depth: f64) -> [f64; 4] {
    CHORUS.map(|(ms, place, _)| 1e-3 * (ms + CHORUS_SWING * depth * sine(turn + place)))
}

/// Seconds of the voices; `quick` is the turn of the quick movement.
pub fn ensemble(turn: f64, quick: f64, depth: f64) -> [f64; 6] {
    let [far, near] = ENSEMBLE_SWING;
    ENSEMBLE.map(|(ms, place, _)| 1e-3 * (ms + depth * (far * sine(turn + place) + near * sine(quick + place))))
}

/// Hz of the ensemble's quick movement beside a slow one of `rate`.
pub fn quick(rate: f64) -> f64 {
    (rate * QUICK).min(QUICKEST)
}

/// Turns by which the right side is ahead in phaser and flanger.
pub fn ahead(side: usize, width: f64) -> f64 {
    if side == RIGHT { 0.25 * width } else { 0.0 }
}

/// Hz at which each all-pass has turned the sound by a quarter. `middle` in octaves over 1 Hz.
pub fn phaser(turn: f64, depth: f64, middle: f64, width: f64) -> [f64; 2] {
    [LEFT, RIGHT].map(|side| (middle + SWEEP * depth * sweep(turn + ahead(side, width))).exp2().clamp(LOWEST, HIGHEST))
}

/// Seconds behind the dry sound (behind the input, if it does not go through zero). `middle`: where the first notch
/// lies, in octaves over 1 Hz.
pub fn flanger(turn: f64, depth: f64, middle: f64, width: f64, through: bool) -> [f64; 2] {
    [LEFT, RIGHT].map(|side| {
        let sweep = sweep(turn + ahead(side, width));
        if through {
            1e-3 * THROUGH * depth * sweep
        } else {
            let first = middle + SWEEP * depth * sweep;
            (0.5 * (-first).exp2()).clamp(1e-3 * FLANGER[0], 1e-3 * FLANGER[1])
        }
    })
}

/// What one microphone hears of the rotor.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Heard {
    /// Seconds from the horn.
    pub way: f64,
    /// Gains of the horn, of its top, and of the drum.
    pub horn: f64,
    pub top: f64,
    pub drum: f64,
}

/// Where a microphone stands, in turns from the front.
pub fn microphone(side: usize, width: f64) -> f64 {
    if side == LEFT { -APART * width } else { APART * width }
}

/// `horn` and `drum`: their turns. They run against each other.
pub fn rotor(horn: f64, drum: f64, depth: f64, width: f64) -> [Heard; 2] {
    [LEFT, RIGHT].map(|side| {
        let away = microphone(side, width);
        // 1 while it points at the microphone, which is where it is nearest too.
        let (h, d) = ((TAU * (horn - away)).cos(), (TAU * (-drum - away)).cos());
        Heard {
            way: 1e-3 * (ROTOR_WAY - ROTOR_SWING * depth * h),
            horn: gain(HORN * depth * h),
            top: gain(-0.5 * SHELF * depth * (1.0 - h)),
            drum: gain(DRUM * depth * d),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::line::HALF;

    #[test]
    fn no_delay_is_shorter_than_the_kernel_or_longer_than_the_line() {
        let longest = 1e-3 * (CHORUS[3].0 + CHORUS_SWING);
        assert!(longest < LONGEST);
        let shortest = 44_100.0 * 1e-3 * FLANGER[0].min(ZERO - THROUGH).min(ROTOR_WAY - ROTOR_SWING);
        assert!(shortest > HALF as f64);
        for i in 0..1000 {
            let turn = f64::from(i) / 1000.0;
            for d in chorus(turn, 1.0).into_iter().chain(ensemble(turn, 7.0 * turn, 1.0)) {
                assert!((1e-3..LONGEST).contains(&d));
            }
        }
    }

    #[test]
    fn a_sweep_is_nearly_straight_and_has_no_corner() {
        assert!(sweep(0.0).abs() < 1e-12 && (sweep(0.25) - 1.0).abs() < 1e-12 && (sweep(0.75) + 1.0).abs() < 1e-12);
        let step = |t: f64| (sweep(t + 0.001) - sweep(t)) / 0.001;
        assert!((step(0.0) - step(0.1)).abs() < 1.0 && (step(0.2495) - step(0.2505)).abs() < 0.3);
    }
}
