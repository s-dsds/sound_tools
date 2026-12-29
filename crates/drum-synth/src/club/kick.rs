//! A sine that falls onto its note, held for a moment and then let go, with a click of its own. All of
//! it begins in the same place at every hit.

use super::shape::{Cut, Env, Push, Tone};
use super::{firm, ms, specs::kick::*, Desk};
use crate::dsp::{Rng, SILENCE};
use crate::voice::Strike;
use crate::SOUND_PARAMS;
use std::f64::consts::{PI, TAU};

/// The note at tune 0: G, where both the bass and the drum still fit under 60 Hz.
const NOTE: f64 = 48.999_43;
const KNOCK_TIME: f64 = 0.009;
/// How long it takes to be cut off.
const FADE: f64 = 0.030;

pub(super) struct Kick {
    /// Turns per frame on the note, and where in the turn it is.
    turn: f64,
    phase: f64,
    /// Seconds since the beginning, and per frame.
    t: f64,
    frame: f64,
    punch: f64,
    punch_time: f64,
    knock: f64,
    env: Env,
    end: f64,
    bell: Tone,
    noise: Rng,
    noise_env: Env,
    noise_band: [Tone; 2],
    noise_level: f32,
    push: Push,
    push_level: f32,
}

pub(super) fn start(desk: &mut Desk, v: &[f32; SOUND_PARAMS], strike: &Strike) -> Kick {
    let sr = desk.sample_rate;
    desk.body.start(v[FINISH]);
    let click = v[CLICK] * firm(strike, 0.2);
    let tone = f64::from(v[CLICK_TONE] - 0.5).exp2().powi(2);
    Kick {
        turn: NOTE * strike.pitch / sr,
        phase: 0.0,
        t: 0.0,
        frame: 1.0 / sr,
        // A softer foot bends it less.
        punch: f64::from(v[PUNCH] * firm(strike, 0.7)),
        punch_time: ms(v[PUNCH_TIME]),
        knock: f64::from(v[KNOCK] * firm(strike, 0.3)),
        env: Env::new(0.0, ms(v[HOLD]), ms(v[DECAY]) / crate::dsp::LN_1000, sr),
        end: ms(v[LENGTH]).max(2.0 * FADE),
        bell: Tone::new(Cut::Bell(v[BODY], 0.9), 110.0, sr),
        noise: Rng::new(0x51c1),
        noise_env: Env::new(0.0, 0.0015, 0.001, sr),
        noise_band: [Tone::new(Cut::High(0.7), 2000.0 * tone, sr), Tone::new(Cut::Low(0.7), 7000.0 * tone, sr)],
        noise_level: 3.2 * click * crate::dsp::noise_scale(sr),
        push: Push::new(0.0004 / tone, sr),
        push_level: 0.5 * click,
    }
}

impl Kick {
    /// 1 until it is cut off, 0 after.
    fn gate(&self) -> f64 {
        let left = ((self.end - self.t) / FADE).clamp(0.0, 1.0);
        0.5 - 0.5 * (PI * left).cos()
    }

    #[inline]
    pub fn next(&mut self, desk: &mut Desk) -> [f32; 2] {
        let mut above = 0.0;
        if self.t < self.punch_time {
            above += self.punch * (1.0 - self.t / self.punch_time).powi(3);
        }
        if self.t < KNOCK_TIME {
            above += self.knock * (1.0 - self.t / KNOCK_TIME).powi(2);
        }
        let level = f64::from(self.env.next()) * if self.t > self.end - FADE { self.gate() } else { 1.0 };
        let body = (TAU * self.phase).sin() * level;
        self.phase += self.turn * if above > 0.0 { (above / 12.0).exp2() } else { 1.0 };
        self.phase -= self.phase.floor();
        self.t += self.frame;

        let mut x = self.bell.one(0, body as f32);
        let click = self.noise_env.next();
        if click > 0.0 {
            x += self.noise_band.iter_mut().fold(self.noise.noise() * click * self.noise_level, |x, f| f.one(0, x));
        }
        x += self.push.next() * self.push_level;
        let y = desk.body.run(x);
        [y, y]
    }

    pub fn most(&mut self) -> f32 {
        self.bell.flush();
        // The bell may add a little, and rings on for a moment after the end.
        let most = 2.0 * self.env.most() * self.gate() as f32;
        if most < SILENCE { 0.0 } else { most }
    }
}
