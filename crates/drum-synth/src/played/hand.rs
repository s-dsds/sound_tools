//! Drums played with the hands: congas, bongos and the big low ones. Thick hide on a shell that is
//! open below, and four ways to strike it.

use super::contact::Hitter;
use super::drum::{Drum, Playing};
use super::heads::{Build, Head, Near};
use super::specs::hand::*;
use super::{aim, blend, gains, mix, speed, Rig};
use crate::dsp::Rng;
use crate::voice::Strike;
use crate::SOUND_PARAMS;

/// What the hand does: kilograms that land, newtons per metre, how that grows, metres per second,
/// newtons that stay on it and for how long, how wide it is (metres), and where it lands against
/// where the Place control says.
struct Stroke {
    hand: Hitter,
    wide: f32,
    out: f32,
}

const fn stroke(mass: f32, spring: f32, hardening: f32, speed: f32, press: f32, hold: f32, wide: f32, out: f32) -> Stroke {
    Stroke { hand: Hitter { mass, spring, hardening, loss: 0.15, speed, press, hold }, wide, out }
}

const STROKES: [Stroke; 4] = [
    // Open: the fingers fall on it near the edge and jump off.
    stroke(0.05, 3.0e4, 3.0e8, 3.6, 0.0, 0.0, 0.016, 1.0),
    // Slap: the finger tips snap on it, light, hard, and stay a moment.
    stroke(0.016, 2.5e5, 8.0e9, 7.5, 3.0, 0.05, 0.006, 1.0),
    // Bass: the palm in the middle.
    stroke(0.22, 1.2e4, 5.0e7, 2.6, 0.0, 0.0, 0.04, 0.12),
    // Muted: the fingers stay.
    stroke(0.05, 3.0e4, 2.0e8, 3.2, 22.0, 0.2, 0.02, 0.9),
];

pub fn start(rig: &mut Rig, v: &[f32; SOUND_PARAMS], strike: &Strike, rng: &mut Rng) -> Drum {
    let inches = v[SIZE];
    let pitch = strike.pitch as f32;
    let skin = v[SKIN];
    let hz = 205.0 * (11.0 / inches).powf(1.45) * pitch;
    let top = Head { weight: blend(1.6, 0.5, skin), hz, decay: v[DECAY], dull: blend(0.012, 0.0035, skin), muffle: 0.12 * (1.0 - skin) };
    let s = &STROKES[(v[STROKE] as usize).min(3)];
    let (place, angle) = aim(strike, v[PLACE] * s.out, rng);
    let hitter = Hitter { speed: speed(strike, s.hand.speed), press: s.hand.press * (0.3 + 0.7 * strike.velocity), ..s.hand };
    let build = Build {
        radius: inches * 0.0127,
        depth: 0.7,
        top,
        bottom: None,
        closed: 0.0,
        place,
        angle,
        spot: s.wide,
        top_modes: 96,
        bottom_modes: 0,
        hoop: 0.0,
        near: Near { top: 1.0, bottom: 0.0, spot: 0.25, out: 0.7, up: 0.06, way: 2.4, presence: (1.0e3, 1.0) },
        stick: 0.0,
        knock: 0.04,
        shell: &[(430.0, 0.05, 0.6), (760.0, 0.04, 0.5), (1240.0, 0.03, 0.4)],
        air: (v[AIR] > 0.01).then(|| (82.0 * (11.0 / inches).powf(0.6) * pitch.sqrt(), 0.32, mix(0.0, 1.0, v[AIR]))),
        brush: false,
        stands: rig.stay.is_some(),
    };
    let play = Playing {
        hitter,
        rim: None,
        brush: None,
        wires: None,
        stretch: 5.0 * v[BEND],
        tick: 0.0,
        sudden: (2000.0, 6000.0),
        gain: gains(9.9),
        mic: v[MIC],
        drive: v[DRIVE],
    };
    Drum::start(rig, &build, &play, rng)
}
