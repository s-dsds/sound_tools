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
    let top = Head { weight: 0.4, hz, decay: v[DECAY], dull: 0.0017, muffle: 0.65 * v[MUFFLE] };
    let below = v[BOTTOM];
    let (place, angle) = aim(strike, v[PLACE], rng);
    // From a felt mallet over a fat wooden tip to a thin one.
    let hard = v[TIP].powf(0.7);
    let firm = firm(strike);
    let hitter = Hitter {
        // A small drum is played with less of the arm: a heavy stick would stay on its light head
        // and choke it.
        mass: mix(0.026, 0.011, hard) * (inches / 13.0).powf(1.8).min(1.2),
        spring: firm * blend(3.6e3, 1.8e5, hard),
        hardening: firm * blend(1.4e8, 2.8e10, hard),
        loss: 0.06,
        speed: speed(strike, 7.0),
        press: 0.0,
        hold: 0.0,
    };
    let shell = shell(v[SHELL], 14.0 / inches).map(|(hz, s, l)| (hz, s, mix(2.8, 0.8, v[SHELL]) * l));
    // Metres of skin under the stick: a fat tip lands on more of it.
    let spot = mix(0.0174, 0.0039, hard);
    let build = Build {
        radius: inches * 0.0127,
        depth: inches * 0.0254 * if inches > 14.5 { 1.0 } else { 0.72 },
        top,
        bottom: (below > 0.08).then_some(Head { weight: 0.27, hz: hz * mix(0.9, 1.12, below), decay: v[DECAY] * 1.3, dull: 0.004, muffle: 0.2 * v[MUFFLE] }),
        closed: below,
        place,
        angle,
        spot,
        top_modes: 112,
        bottom_modes: 0,
        hoop: 0.4,
        near: Near { top: 1.0, bottom: 0.02, spot: 0.022 * firm * (0.0085 / spot).powi(2), out: 0.79, up: 0.045, way: 3.0, presence: (290.0, 14.0) },
        stick: 22.0,
        knock: 1.8,
        shell: &shell,
        air: None,
        brush: false,
        stands: rig.stay.is_some(),
    };
    let play = Playing {
        hitter,
        rim: on_the_hoop(0.25 * v[RIM], &hitter, rng),
        brush: None,
        wires: None,
        stretch: 6.0 * v[BEND],
        tick: 0.0,
        sudden: (700.0, 4000.0),
        gain: gains(3.8),
        mic: v[MIC],
        drive: v[DRIVE],
    };
    Drum::start(rig, &build, &play, rng)
}
