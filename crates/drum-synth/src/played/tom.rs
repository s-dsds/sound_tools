//! Toms and timbales.

use super::contact::Hitter;
use super::drum::{Drum, Playing};
use super::heads::{Build, Head, Near};
use super::snare::{on_the_hoop, shell};
use super::specs::tom::*;
use super::{aim, blend, firm, gains, mix, speed, Rig};
use crate::dsp::Rng;
use crate::voice::Strike;
use crate::SOUND_PARAMS;

pub fn start(rig: &mut Rig, v: &[f32; SOUND_PARAMS], strike: &Strike, rng: &mut Rng) -> Drum {
    let inches = v[SIZE];
    let pitch = strike.pitch as f32;
    let hz = 104.0 * (13.0 / inches).powf(1.05) * pitch;
    let top = Head { weight: 0.4, hz, decay: v[DECAY], dull: 0.0029, muffle: 0.65 * v[MUFFLE] };
    let below = v[BOTTOM];
    let (place, angle) = aim(strike, v[PLACE], rng);
    // From a felt mallet over a fat wooden tip to a thin one.
    let hard = v[TIP].powf(0.7);
    let firm = firm(strike);
    let hitter = Hitter {
        // A small drum is played with less of the arm: a heavy stick would stay on its light head
        // and choke it.
        mass: mix(0.026, 0.011, hard) * (inches / 13.0).powf(1.8).min(1.2),
        spring: firm * blend(2.5e4, 1.2e6, hard),
        hardening: firm * blend(1.0e8, 2.0e10, hard),
        loss: 0.06,
        speed: speed(strike, 7.0),
        press: 0.0,
        hold: 0.0,
    };
    let shell = shell(v[SHELL], 14.0 / inches).map(|(hz, s, l)| (hz, s, mix(3.8, 1.3, v[SHELL]) * l));
    // Metres of skin under the stick: a fat tip lands on more of it.
    let spot = mix(0.0156, 0.0039, hard);
    let build = Build {
        radius: inches * 0.0127,
        depth: inches * 0.0254 * if inches > 14.5 { 1.0 } else { 0.72 },
        top,
        bottom: (below > 0.08).then_some(Head { weight: 0.27, hz: hz * mix(0.9, 1.12, below), decay: v[DECAY] * 1.3, dull: 0.004, muffle: 0.2 * v[MUFFLE] }),
        closed: below,
        place,
        angle,
        spot,
        top_modes: 96,
        bottom_modes: 0,
        hoop: 0.4,
        near: Near { top: 1.0, bottom: 0.13, spot: 0.45 * firm * (0.0085 / spot).powi(2), out: 0.78, up: 0.045, way: 2.8, presence: (135.0, 7.5) },
        stick: 40.0,
        knock: 1.0,
        shell: &shell,
        air: None,
        brush: false,
    };
    let play = Playing {
        hitter,
        rim: on_the_hoop(v[RIM], &hitter, rng),
        brush: None,
        wires: None,
        stretch: 6.0 * v[BEND],
        tick: 0.0,
        sudden: (700.0, 4000.0),
        gain: gains(-1.1),
        mic: v[MIC],
        drive: v[DRIVE],
    };
    Drum::start(rig, &build, &play, rng)
}
