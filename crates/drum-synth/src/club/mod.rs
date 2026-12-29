//! Drums for clubs: what is under a finished sample of today's bass music, made from its parts.
//!
//! No model of a thing that is hit, and no drum machine either: each layer of such a sample is made on
//! its own. A sine that falls onto its note, a body, a crack, noise that *stays* for a while before it
//! falls (that is what tells a modern snare from an old one), a click, and at the end the bend that makes
//! them one dense thing. Everything is clean: the only distortion is that bend, at up to four times the
//! rate, and noise is noise on purpose. Under 150 Hz the
//! sides are more than 50 dB down, and a kick has none.
//!
//! * [`shape`]: envelopes, noise, tone, partials, the finish.
//! * One file per model: how its controls become that.
//!
//! Precision where it is wanted: a kick is the same to the last bit at every hit, whatever the
//! variation says. Hats, rides, claps and the noise of a snare differ a little once there is any.

mod clap;
pub(crate) mod factory;
mod hat;
mod kick;
mod ride;
mod shape;
mod snare;
pub(crate) mod specs;

use crate::dsp::{lerp, Rng, SILENCE};
use crate::voice::Strike;
use crate::{Model, SOUND_PARAMS};
use shape::{Bend, Finish, AHEAD};

/// Control blocks that still sound after a model has nothing more to say: what is on its way through the
/// finish, and a moment for the filters.
const LINGER: u32 = 6;

/// The large parts, made once per voice.
pub(crate) struct Desk {
    sample_rate: f64,
    /// For what has a note in it.
    body: Finish,
    /// For left and right of metal.
    sum: [Finish; 2],
    /// For what is noise, or has been bent before.
    noise: Bend,
}

impl Desk {
    pub fn new(sample_rate: f64) -> Self {
        Self { sample_rate, body: Finish::new(sample_rate, 2), sum: [4, 4].map(|share| Finish::new(sample_rate, share)), noise: Bend::new(0.0) }
    }

    fn both(&mut self, [l, r]: [f32; 2]) -> [f32; 2] {
        [self.sum[0].run(l), self.sum[1].run(r)]
    }
}

enum Kind {
    Kick(kick::Kick),
    Snare(snare::Snare),
    Hat(hat::Hat),
    Ride(ride::Ride),
    Clap(clap::Clap),
}

/// A hit of a club model.
pub(crate) struct Club {
    kind: Kind,
    gain: f32,
    linger: u32,
}

impl Club {
    pub fn start(desk: &mut Desk, model: Model, v: &[f32; SOUND_PARAMS], strike: &Strike) -> Self {
        let life = Life::of(strike);
        let kind = match model {
            Model::ClubSnare => Kind::Snare(snare::start(desk, v, strike, &life)),
            Model::ClubHat => Kind::Hat(hat::start(desk, v, strike, &life)),
            Model::ClubRide => Kind::Ride(ride::start(desk, v, strike, &life)),
            Model::ClubClap => Kind::Clap(clap::start(desk, v, strike, &life)),
            _ => Kind::Kick(kick::start(desk, v, strike)),
        };
        // Loudness follows the finish, as when a finished sample is played softer; what is softer in a
        // soft hit than its loudness says, each model does before.
        let level = strike.velocity.powf(1.5) * if model == Model::ClubKick { 1.0 } else { life.level };
        let mut club = Self { kind, gain: level, linger: LINGER };
        for _ in 0..club.ahead() {
            club.next(desk);
        }
        club
    }

    /// Frames from what a model says to what is heard.
    fn ahead(&self) -> usize {
        match self.kind {
            Kind::Clap(_) => 0,
            _ => AHEAD,
        }
    }

    #[inline]
    fn next(&mut self, desk: &mut Desk) -> [f32; 2] {
        match &mut self.kind {
            Kind::Kick(e) => e.next(desk),
            Kind::Snare(e) => e.next(desk),
            Kind::Hat(e) => e.next(desk),
            Kind::Ride(e) => e.next(desk),
            Kind::Clap(e) => e.next(desk),
        }
    }

    /// How loud it can still get.
    pub fn control(&mut self, desk: &mut Desk) -> f32 {
        let (most, lift) = match &mut self.kind {
            Kind::Kick(e) => (e.most(), desk.body.gain()),
            Kind::Snare(e) => (e.most(), desk.body.gain() * desk.noise.gain()),
            Kind::Hat(e) => (e.most(), desk.sum[0].gain()),
            Kind::Ride(e) => (e.most(), desk.sum[0].gain()),
            Kind::Clap(e) => (e.most(), desk.noise.gain()),
        };
        if most * lift * self.gain >= SILENCE {
            return 1.0;
        }
        self.linger = self.linger.saturating_sub(1);
        self.linger as f32
    }

    pub fn run(&mut self, desk: &mut Desk, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right) {
            [*l, *r] = self.next(desk).map(|x| x * self.gain);
        }
    }
}

/// How much and how this hit differs from the last.
struct Life {
    level: f32,
    pitch: f64,
    rng: Rng,
}

impl Life {
    /// Up to 0.7 dB and 1.5 %, from a variation of 15 % on; more than that adds a little.
    fn of(strike: &Strike) -> Self {
        let mut rng = strike.rng;
        let much = (strike.vary / 0.15).min(1.0) + 0.5 * (strike.vary - 0.15).max(0.0);
        let level = crate::dsp::db(0.7 * much * rng.noise());
        Self { level, pitch: 1.0 + f64::from(0.015 * much * rng.noise()), rng }
    }
}

/// What a velocity leaves of something that a soft hit has less of: all at 1, `least` at 0.
fn firm(strike: &Strike, least: f32) -> f32 {
    lerp(least, 1.0, strike.velocity)
}

fn ms(v: f32) -> f64 {
    f64::from(v) * 1e-3
}
