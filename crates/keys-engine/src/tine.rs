//! The tine piano: what its parts measure, and what the pickup makes of a tine that swings past it.
//!
//! **The tine** is a steel rod, 1.5 mm thick and 157 to 18 mm long over 88 keys (Shear and Wright, NIME
//! 2011), clamped at one end. Laser measurements put its overtones at 7.11 and 20.25 times the note (the
//! tuning spring lifts them from the 6.27 and 17.5 of a bare rod): Gabrielli, Cantarini, Castellini and
//! Squartini, JASA 148 (2020) 3052, as quoted by Sonderbo (Aalborg, 2023). They are gone within a second;
//! then the tine swings as a pure sine, and every harmonic one hears is the pickup's.
//!
//! **The hammer** weighs 11 g, has a tip of neoprene, softer in the bass, and strikes at 0.4 of the
//! length in the bass and nearer to the root in the treble. The nearer, the more overtones.
//!
//! **The pickup** is a magnet ground to a blunt wedge inside a coil, facing the tip of the tine. The
//! field in front of an evenly magnetised strip of half width a, at distance d and y off its middle, is
//! B ~ atan((y + a) / d) - atan((y - a) / d). It magnetises the tine; the coil, wound on the same iron,
//! hears that little magnet with the same dependence on the place (reciprocity), so its flux goes with
//! B², and the voltage is the change of flux per second. In the middle of the field a swing to
//! either side weakens it: the octave sounds and the note itself goes. Off to a side the note comes
//! back with every harmonic. That is how the instrument is voiced (Shear, 2011, figures 2.4 and 2.5).

use crate::hammer::Tip;
use crate::keybed::along;
use crate::modes::shape;
use crate::struck::Body;

/// Overtones of the tine against the note.
const RATIOS: [f64; 3] = [1.0, 7.11, 20.25];
/// Half width of the wedge, mm.
pub const FACE: f64 = 0.9;
/// kg per mm of tine.
const LINEAR: f64 = 1.387e-5;

/// Length of the tine of a note, mm: a clamped rod of steel 1.5 mm thick.
pub fn length(hz: f64) -> f64 {
    1000.0 * (1.0593 / hz.clamp(20.0, 9000.0)).sqrt()
}

/// Distance from the face of the magnet to the middle of the tine, mm. Trebles are set closer, as they
/// swing less.
pub fn gap(hz: f64, knob: f64) -> f64 {
    2.0 * along(hz, -0.3).clamp(0.3, 2.2) * 10f64.powf(0.9 * (knob - 0.5))
}

/// How far the resting tine is above the middle of the magnet, mm.
pub fn rest(hz: f64, knob: f64) -> f64 {
    3.0 * along(hz, -0.3).clamp(0.3, 2.2) * knob
}

/// The field at `y` mm off the middle of the magnet, `d` mm away: 0..=1, 1 touching its face.
pub fn field(y: f64, d: f64) -> f64 {
    (2.0 * FACE * d).atan2(d * d + y * y - FACE * FACE) / std::f64::consts::PI
}

/// Voltage of a tine at `y` moving at `v`: the change per second of the field squared.
#[inline(always)]
pub(crate) fn heard(y: f32, v: f32, d: f32) -> f32 {
    const A: f32 = FACE as f32;
    let b = (2.0 * A * d).atan2(d * d + y * y - A * A);
    let slope = d / (d * d + (y + A) * (y + A)) - d / (d * d + (y - A) * (y - A));
    2.0 / (std::f32::consts::PI * std::f32::consts::PI) * b * slope * v
}

/// What evens out the loudness of close and distant pickups, in part: moving one still tells. And of the
/// keys, which a technician does by the distance alone.
pub(crate) fn even(d: f64, hz: f64) -> f32 {
    let key = along(hz, if hz < 261.63 { -0.65 } else { -0.45 });
    (0.7 * (d + FACE).powf(1.6) * key) as f32
}

/// Where the hammer strikes, as a part of the length. `bell` moves it toward the root.
pub fn strike(hz: f64, bell: f64) -> f64 {
    let usual = (0.33 - 0.045 * (hz / 261.63).log2()).clamp(0.2, 0.42);
    usual * (1.36 - 0.9 * bell)
}

pub(crate) fn body(hz: f64, hard: f64, bell: f64, bar: f64) -> Body {
    let place = strike(hz, bell);
    // A clamped bar moves like a quarter of its mass at the tip, in every mode.
    let mass = 0.25 * LINEAR * length(hz);
    let first = shape(0, place);
    // Of the hammer's 11 g only a part meets the tine before it flies on: were it all, a soft blow would
    // stay on the tine for half a swing and put it out again. A finger gives every tine about the
    // same speed at its tip, less in the bass, where it swings furthest.
    let usual = shape(0, strike(hz, 0.4));
    let heavy = (0.4 * mass / usual.powi(2)).min(0.011);
    let speed = usual / 0.165 * along(hz, 0.35).clamp(0.35, 1.0);
    let stay = 0.45e-3 * along(hz, -0.75) * 4f64.powf(0.5 - hard);
    Body {
        hz: [hz, hz * RATIOS[1], hz * RATIOS[2], hz - (0.35 + 0.0016 * hz).min(2.2)],
        ring: [
            9.0 * along(hz, -0.45).min(2.6) * (0.7 + 0.6 * bar),
            0.65 * along(hz, -0.4),
            0.16 * along(hz, -0.4),
            4.0 * along(hz, -0.45),
        ],
        // The heavy bar of the fork leans on the tine near its own pitch: part of the blow comes back
        // through it, a hair off the note, and the sound blooms and breathes.
        struck: [first, shape(1, place), shape(2, place), 0.16 * bar * first],
        mass,
        tip: Tip { mass: heavy, power: 2.2, stay, against: mass / first.powi(2), speed: 1000.0 * speed, loss: 0.35 },
        speed,
        damped: 0.11 * along(hz, -0.35).clamp(0.4, 2.5),
        lean: 0.10 * along(hz, -0.3),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tines_are_as_long_as_the_real_ones() {
        // 157 mm in the bass and 18 mm at the top of 88 keys, tuning springs left out.
        assert!((length(41.2) - 160.0).abs() < 5.0 && (length(3520.0) - 17.5).abs() < 1.5);
    }

    #[test]
    fn the_voltage_is_the_change_of_the_squared_field() {
        for d in [0.6, 2.0, 5.0] {
            for y in [-4.0, -1.0, 0.0, 0.3, 2.0] {
                let e = 1e-4;
                let slope = (field(y + e, d).powi(2) - field(y - e, d).powi(2)) / (2.0 * e);
                assert!((f64::from(heard(y as f32, 1.0, d as f32)) - slope).abs() < 1e-4, "{y} {d}");
            }
        }
        assert!((field(0.0, 1e-6) - 1.0).abs() < 1e-3 && field(0.0, 3.0) > 2.0 * field(5.0, 3.0));
    }
}
