//! Clap: a few people clapping together, in a room.
//!
//! A hand clap is the air trapped between two palms bursting out: a very short burst of noise
//! through the resonance of the cupped hands, somewhere between 900 Hz and 2 kHz depending on
//! the hands. Several people never clap at exactly the same time, so a clap is a few such
//! bursts a few milliseconds apart (Hands, Spread), each with its own resonance, then the room
//! answering for a fraction of a second (Room, Decay).

use crate::dsp::{lerp, lerp_log, noise_scale, soft, Burst, Rng};
use crate::voice::{Core, Strike};
use crate::{Shape, Spec, SOUND_PARAMS};
use dsp_kit::filter::{Svf, SvfCoefs};

const DECAY: usize = 1;
const HANDS: usize = 2;
const SPREAD: usize = 3;
const TONE: usize = 4;
const ROOM: usize = 5;
const BODY: usize = 6;
const DRIVE: usize = 7;

const MAX_HANDS: usize = 8;
/// Centre of the hands' resonances at Tune 0.
const BASE_HZ: f64 = 1200.0;

/// The specs that are ring or decay times, for [`crate::Sound::with_decay_scaled`].
pub(crate) const DECAY_TIMES: &[usize] = &[DECAY];

pub(crate) const SPECS: [Spec; 8] = [
    Spec {
        key: "tune",
        name: "Tune",
        min: -12.0,
        max: 12.0,
        default: 0.0,
        shape: Shape::Linear { decimals: 1, unit: "st" },
        hint: "Pitch of the cupped hands: lower is bigger, hollower hands.",
    },
    Spec {
        key: "decay",
        name: "Decay",
        min: 0.05,
        max: 1.0,
        default: 0.2,
        shape: Shape::Log { decimals: 2, unit: "s" },
        hint: "How long the room answers after the claps.",
    },
    Spec {
        key: "hands",
        name: "Hands",
        min: 1.0,
        max: 8.0,
        default: 4.0,
        shape: Shape::Steps,
        hint: "How many claps land together: one person or a small crowd.",
    },
    Spec {
        key: "spread",
        name: "Spread",
        min: 1.0,
        max: 25.0,
        default: 8.0,
        shape: Shape::Log { decimals: 1, unit: "ms" },
        hint: "How far apart the claps land: tight and together to loose and flammed.",
    },
    Spec {
        key: "tone",
        name: "Tone",
        min: 0.0,
        max: 1.0,
        default: 0.5,
        shape: Shape::Percent,
        hint: "Soft, hollow palms to sharp, bright slaps.",
    },
    Spec {
        key: "room",
        name: "Room",
        min: 0.0,
        max: 1.0,
        default: 0.4,
        shape: Shape::Percent,
        hint: "Level of the room after the claps.",
    },
    Spec {
        key: "body",
        name: "Body",
        min: 0.0,
        max: 1.0,
        default: 0.3,
        shape: Shape::Percent,
        hint: "The low thump of the palms, for a thicker clap.",
    },
    Spec {
        key: "drive",
        name: "Drive",
        min: 0.0,
        max: 1.0,
        default: 0.2,
        shape: Shape::Percent,
        hint: "Saturation: flattens the peaks of the claps so they sit louder and grittier.",
    },
];

#[derive(Clone, Copy)]
struct Hand {
    /// Frames until this clap lands.
    wait: u32,
    env: Burst,
    filter: Svf,
    coefs: SvfCoefs,
}

impl Default for Hand {
    fn default() -> Self {
        Self { wait: 0, env: Burst::default(), filter: Svf::default(), coefs: SvfCoefs::new(1000.0, 1.0, 48_000.0) }
    }
}

pub(crate) struct Clap {
    hands: [Hand; MAX_HANDS],
    count: usize,
    room_wait: u32,
    room: Burst,
    room_filter: Svf,
    room_coefs: SvfCoefs,
    bright: f32,
    bright_filter: Svf,
    bright_coefs: SvfCoefs,
    body: Burst,
    body_filter: Svf,
    body_coefs: SvfCoefs,
    noise_gain: f32,
    drive: f32,
    makeup: f32,
}

impl Clap {
    pub fn start(core: &mut Core, v: &[f32; SOUND_PARAMS], s: &Strike) -> Self {
        let sr = core.sample_rate;
        let vel = s.velocity;
        let tone = v[TONE];
        // Harder claps are sharper: the palms meet faster and flatter.
        let centre = BASE_HZ * s.pitch * f64::from(lerp_log(0.85, 1.25, tone) * lerp_log(0.8, 1.0, vel));
        let count = (v[HANDS] as usize).clamp(1, MAX_HANDS);
        let spread = f64::from(v[SPREAD]) * 1e-3;
        // The same people clap the same way: the pattern comes from a fixed seed, and only the
        // hit's variation moves it.
        let mut pattern = Rng::new(0xc1a9);
        let mut jitter = s.rng;
        let mut hands = [Hand::default(); MAX_HANDS];
        let mut at = 0.0f64;
        let level = vel.powf(1.2) * 2.5 / (count as f32).sqrt().max(1.0);
        for (k, hand) in hands.iter_mut().take(count).enumerate() {
            if k > 0 {
                let step = 0.5 + pattern.unit() + 0.4 * s.vary * jitter.noise();
                at += spread * f64::from(step.max(0.2));
            }
            let hz = centre * f64::from(0.75 + 0.5 * pattern.unit() + 0.05 * s.vary * jitter.noise());
            // The last clap is usually the loudest: the others are early, the beat is the last.
            let loud = if k + 1 == count { 1.0 } else { 0.55 + 0.35 * pattern.unit() };
            hand.wait = (at * sr).round() as u32;
            hand.env = Burst::new(level * loud, 0.25e-3, f64::from(lerp(3.5e-3, 2.0e-3, tone)), sr);
            hand.coefs = SvfCoefs::new(hz, f64::from(lerp(2.5, 1.6, tone)), sr);
        }
        let room_level = v[ROOM] * vel.powf(1.2) * 0.6;
        let decay = f64::from(v[DECAY]);
        Self {
            hands,
            count,
            room_wait: (at * sr).round() as u32,
            room: Burst::new(room_level, 4e-3, decay / crate::dsp::LN_1000, sr),
            room_filter: Svf::default(),
            room_coefs: SvfCoefs::new(centre * 1.1, 0.7, sr),
            bright: 0.35 * tone * vel,
            bright_filter: Svf::default(),
            bright_coefs: SvfCoefs::new(4500.0, 0.7, sr),
            body: Burst::new(v[BODY] * vel.powf(1.2) * 1.2, 0.5e-3, 6e-3, sr),
            body_filter: Svf::default(),
            body_coefs: SvfCoefs::new(420.0 * s.pitch, 1.0, sr),
            noise_gain: noise_scale(sr),
            drive: 1.0 + 4.0 * v[DRIVE],
            makeup: 1.0 / (1.0 + 4.0 * v[DRIVE]).powf(0.6),
        }
    }

    pub fn control(&mut self, _core: &mut Core) -> f32 {
        let mut level = self.room.level() + self.body.level() + if self.room_wait > 0 { 1.0 } else { 0.0 };
        for h in &mut self.hands[..self.count] {
            h.filter.flush();
            level += if h.wait > 0 { 1.0 } else { h.env.level() * 3.0 };
        }
        self.room_filter.flush();
        self.bright_filter.flush();
        self.body_filter.flush();
        level * self.drive * self.makeup
    }

    pub fn run(&mut self, core: &mut Core, out: &mut [f32]) {
        let g = self.noise_gain;
        for o in out.iter_mut() {
            let w = core.noise.noise() * g;
            let mut claps = 0.0;
            let mut raw = 0.0;
            for h in &mut self.hands[..self.count] {
                if h.wait > 0 {
                    h.wait -= 1;
                    // Keep the filter ringing from earlier claps.
                    claps += h.filter.tick(&h.coefs, 0.0).band;
                } else {
                    let e = h.env.next();
                    raw += w * e;
                    claps += h.filter.tick(&h.coefs, w * e).band;
                }
            }
            let bright = self.bright_filter.tick(&self.bright_coefs, raw).high * self.bright;
            let room_in = if self.room_wait > 0 {
                self.room_wait -= 1;
                0.0
            } else {
                core.noise.noise() * g * self.room.next()
            };
            let room = self.room_filter.tick(&self.room_coefs, room_in).band;
            let body = self.body_filter.tick(&self.body_coefs, core.noise.noise() * g * self.body.next()).band;
            *o = soft((claps + bright + room + body) * self.drive) * self.makeup;
        }
    }
}
