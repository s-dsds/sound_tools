//! Things struck that are neither drum nor cymbal: a stick laid across the snare, its rim, two sticks,
//! small percussion of wood and metal, and hands. Each is the notes of the parts that
//! ring, set off by a real knock.

use super::bank::{Heard, Lanes, Mode, LANES};
use super::contact::{Contact, Hitter};
use super::drum::Drive;
use super::specs::stick::*;
use super::{blend, firm, gains, mix, speed, Rig};
use crate::dsp::{Rng, BLOCK, SILENCE};
use crate::voice::{Strike, Var};
use crate::SOUND_PARAMS;
use std::f32::consts::PI;
use std::ops::Range;

/// A part that rings: Hz, seconds, how easily the knock moves it (one over the root of its mass),
/// how loud it is.
type Note = (f32, f32, f32, f32);

/// What is struck: the solid thing, the hollow under it, and the knock.
struct Thing {
    solid: &'static [Note],
    hollow: &'static [Note],
    /// Kilograms, newtons per metre, metres per second.
    mass: f32,
    spring: f32,
    speed: f32,
    /// dB.
    trim: f32,
}

const THINGS: [Thing; 6] = [
    // Side stick: the stick lies on the head and its thick end falls on the hoop. The stick, held at one end, says
    // most; the hoop clicks; the drum answers below.
    Thing {
        solid: &[
            (512.0, 0.050, 5.0, 1.3),
            (1140.0, 0.042, 6.5, 1.0),
            (1690.0, 0.034, 5.0, 1.0),
            (2470.0, 0.028, 5.5, 0.8),
            (3350.0, 0.020, 5.0, 0.4),
            (4720.0, 0.016, 5.0, 0.24),
            (6300.0, 0.012, 4.5, 0.17),
            (8300.0, 0.009, 4.0, 0.14),
        ],
        hollow: &[(196.0, 0.09, 2.6, 0.5), (318.0, 0.075, 3.0, 0.9), (436.0, 0.065, 3.2, 1.2), (640.0, 0.05, 3.0, 1.2), (870.0, 0.04, 2.6, 0.9)],
        mass: 0.026,
        spring: 2.4e6,
        speed: 2.6,
        trim: 29.0,
    },
    // Rim: the hoop and what it is bolted to.
    Thing {
        solid: &[
            (780.0, 0.11, 2.6, 0.6),
            (1310.0, 0.12, 3.2, 0.9),
            (1985.0, 0.10, 3.4, 1.0),
            (2790.0, 0.085, 3.4, 0.9),
            (3740.0, 0.07, 3.2, 0.7),
            (4930.0, 0.05, 3.2, 0.6),
            (6410.0, 0.04, 3.0, 0.5),
            (8120.0, 0.03, 3.0, 0.4),
        ],
        hollow: &[(204.0, 0.10, 1.8, 0.4), (330.0, 0.08, 2.0, 0.6), (468.0, 0.06, 2.0, 0.6)],
        mass: 0.02,
        spring: 2.4e6,
        speed: 3.4,
        trim: 16.0,
    },
    // Two sticks against each other.
    Thing {
        solid: &[
            (905.0, 0.030, 5.0, 0.35),
            (1780.0, 0.034, 7.0, 1.0),
            (1862.0, 0.032, 7.0, 0.9),
            (2960.0, 0.024, 6.0, 0.7),
            (3110.0, 0.022, 6.0, 0.6),
            (4480.0, 0.016, 5.5, 0.5),
            (6250.0, 0.011, 5.0, 0.35),
            (8300.0, 0.008, 4.0, 0.25),
        ],
        hollow: &[(610.0, 0.018, 2.5, 0.5)],
        mass: 0.022,
        spring: 2.0e6,
        speed: 2.6,
        trim: 22.0,
    },
    // Clave: a short bar of very hard wood over a cupped hand. The overtones of a bar are 2.76 and 5.4.
    Thing {
        solid: &[(2380.0, 0.075, 6.0, 1.0), (2510.0, 0.05, 2.5, 0.4), (6480.0, 0.020, 5.0, 0.3), (12_300.0, 0.008, 3.0, 0.12)],
        hollow: &[(1180.0, 0.02, 3.0, 0.7)],
        mass: 0.05,
        spring: 6.0e6,
        speed: 1.8,
        trim: 24.0,
    },
    // Woodblock: a slot of air under a thin lip of wood.
    Thing {
        solid: &[(1015.0, 0.060, 6.0, 0.9), (1870.0, 0.035, 5.0, 0.6), (2690.0, 0.028, 5.0, 0.5), (3980.0, 0.018, 4.5, 0.4), (5620.0, 0.012, 4.0, 0.3)],
        hollow: &[(865.0, 0.045, 5.0, 1.0)],
        mass: 0.018,
        spring: 9.0e5,
        speed: 3.0,
        trim: 29.0,
    },
    // Cowbell: two bent sheets of steel; the two lowest notes are its name, the rest its bite.
    Thing {
        solid: &[
            (558.0, 0.34, 3.4, 0.8),
            (842.0, 0.42, 4.0, 1.0),
            (1372.0, 0.24, 3.2, 0.5),
            (1986.0, 0.22, 3.2, 0.5),
            (2510.0, 0.18, 3.0, 0.45),
            (3270.0, 0.15, 3.0, 0.4),
            (4180.0, 0.12, 2.8, 0.35),
            (5390.0, 0.09, 2.6, 0.3),
            (6890.0, 0.07, 2.4, 0.25),
        ],
        hollow: &[(712.0, 0.05, 2.5, 0.6)],
        mass: 0.024,
        spring: 1.2e6,
        speed: 3.0,
        trim: 22.0,
    },
];

/// Palms of a few people.
const PALMS: usize = 5;

pub struct Knock {
    all: Range<usize>,
    blow: Option<Contact>,
    now: [f32; 3],
    palms: [Option<(Contact, u32)>; PALMS],
    now_palms: [Lanes; 3],
    dt: f32,
    drive: Drive,
}

pub fn start(rig: &mut Rig, v: &[f32; SOUND_PARAMS], strike: &Strike, rng: &mut Rng) -> Knock {
    let kind = v[KIND] as usize;
    let dt = (1.0 / rig.sample_rate) as f32;
    let pitch = strike.pitch as f32;
    let hard = blend(0.12, 8.0, v[HARD]) * firm(strike);
    let first = rig.bank.cut();
    let mut palms = [None; PALMS];
    let mut blow = None;
    if let Some(t) = THINGS.get(kind) {
        let place = (v[PLACE] + 0.05 * strike.var(Var::Position)).clamp(0.0, 1.0);
        for (i, &(hz, seconds, at, loud)) in t.solid.iter().enumerate() {
            // Where it is struck or held favours some notes over others.
            let here = 0.35 + 0.65 * (PI * (i as f32 + 1.0) * mix(0.06, 0.45, place)).sin().abs() * 1.3;
            note(rig, hz * pitch * (1.0 + 0.004 * strike.vary * rng.noise()), seconds * v[DECAY] * mix(0.55, 1.9, v[RING]), at * here, loud, rng);
        }
        for &(hz, seconds, at, loud) in t.hollow {
            note(rig, hz * pitch.sqrt(), seconds * v[DECAY], at, loud * 2.0 * v[HOLLOW], rng);
        }
        let what = Hitter { mass: t.mass, spring: t.spring * hard, hardening: 4.0e4 * t.spring * hard, loss: 0.06, speed: speed(strike, t.speed), press: 0.0, hold: 0.0 };
        let all = first..rig.bank.cut();
        blow = Some(Contact::new(what, rig.bank.give(all), dt));
    } else {
        // Hands: the pocket of air between two palms, wide open to the sides, and the slap of skin.
        for l in 0..LANES * 6 {
            let palm = l % LANES;
            let mine = (palm as f32 * 0.618).fract() - 0.5;
            let hollow = mix(1.5, 0.75, v[HOLLOW]) * pitch;
            let (hz, seconds, loud) = match l / LANES {
                0 => (760.0 * (1.0 + 0.5 * mine) * hollow, 0.016, 1.0),
                1 => (1240.0 * (1.0 - 0.45 * mine) * hollow, 0.013, 0.9),
                2 => (1950.0 * (1.0 + 0.4 * mine), 0.0095, 0.55),
                3 => (3050.0 * (1.0 - 0.4 * mine), 0.007, 0.45),
                4 => (4900.0 * (1.0 + 0.35 * mine), 0.005, 0.35),
                _ => (7600.0 * (1.0 - 0.3 * mine), 0.004, 0.25),
            };
            let hz = hz * (1.0 + 0.06 * rng.noise());
            // Everybody stands somewhere else.
            let pan = (0.5 + 1.3 * mine) * PI * 0.5;
            let n = 1.1e-3 * 2.0 * PI * hz.powf(0.75) * loud;
            rig.bank.add(&Mode {
                hz: f64::from(hz),
                loss: f64::from(6.91 / (seconds * v[DECAY] * mix(0.7, 1.8, v[RING]))),
                at: 0.0,
                tap: 6.0,
                near: n,
                left: 0.09 * n * pan.cos(),
                right: 0.09 * n * pan.sin(),
            });
        }
        for (i, p) in palms.iter_mut().enumerate() {
            let what = Hitter {
                mass: 0.035 * (0.3 * rng.noise()).exp(),
                spring: 1.0e6 * hard * (0.4 * rng.noise()).exp(),
                hardening: 6.0e10 * hard,
                loss: 0.2,
                speed: speed(strike, 1.6) * (0.35 * rng.noise()).exp(),
                press: 0.0,
                hold: 0.0,
            };
            // The first is on time, the others as good as they can.
            let late = if i == 0 { 0.0 } else { 0.003 + 0.02 * mix(1.2, 0.35, v[PLACE]) * rng.unit() };
            *p = Some((Contact::alone(what, dt), (late / dt) as u32));
        }
    }
    let all = first..rig.bank.cut();
    let (near, far) = gains(THINGS.get(kind).map_or(38.0, |t| t.trim));
    rig.bank.scale_heard(near, far);
    rig.mics.start(v[MIC]);
    Knock { now: rig.bank.at_once(all.clone()), now_palms: rig.bank.taps_at_once(all.clone()), all, blow, palms, dt, drive: Drive::new(v[DRIVE]) }
}

fn note(rig: &mut Rig, hz: f32, seconds: f32, at: f32, loud: f32, rng: &mut Rng) {
    // Small things send low notes badly.
    let n = 1.3e-2 * hz * (hz / 1000.0).powf(0.3) * loud;
    let way = if crate::dsp::hash(hz as u32 / 40) & 1 == 0 { 1.0 } else { -1.0 };
    let wide = 0.25 * rng.noise();
    rig.bank.add(&Mode {
        hz: f64::from(hz),
        loss: f64::from(6.91 / seconds.max(0.002)),
        at,
        tap: 0.0,
        near: n * way,
        left: 0.09 * n * way * (1.0 + wide),
        right: 0.09 * n * way * (1.0 - wide),
    });
}

impl Knock {
    pub fn control(&mut self, rig: &mut Rig) -> f32 {
        let mut level = rig.bank.level();
        if self.blow.is_some() || self.palms.iter().any(Option::is_some) {
            level = level.max(1e-2);
        }
        if rig.mics.rings_on(level > SILENCE) {
            level.max(1e-4)
        } else {
            0.0
        }
    }

    pub fn run(&mut self, rig: &mut Rig, left: &mut [f32], right: &mut [f32]) {
        let n = left.len().min(BLOCK);
        let mut heard = Heard::SILENT;
        self.sound(rig, n, &mut [0.0; BLOCK], &mut heard);
        rig.mics.mix(&heard, 0, n, left, right);
        for v in left[..n].iter_mut().chain(right[..n].iter_mut()) {
            *v = self.drive.tick(*v);
        }
    }

    /// What the microphones get in the next `n` frames, added to `heard`; `knock` gets the force itself, newtons.
    pub fn sound(&mut self, rig: &mut Rig, n: usize, knock: &mut [f32; BLOCK], heard: &mut Heard) {
        for i in 0..n {
            let palms = self.palms.iter().any(Option::is_some);
            if self.blow.is_none() && !palms {
                rig.bank.run(self.all.clone(), None, i, n, heard);
                break;
            }
            let mut push = 0.0;
            if let Some(blow) = &mut self.blow {
                let force = blow.step(rig.bank.ahead(self.all.clone()));
                heard.add(i, self.now.map(|w| w * force));
                knock[i] = force;
                push = force * self.dt;
                if blow.over() {
                    self.blow = None;
                }
            }
            let mut taps = [0.0; LANES];
            for (t, palm) in taps.iter_mut().zip(&mut self.palms) {
                match palm {
                    Some((_, wait)) if *wait > 0 => *wait -= 1,
                    Some((blow, _)) => {
                        *t = blow.step_alone();
                        if blow.over() {
                            *palm = None;
                        }
                    }
                    None => {}
                }
            }
            if palms {
                heard.add(i, self.now_palms.map(|w| w.iter().zip(&taps).map(|(w, f)| w * f).sum()));
                taps = taps.map(|f| f * self.dt);
            }
            heard.add(i, rig.bank.step(self.all.clone(), push, &taps));
        }
    }
}
