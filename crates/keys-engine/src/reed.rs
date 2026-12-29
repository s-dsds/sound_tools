//! The reed piano: a flat steel reed that swings through a slot in a charged plate.
//!
//! Reed and plate are a capacitor on 150 to 170 V behind some hundred kilohm (service manual of the
//! instrument). A swinging reed changes the capacitance; the charge can only follow slowly, so the
//! voltage follows the capacitance itself above the corner of that resistor and the few hundred
//! picofarad of all reeds together, between one and two kHz, and its change below. The highs win,
//! which is part of the bite.
//!
//! The capacitance goes with how much of the reed's edge faces the wall of the slot. Level with the
//! plate it is highest, a swing to either side leaves the slot and the octave sounds; the reed is set to
//! a side, and then one half of the swing flattens and the other drops away. At rest nearly a
//! sine, played hard full of even and odd harmonics: Pfeifle, DAFx 2017,
//! and the patents on the instrument, which voice it by that position.
//!
//! The reed carries a drop of solder to tune it, which moves the overtones up from the 6.27 of a bare
//! bar. How far, how long reeds ring and how far they swing are estimates of ours.

use crate::hammer::Tip;
use crate::keybed::along;
use crate::modes::shape;
use crate::struck::Body;

/// Thickness of the plate and of the reed, mm.
pub const PLATE: f64 = 1.5;
pub const REED: f64 = 0.7;

/// Above this many Hz the voltage follows the reed, below it only the reed's speed.
pub(crate) const CORNER: f64 = 1200.0;

/// How much smaller than in the middle everything is around this key.
fn scale(hz: f64) -> f64 {
    along(hz, -0.35).clamp(0.22, 2.0)
}

/// Clear space between reed and slot, mm.
pub fn gap(hz: f64, knob: f64) -> f64 {
    0.55 * scale(hz) * 12f64.powf(knob - 0.5)
}

/// How far the resting reed is above the middle of the plate, mm.
pub fn rest(hz: f64, knob: f64) -> f64 {
    1.6 * scale(hz) * knob
}

/// Capacitance with the reed at `y` mm, 1 for one all in the plate and no gap. The faces overlap by a
/// trapezoid of `y`, whose corners the stray field of the gap `g` rounds off. `s` is the size of
/// plate and reed against those in the middle of the keyboard.
#[inline(always)]
pub(crate) fn facing(y: f32, g: f32, s: f32) -> f32 {
    let (far, near) = (0.5 * (PLATE + REED) as f32 * s, 0.5 * (PLATE - REED) as f32 * s);
    let g2 = g * g;
    let part = |d: f32| ((y + d) * (y + d) + g2).sqrt();
    0.5 * (part(far) + part(-far) - part(near) - part(-near)) / (REED as f32 * s)
}

/// The same for drawing, at a key.
pub fn capacitance(y: f64, gap: f64, hz: f64) -> f64 {
    f64::from(facing(y as f32, gap as f32, size(hz)))
}

pub(crate) fn size(hz: f64) -> f32 {
    scale(hz) as f32
}

/// How much further than usual a blow of `force` (0..=1) swings the reed at this drive: with all of it
/// 2.6 times at full force, as it is at a quarter, and less under that.
pub fn bark(drive: f64, force: f64) -> f64 {
    if drive <= 0.0 { 1.0 } else { 2.6f64.powf(0.5 * drive * (4.0 * force.max(0.08)).log2()) }
}

/// What keeps the voltage of a reed that swings `swing` mm around `rest` as it is when it swings `more`
/// times as far: how steep the capacitance gets on the way, against how steep it would have been.
pub(crate) fn tamed(swing: f64, more: f64, rest: f64, gap: f64, size: f32) -> f64 {
    const POINTS: usize = 24;
    let steepest = |swing: f64| {
        let at = |i: usize| facing((rest + swing * (std::f64::consts::TAU * i as f64 / POINTS as f64).sin()) as f32, gap as f32, size);
        let (mut last, mut most) = (at(0), 0.0f32);
        for i in 1..=POINTS {
            let now = at(i);
            most = most.max((now - last).abs());
            last = now;
        }
        f64::from(most)
    };
    // A reed at rest asks for nothing over nothing.
    let swing = swing.max(1e-3);
    (steepest(swing) / steepest(more * swing).max(1e-9)).clamp(0.1, 10.0)
}

/// Louder close up, but not by all of it.
pub(crate) fn even(gap: f64, hz: f64) -> f32 {
    let key = along(hz, if hz < 261.63 { -0.45 } else { 0.28 });
    ((0.6 + 0.6 * gap / scale(hz)) * key) as f32
}

pub(crate) fn body(hz: f64, hard: f64) -> Body {
    let place = 0.5;
    let mass = 0.25 * 1.1e-3 * along(hz, -0.35).clamp(0.4, 1.8);
    let first = shape(0, place);
    let speed = 0.7 * along(hz, 0.3).clamp(0.4, 1.0);
    let second = 6.27 + 1.1 * along(hz, -0.3).min(2.0);
    Body {
        hz: [hz, hz * second, hz * 2.8 * second, 0.0],
        ring: [5.0 * along(hz, -0.5).min(2.4), 0.45 * along(hz, -0.4), 0.12 * along(hz, -0.4), 1.0],
        struck: [first, shape(1, place), shape(2, place), 0.0],
        mass,
        tip: Tip {
            mass: 0.4 * mass / first.powi(2),
            power: 2.0,
            stay: 0.9e-3 * along(hz, -0.75) * 4f64.powf(0.5 - hard),
            against: mass / first.powi(2),
            speed: 1000.0 * speed,
            loss: 0.45,
        },
        speed,
        damped: 0.09 * along(hz, -0.35).clamp(0.4, 2.5),
        lean: 0.05 * scale(hz),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_capacitance_is_highest_level_with_the_plate_and_falls_to_nothing() {
        let c = |y: f64| capacitance(y, 0.1, 261.63);
        assert!((c(0.0) - 0.98).abs() < 0.04, "{}", c(0.0));
        assert!((c(0.7) - c(-0.7)).abs() < 1e-6);
        assert!(c(0.0) > c(0.6) && c(0.6) > 3.0 * c(1.4) && c(5.0) < 0.01);
        // A wide gap rounds the corners.
        assert!(capacitance(0.0, 1.0, 261.63) < c(0.0) && capacitance(2.0, 1.0, 261.63) > c(2.0));
    }
}
