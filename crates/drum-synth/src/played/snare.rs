//! The snare drum.

use super::brush::Brush;
use super::contact::Hitter;
use super::drum::{Drum, Playing};
use super::heads::{Build, Head, Near};
use super::specs::snare::*;
use super::{aim, blend, firm, gains, mix, speed, Rig};
use crate::dsp::Rng;
use crate::voice::Strike;
use crate::SOUND_PARAMS;

/// What a shell adds: Hz, seconds, level; first of wood, then of metal.
const SHELL_WOOD: [(f32, f32, f32); 6] =
    [(410.0, 0.05, 0.5), (655.0, 0.04, 0.5), (960.0, 0.035, 0.5), (1370.0, 0.03, 0.4), (1900.0, 0.025, 0.4), (2650.0, 0.02, 0.3)];
const SHELL_METAL: [(f32, f32, f32); 6] =
    [(520.0, 0.2, 0.5), (893.0, 0.35, 0.6), (1420.0, 0.4, 0.6), (2110.0, 0.35, 0.5), (3080.0, 0.28, 0.45), (4350.0, 0.2, 0.4)];

/// The shell's modes, `metal` of the way from wood to metal, `up` times as high.
pub fn shell(metal: f32, up: f32) -> [(f32, f32, f32); 6] {
    std::array::from_fn(|i| {
        let (w, m) = (SHELL_WOOD[i], SHELL_METAL[i]);
        (blend(w.0, m.0, metal) * up, blend(w.1, m.1, metal), mix(w.2, m.2, metal))
    })
}

/// The part of the stick that lands on the hoop, and when, for a blow that lands there too.
pub fn on_the_hoop(rim: f32, with: &Hitter, rng: &mut Rng) -> Option<(Hitter, f32)> {
    let what = Hitter { mass: 0.012, spring: 2.0e6, hardening: 5.0e10, loss: 0.05, speed: with.speed * rim, press: 0.0, hold: 0.0 };
    (rim > 0.01).then(|| (what, 0.0006 * rng.unit()))
}

pub fn start(rig: &mut Rig, v: &[f32; SOUND_PARAMS], strike: &Strike, rng: &mut Rng) -> Drum {
    let pitch = strike.pitch as f32;
    let hz = 168.0 * pitch;
    let top = Head { weight: 0.36, hz, decay: v[DECAY], dull: 0.0055, muffle: v[MUFFLE] };
    let bottom = Head { weight: 0.11, hz: 210.0 * blend(0.75, 1.5, v[BOTTOM]) * pitch.powf(0.7), decay: v[DECAY] * 1.25, dull: 0.006, muffle: 0.02 };
    let (place, angle) = aim(strike, v[PLACE], rng);
    let hard = v[TIP];
    let firm = firm(strike);
    let mut hitter = Hitter {
        mass: mix(0.02, 0.012, hard),
        spring: firm * blend(6.0e3, 6.0e4, hard),
        hardening: firm * blend(1.0e9, 1.5e10, hard),
        loss: 0.05,
        speed: speed(strike, 7.8),
        press: 0.0,
        hold: 0.0,
    };
    let shell = shell(v[SHELL], 1.0).map(|(hz, s, l)| (hz, s, l * 1.27));
    let with = v[WITH] as usize;
    let dt = (1.0 / rig.sample_rate) as f32;
    let brush = match with {
        1 => {
            // What lands with the wires is their holder, light and soft.
            (hitter.mass, hitter.spring, hitter.hardening) = (0.011, 1.6e4, 5.0e7);
            hitter.speed = speed(strike, 2.6);
            Some(Brush::tapped(speed(strike, 4.0), 1.0 - hard, dt, rng))
        }
        2 => {
            hitter.speed = 0.0;
            // A hard stroke is a fast one, and a fast one a short one.
            Some(Brush::drawn(speed(strike, 2.6), mix(0.42, 0.2, strike.velocity), 1.0 - hard, dt, rng))
        }
        _ => None,
    };
    let build = Build {
        radius: 0.178,
        depth: v[DEPTH] * 0.0254,
        top,
        bottom: Some(bottom),
        closed: 1.0,
        place,
        angle,
        spot: mix(0.006, 0.003, hard),
        top_modes: 88,
        bottom_modes: 96,
        hoop: 0.5,
        near: Near { top: 1.0, bottom: 0.5, spot: 0.11, out: 0.71, up: 0.045, way: 2.8, presence: (1000.0, 1.0) },
        stick: if with == 0 { 22.0 } else { 0.0 },
        knock: 0.08,
        shell: &shell,
        air: None,
        brush: with > 0,
        stands: rig.stay.is_some(),
    };
    let play = Playing {
        hitter,
        rim: if with == 0 { on_the_hoop(v[RIM], &hitter, rng) } else { None },
        brush,
        wires: Some((v[WIRES], v[STRAINER], pitch)),
        stretch: 5.6 * v[BEND],
        tick: if with == 0 { -(6.0 + 20.0 * hard) * (1.0 - v[RIM]) * firm } else { 0.0 },
        sudden: (4000.0, 9000.0),
        gain: gains([-1.5, 6.0, 12.0][with.min(2)]),
        mic: v[MIC],
        drive: v[DRIVE],
    };
    Drum::start(rig, &build, &play, rng)
}
