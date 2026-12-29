//! Forty sines that belong to no note, a stick, and noise on both sides; slow to begin and long to end
//! it is a crash.

use super::shape::{steep_cut, through, Cut, Env, Noise, Partials, Tone};
use super::{firm, ms, specs::ride::*, Desk, Life};
use crate::voice::Strike;
use crate::SOUND_PARAMS;
use std::f64::consts::TAU;

/// What the stick wakes, Hz.
const STICK: [f64; 3] = [3100.0, 4400.0, 5900.0];

pub(super) struct Ride {
    metal: Partials,
    metal_level: f32,
    ping: [(f64, f64); 3],
    ping_env: Env,
    ping_level: f32,
    air: Noise,
    air_env: Env,
    air_cut: [Tone; 2],
    air_level: f32,
    rise: Env,
    tones: [Tone; 4],
    /// Takes out the little that the finish puts under the low cut.
    clean: [Tone; 2],
    width: f32,
}

pub(super) fn start(desk: &mut Desk, v: &[f32; SOUND_PARAMS], strike: &Strike, life: &Life) -> Ride {
    let sr = desk.sample_rate;
    for sum in &mut desk.sum {
        sum.start(v[FINISH]);
    }
    let mut rng = life.rng;
    let pitch = strike.pitch * life.pitch;
    let tau = ms(v[DECAY]);
    let [cut, steeper] = steep_cut(f64::from(v[LOW_CUT]), sr);
    let bright = 12.0 * (v[TONE] - 0.5) - 5.0 * (1.0 - firm(strike, 0.0));
    // High ones die first, as in any metal, and are a little stronger, or the lowest would be a bell.
    let ring = |hz: f64| (tau * (6000.0 / hz).powf(0.25), (hz / (6300.0 * pitch)).powf(0.5));
    Ride {
        metal: Partials::new(0x71de, 40, [2800.0, 14_000.0], pitch, ring, &mut rng, sr),
        metal_level: 0.6 * v[METAL],
        ping: STICK.map(|hz| (0.0, hz * pitch / sr)),
        ping_env: Env::new(0.0, 0.0, 0.012, sr),
        ping_level: 0.3 * v[PING] * firm(strike, 0.4),
        air: Noise::new(&mut rng, sr),
        air_env: Env::new(0.0, 0.0, tau, sr),
        air_cut: steep_cut(7000.0, sr),
        air_level: 0.7 * v[AIR],
        rise: Env::new(ms(v[SOFTEN]), 60.0, 1.0, sr),
        tones: [cut, steeper, Tone::new(Cut::Shelf(bright), 8000.0, sr), Tone::new(Cut::Shelf(-7.0), 11_000.0, sr)],
        clean: steep_cut(0.4 * f64::from(v[LOW_CUT]), sr),
        width: v[WIDTH],
    }
}

impl Ride {
    #[inline]
    pub fn next(&mut self, desk: &mut Desk) -> [f32; 2] {
        let mut ping = 0.0;
        let struck = self.ping_env.next() * self.ping_level;
        if struck > 0.0 {
            for (phase, turn) in &mut self.ping {
                ping += (TAU * *phase).sin() as f32 * struck;
                *phase += *turn;
                *phase -= phase.floor();
            }
        }
        let [mm, ms] = self.metal.next().map(|x| x * self.metal_level);
        let air = self.air_env.next() * self.air_level;
        let [am, as_] = through(&mut self.air_cut, self.air.next()).map(|x| x * air);
        let rise = self.rise.next();
        let x = [(mm + am) * rise + ping, self.width * (ms + 1.1 * as_) * rise];
        let [m, s] = through(&mut self.tones, x);
        through(&mut self.clean, desk.both([m + s, m - s]))
    }

    pub fn most(&mut self) -> f32 {
        self.tones.iter_mut().chain(&mut self.air_cut).chain(&mut self.clean).for_each(Tone::flush);
        self.metal.most() * self.metal_level + 6.0 * self.air_env.most() * self.air_level + self.ping_env.most() * self.ping_level
    }
}
