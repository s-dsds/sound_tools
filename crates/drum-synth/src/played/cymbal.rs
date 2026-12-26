//! Crash, ride, splash, bell: one plate, one stick, and rivets that dance on it.

use super::bank::{Bank, Heard, Lanes, LANES};
use super::bronze::{self, Plate};
use super::contact::{Contact, Hitter};
use super::drum::Drive;
use super::mics::Thin;
use super::specs::cymbal::*;
use super::{blend, gains, mix, speed, Rig};
use crate::dsp::{hash, Rng, BLOCK, SILENCE};
use crate::voice::{Strike, Var};
use crate::SOUND_PARAMS;
use std::ops::Range;

pub struct Cymbal {
    all: Range<usize>,
    blow: Option<Contact>,
    now: [f32; 3],
    slopes: Lanes,
    stiff: f32,
    most: f32,
    bent: bool,
    rivets: Option<Rivets>,
    dt: f32,
    thin: Thin,
    drive: Drive,
}

/// Rivets sit loose in their holes: thrown up by the metal, they fall back and hit it.
struct Rivets {
    y: Lanes,
    v: Lanes,
    mass: Lanes,
    give: Lanes,
    dt: f32,
}

/// What pulls a rivet back: its weight.
const FALL: f32 = 9.8;

impl Rivets {
    fn new(bank: &Bank, all: Range<usize>, amount: f32, dt: f32, rng: &mut Rng) -> Self {
        let mass = [0; LANES].map(|_| 0.0025 * (0.3 + amount) * (0.7 * rng.noise()).exp());
        Self { y: [0.0; LANES], v: [0.0; LANES], mass, give: bank.taps_give(all), dt }
    }

    /// The pushes on the metal at the eight places, given where it is heading.
    fn step(&mut self, metal: &Lanes) -> Lanes {
        let mut out = [0.0; LANES];
        for l in 0..LANES {
            self.v[l] += FALL * self.dt;
            let next = self.y[l] + self.v[l] * self.dt;
            // Down is positive: it lies on the metal when it is lower than it.
            let deep = next - metal[l];
            if deep > 0.0 {
                let give = self.give[l] + self.dt * self.dt / self.mass[l];
                // Bronze on brass gives half of the speed back, unless there was hardly any.
                let force = (1.0 + 0.45 * (deep / self.dt * 20.0 - 0.2).clamp(0.0, 1.0)) * deep / (give + 1.0 / 3.0e6);
                self.v[l] -= force * self.dt / self.mass[l];
                out[l] = force * self.dt;
            }
            // Its weight at rest bends the metal a little, which is no sound.
            out[l] -= self.mass[l] * FALL * self.dt;
            self.y[l] += self.v[l] * self.dt;
        }
        out
    }
}

pub fn start(rig: &mut Rig, v: &[f32; SOUND_PARAMS], strike: &Strike, rng: &mut Rng) -> Cymbal {
    let radius = v[SIZE] * 0.0127;
    let heavy = v[WEIGHT];
    let tone = v[TONE];
    // From the edge over the bow to the bell.
    let place = v[PLACE] + 0.05 * strike.var(Var::Position);
    let out = (1.0 - 0.86 * place).clamp(0.1, 0.99);
    let edge = (1.0 - 3.5 * place).clamp(0.0, 1.0);
    let tip = v[TIP];
    // The shoulder of the stick lands with a length of soft wood, the tip on a point.
    let shoulder = (1.0 - tip / 0.35).clamp(0.0, 1.0);
    let plate = Plate {
        radius,
        thick: blend(0.00065, 0.0022, heavy) * (radius / 0.22).powf(0.35),
        pitch: strike.pitch as f32,
        dome: 330.0 * (0.22 / radius) * mix(0.8, 1.25, heavy),
        decay: v[DECAY],
        dull: blend(0.00014, 0.09 * 0.00014, tone),
        held: 0.0,
        uneven: v[TRASH],
        // The same cymbal every time, another one for other settings.
        which: hash((v[SIZE] * 8.0) as u32 ^ ((heavy * 50.0) as u32) << 8 ^ ((v[TRASH] * 50.0) as u32) << 16 ^ 10),
        place: out,
        angle: 0.8 * strike.vary * rng.noise(),
        bell: 0.6,
        shine: tone - 0.5,
        modes: 220,
        heard: 1.0,
        spot: 5.0 * mix(1.0, 0.1, shoulder),
        rim: if v[RIVETS] > 0.01 { 1.0 } else { 0.0 },
    };
    let metal = bronze::build(&mut rig.bank, &plate);
    bronze::stick(&mut rig.bank, 30.0 * mix(1.0, 0.15, shoulder), 0.045);
    let all = metal.groups.start..rig.bank.cut();
    let (near, far) = gains(8.6);
    rig.bank.scale_heard(near, far);
    rig.mics.start(v[MIC]);
    let dt = (1.0 / rig.sample_rate) as f32;
    let hitter = Hitter {
        mass: mix(0.011, 0.034, shoulder),
        spring: 0.6 * blend(2.5e5, 4.0e6, tip) * blend(1.0, 0.4, shoulder),
        hardening: 0.46 * blend(4.0e9, 1.0e11, tip) * blend(1.0, 0.2, shoulder),
        loss: 0.05,
        speed: speed(strike, mix(4.0, 7.5, edge)),
        press: 0.0,
        hold: 0.0,
    };
    let now = rig.bank.at_once(all.clone());
    let blow = Contact::new(hitter, rig.bank.give(all.clone()), dt);
    let rivets = (v[RIVETS] > 0.01).then(|| Rivets::new(&rig.bank, all.clone(), v[RIVETS], dt, rng));
    Cymbal {
        now,
        blow: Some(blow),
        slopes: [0.0; LANES],
        stiff: metal.stiff * 10.0 * v[BLOOM] * v[BLOOM],
        most: rig.bank.most_pull(all.clone()),
        bent: v[BLOOM] > 0.01,
        rivets,
        all,
        dt,
        thin: Thin::new(170.0, rig.sample_rate),
        drive: Drive::new(v[DRIVE]),
    }
}

impl Cymbal {
    pub fn control(&mut self, rig: &mut Rig) -> f32 {
        // Once it swings so little that the stretch does nothing any more, it need not be asked.
        let square: f32 = self.slopes.iter().map(|v| v * v).sum();
        if self.blow.is_none() && self.stiff * square < 1e-4 * self.most {
            self.bent = false;
        }
        if self.blow.is_none() && !self.bent && self.rivets.is_none() {
            rig.bank.shed(&mut self.all);
        }
        rig.bank.wander(self.all.clone());
        let mut level = rig.bank.moving();
        if self.blow.is_some() {
            level = level.max(1e-2);
        }
        let sounding = level > SILENCE;
        if rig.mics.rings_on(sounding) {
            level.max(1e-4)
        } else {
            0.0
        }
    }

    pub fn run(&mut self, rig: &mut Rig, left: &mut [f32], right: &mut [f32]) {
        let n = left.len().min(BLOCK);
        let mut heard = Heard::SILENT;
        for i in 0..n {
            if self.blow.is_none() && !self.bent && self.rivets.is_none() {
                rig.bank.run(self.all.clone(), None, i, n, &mut heard);
                break;
            }
            let mut push = 0.0;
            if let Some(blow) = &mut self.blow {
                let force = blow.step(rig.bank.ahead(self.all.clone()));
                heard.add(i, self.now.map(|w| w * force));
                push = force * self.dt;
                if blow.over() {
                    self.blow = None;
                }
            }
            let taps = match &mut self.rivets {
                Some(r) => r.step(&rig.bank.taps_ahead(self.all.clone())),
                None => [0.0; LANES],
            };
            let o = if self.bent {
                rig.bank.step_bent(self.all.clone(), push, &taps, &mut self.slopes, self.stiff, self.most)
            } else {
                rig.bank.step(self.all.clone(), push, &taps)
            };
            heard.add(i, o);
        }
        rig.mics.mix(&heard, 0, n, left, right);
        self.thin.run(&mut left[..n], &mut right[..n]);
        for v in left[..n].iter_mut().chain(right[..n].iter_mut()) {
            *v = self.drive.tick(*v);
        }
    }
}
