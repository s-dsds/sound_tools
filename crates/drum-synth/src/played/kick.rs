//! The kick: a large drum, a pedal and what was put in the shell to keep it quiet.

use super::contact::Hitter;
use super::drum::{Drum, Playing};
use super::heads::{Build, Head, Near};
use super::specs::kick::*;
use super::{aim, blend, gains, mix, speed, Rig};
use crate::dsp::Rng;
use crate::voice::Strike;
use crate::SOUND_PARAMS;

pub fn start(rig: &mut Rig, v: &[f32; SOUND_PARAMS], strike: &Strike, rng: &mut Rng) -> Drum {
    let inches = v[SIZE];
    let radius = inches * 0.0127;
    let pitch = strike.pitch as f32;
    let hz = 54.0 * (22.0 / inches).powf(0.9) * pitch;
    let top = Head { weight: 0.5, hz, decay: v[DECAY], dull: 0.012, muffle: 0.6 * v[MUFFLE] };
    let front = v[FRONT];
    let (place, angle) = aim(strike, v[PLACE], rng);
    let soft = 1.0 - v[BEATER];
    let hitter = Hitter {
        mass: 0.095 * mix(0.85, 1.2, soft),
        spring: blend(3.0e6, 22000.0, soft),
        hardening: blend(3.0e10, 3e8, soft),
        loss: mix(0.04, 0.16, soft),
        speed: speed(strike, 3.3),
        press: 85.0 * v[BURY] * (0.08 + 0.92 * strike.velocity),
        hold: 0.25 * v[BURY],
    };
    // The air in the shell sloshes across and along it; a pillow takes most of that.
    let up = 22.0 / inches * pitch.sqrt();
    let inside = 0.45 * (1.0 - 0.6 * v[MUFFLE]) * (0.6 + 0.4 * front);
    let long = 0.15 - 0.09 * v[MUFFLE];
    let shell = [(205.0, 0.9), (292.0, 1.0), (412.0, 1.0), (505.0, 0.9), (690.0, 0.8), (860.0, 0.7), (1130.0, 0.6), (1480.0, 0.5)]
        .map(|(hz, level)| (hz * up, long * (400.0f32 / hz).powf(0.4), level * inside));
    let build = Build {
        radius,
        depth: 0.38,
        top,
        bottom: (front > 0.08).then_some(Head { weight: 0.32, hz: hz * 1.0, decay: v[DECAY] * 1.2, dull: 0.012, muffle: 0.3 * v[MUFFLE] }),
        closed: front,
        place,
        angle,
        spot: 0.017 * mix(0.75, 1.25, soft),
        top_modes: 96,
        bottom_modes: 0,
        hoop: 0.0,
        near: Near { top: 0.42, bottom: 1.35, spot: 1.4 * v[SLAP], out: 0.35, up: 0.12 },
        shell: &shell,
        air: None,
        brush: false,
    };
    let play = Playing {
        hitter,
        rim: None,
        brush: None,
        wires: None,
        stretch: 2.0 * v[BEND],
        tick: 0.0,
        gain: gains(5.0),
        mic: v[MIC],
        drive: v[DRIVE],
    };
    Drum::start(rig, &build, &play, rng)
}
