//! The tone generator of the tonewheel organ.
//!
//! One motor turns twelve pairs of gears, one for each note, and those turn steel wheels with 2 to
//! 192 bumps in front of magnetic pickups. So every tone there is runs all the time and all of them
//! stay in step for ever, whatever is played; a key only connects nine of them to nine busbars.
//!
//! The facts: a main shaft at 20 turns a second and the numbers of teeth are those of the console
//! organs for 60 Hz mains (US patent 1,956,350, and the service manual of the time). Tuning, the
//! nearly square lowest octave and the semitones of the drawbars as in Werner and Abel, "Modal
//! Processor Effects Inspired by Hammond Tonewheel Organs", Applied Sciences 6(7), 2016. Steady
//! additive tones with a small crosstalk are the model of Pekonen, Pihlajamaki and Valimaki,
//! "Computationally Efficient Hammond Organ Synthesis", DAFx-11.

use crate::params::BARS;

/// Wheels that make a tone.
pub const WHEELS: usize = 91;
/// The MIDI key whose 8' tone is the lowest wheel (C1), and the lowest key of the manual (C2).
pub const LOWEST: i32 = 24;
pub const MANUAL: i32 = 36;

/// Semitones of each drawbar over the 8' one.
pub const FOOTAGES: [i32; BARS] = [-12, 7, 0, 12, 19, 24, 28, 31, 36];

/// Turns of the main shaft in a second.
const SHAFT: f64 = 20.0;
/// Teeth of the driving and the driven gear, from C to B.
const GEARS: [(f64, f64); 12] = [
    (85.0, 104.0), (71.0, 82.0), (67.0, 73.0), (105.0, 108.0), (103.0, 100.0), (84.0, 77.0),
    (74.0, 64.0), (98.0, 80.0), (96.0, 74.0), (88.0, 64.0), (67.0, 46.0), (108.0, 70.0),
];

/// Pitch of a wheel (0 is the lowest) in Hz.
pub fn frequency(wheel: usize) -> f64 {
    let (note, octave) = (wheel % 12, wheel / 12);
    // There is no wheel with 256 bumps: the top seven have 192, on the gears of the note a fifth lower.
    let (note, bumps) = if octave < 7 { (note, 2 << octave) } else { (note + 5, 192) };
    let (driving, driven) = GEARS[note.min(11)];
    SHAFT * driving / driven * f64::from(bumps)
}

/// The wheel a key reaches through a drawbar.
///
/// Where the generator ends, the wiring goes back an octave: at the top over the 91st wheel, at the
/// bottom of the manual under the 13th. The twelve lowest are there for the pedals; keys under the
/// manual, which the instrument does not have, play them.
pub fn wheel_of(key: u8, bar: usize) -> usize {
    let key = i32::from(key);
    let lowest = if key >= MANUAL { MANUAL - LOWEST } else { 0 };
    let mut wheel = key - LOWEST + FOOTAGES[bar];
    while wheel < lowest {
        wheel += 12;
    }
    while wheel >= WHEELS as i32 {
        wheel -= 12;
    }
    wheel as usize
}

/// How loud a drawbar is, 0..=8: three decibels a step, and nothing at 0.
pub fn bar_level(step: f32) -> f32 {
    if step < 0.5 {
        0.0
    } else {
        crate::glide::from_db(-3.0 * (8.0 - step))
    }
}

/// How loud a wheel is: the filters behind the pickups take a little off the highest.
pub(crate) fn wheel_level(wheel: usize) -> f32 {
    let octaves = (wheel as f32 - 48.0) / 12.0;
    crate::glide::from_db(-1.1 * octaves.max(0.0))
}

/// The harmonics of a wheel: the lowest twelve are cut nearly square, and the pickups of the
/// others bend a sine by very little.
pub(crate) fn harmonics(wheel: usize) -> &'static [(usize, f32)] {
    if wheel < 12 {
        &[(1, 1.0), (3, 0.333), (5, 0.2)]
    } else {
        &[(1, 1.0), (2, 0.014), (3, 0.007)]
    }
}

/// The wheels heard behind `wheel`, and how much of each at full leakage: the one that shares its
/// shaft, four octaves away, and the neighbours in the wiring.
pub(crate) fn neighbours(wheel: usize) -> [(usize, f32); 4] {
    let other = if wheel >= 48 { wheel - 48 } else { (wheel + 48).min(WHEELS - 1) };
    let down = |n: usize| wheel.saturating_sub(n);
    let up = |n: usize| (wheel + n).min(WHEELS - 1);
    [(other, 0.05), (up(1), 0.022), (down(1), 0.022), (up(7), 0.03)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gears_are_within_two_cents_of_equal_temperament() {
        for wheel in 0..WHEELS {
            let equal = 440.0 * ((wheel as f64 - 45.0) / 12.0).exp2();
            let cents = 1200.0 * (frequency(wheel) / equal).log2();
            assert!(cents.abs() < 2.0, "wheel {wheel}: {cents} cents");
        }
        assert_eq!(frequency(45), 440.0, "the A is exact: 88 to 64 teeth, 16 bumps");
    }

    #[test]
    fn the_wiring_goes_back_an_octave_at_both_ends_of_the_manual() {
        // The lowest key: 16' and 8' are the same wheel.
        assert_eq!(wheel_of(36, 0), wheel_of(36, 2));
        assert_eq!(wheel_of(47, 0), wheel_of(47, 2));
        assert_eq!(wheel_of(48, 0), wheel_of(48, 2) - 12, "from the second octave on the 16' is there");
        // The highest key, C7: 1' would be wheel 108, two octaves too high.
        assert_eq!(wheel_of(96, 2), 72);
        assert_eq!(wheel_of(96, 8), 84);
        assert_eq!(wheel_of(96, 5), 84);
        assert_eq!(wheel_of(96, 4), 79, "2 2/3' goes back too");
        // Where the 1' drawbar goes back for the first time.
        assert_eq!((wheel_of(78, 8), wheel_of(79, 8)), (90, 79));
        // Pedal wheels for the keys under the manual.
        assert_eq!(wheel_of(35, 2), 11);
        for key in 0..128 {
            for bar in 0..BARS {
                assert!(wheel_of(key, bar) < WHEELS);
            }
        }
    }
}
