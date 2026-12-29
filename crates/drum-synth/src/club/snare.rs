//! A tuned body, a crack, a layer of noise that stays for a while on both sides, and a little air.

use super::shape::{through, Cut, Env, Noise, Push, Sides, Tone};
use super::{firm, ms, specs::snare::*, Desk, Life};
use crate::dsp::{db, Rng};
use crate::voice::Strike;
use crate::SOUND_PARAMS;
use std::f64::consts::TAU;

/// The body at tune 0.
const NOTE: f64 = 195.0;
/// Its second mode.
const SECOND: f64 = 1.78;
const BEND_TIME: f64 = 0.030;

pub(super) struct Snare {
    turn: f64,
    phase: [f64; 2],
    t: f64,
    frame: f64,
    bend: f64,
    body: [Env; 2],
    body_level: [f32; 2],
    crack: Rng,
    crack_env: Env,
    crack_band: [Tone; 2],
    crack_level: f32,
    push: Push,
    noise: Noise,
    noise_env: Env,
    noise_tone: [Tone; 3],
    /// Of the middle and of the side.
    noise_level: [f32; 2],
    air: Noise,
    air_env: Env,
    air_band: [Tone; 2],
    air_level: [f32; 2],
    sides: Sides,
    /// Frames until the noise may begin: the body is late by its finish.
    wait: usize,
}

pub(super) fn start(desk: &mut Desk, v: &[f32; SOUND_PARAMS], strike: &Strike, life: &Life) -> Snare {
    let sr = desk.sample_rate;
    desk.body.start(v[FINISH]);
    for sum in &mut desk.sum {
        // Less for the whole than for the body: noise that is bent is only more noise.
        sum.start(0.4 * v[FINISH]);
    }
    let mut rng = life.rng;
    let crack = v[CRACK] * firm(strike, 0.2);
    let noise = 0.75 * v[NOISE] * firm(strike, 0.6);
    let air = 1.3 * db(v[TAIL]);
    let tone = f64::from(2.0 * v[NOISE_TONE] - 1.0);
    let body = db(v[BODY]);
    let tau = ms(v[BODY_DECAY]);
    Snare {
        turn: NOTE * strike.pitch / sr,
        phase: [0.0; 2],
        t: 0.0,
        frame: 1.0 / sr,
        bend: f64::from(v[BEND] * firm(strike, 0.5)),
        body: [Env::new(0.0, 0.012, tau, sr), Env::new(0.0, 0.012, 0.55 * tau, sr)],
        body_level: [0.95 * body, 0.2 * body],
        crack: Rng::new(rng.next()),
        crack_env: Env::new(0.0, 0.0, 0.007, sr),
        crack_band: [Tone::new(Cut::High(0.7), 1500.0, sr), Tone::new(Cut::Low(0.7), 9000.0, sr)],
        crack_level: 1.2 * crack * crate::dsp::noise_scale(sr),
        push: Push::new(0.001, sr),
        noise: Noise::new(&mut rng, sr),
        noise_env: Env::new(0.0, ms(v[NOISE_HOLD]), ms(v[NOISE_DECAY]), sr),
        noise_tone: [
            Tone::new(Cut::High(0.7), 2200.0, sr),
            Tone::new(Cut::Low(0.6), 12_500.0 * (0.8 * tone).exp2(), sr),
            Tone::new(Cut::Bell(4.0, 0.9), 5200.0 * (0.3 * tone).exp2(), sr),
        ],
        noise_level: [noise, noise * v[WIDTH]],
        air: Noise::new(&mut rng, sr),
        air_env: Env::new(0.008, 0.0, ms(v[TAIL_DECAY]), sr),
        air_band: [Tone::new(Cut::High(0.7), 400.0, sr), Tone::new(Cut::Low(0.7), 7000.0, sr)],
        air_level: [air, air * (0.3 + 0.7 * v[WIDTH])],
        sides: Sides::new(sr),
        wait: super::AHEAD,
    }
}

impl Snare {
    #[inline]
    pub fn next(&mut self, desk: &mut Desk) -> [f32; 2] {
        let mut turn = self.turn;
        if self.t < BEND_TIME {
            turn *= (self.bend * (1.0 - self.t / BEND_TIME).powf(2.5) / 12.0).exp2();
        }
        self.t += self.frame;
        let mut x = 0.0;
        for (k, ratio) in [1.0, SECOND].into_iter().enumerate() {
            x += (TAU * self.phase[k]).sin() as f32 * self.body[k].next() * self.body_level[k];
            self.phase[k] += turn * ratio;
            self.phase[k] -= self.phase[k].floor();
        }
        let crack = self.crack.noise() * self.crack_env.next() * self.crack_level;
        x += self.crack_band.iter_mut().fold(crack, |x, f| f.one(0, x)) + 0.35 * self.push.next() * self.crack_level;
        let x = desk.body.run(x);
        if self.wait > 0 {
            self.wait -= 1;
            return desk.both([x, x]);
        }

        let level = self.noise_env.next();
        let [m, s] = self.noise.next();
        let [m, s] = through(&mut self.noise_tone, [m * self.noise_level[0], s * self.noise_level[1]]);
        let air = self.air_env.next();
        let [am, as_] = self.air.next();
        let [am, as_] = through(&mut self.air_band, [am * self.air_level[0], as_ * self.air_level[1]]);
        let (m, s) = (x + m * level + am * air, s * level + as_ * air);
        let [l, r] = desk.both([m + s, m - s]);
        self.sides.narrow(l, r)
    }

    pub fn most(&mut self) -> f32 {
        for f in self.noise_tone.iter_mut().chain(&mut self.air_band).chain(&mut self.crack_band) {
            f.flush();
        }
        self.sides.flush();
        let body: f32 = self.body.iter().zip(self.body_level).map(|(e, level)| e.most() * level).sum();
        body + 4.0 * self.noise_env.most() * self.noise_level[0] + 4.0 * self.air_env.most() * self.air_level[0]
    }
}
