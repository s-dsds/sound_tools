//! What the voices need of the parameters, worked out: gains instead of decibels, turns, shares.

use crate::filter::{damping, edge};
use crate::noise::Slope;
use crate::osc::{Bank, Wave};
use crate::params::{self as p, index, on, Values};
use crate::shape::{self, Direction};

pub(crate) fn gain(db: f64) -> f64 {
    10f64.powf(db / 20.0)
}

/// Where everything that moves with the way is, at one place of it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Place {
    pub level: f64,
    pub noise_low: f64,
    pub noise_high: f64,
    pub tone_high: f64,
    /// Semitones over the key, without the alarm.
    pub rise: f64,
    pub width: f64,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Config {
    pub curve: f64,
    pub cut: bool,
    pub release: f64,
    pub noise: f64,
    pub noise_low: (f64, f64),
    pub noise_high: (f64, f64),
    pub damping: f64,
    pub slope: Slope,
    pub tone: f64,
    pub wave: Wave,
    pub voices: usize,
    /// Of each oscillator: its pitch against the key as a factor, and its place, -1 to 1.
    pub spread: [(f64, f64); Bank::MOST],
    pub rise: f64,
    pub tone_high: (f64, f64),
    pub alarm: f64,
    pub alarm_beats: f64,
    pub alarm_glide: f64,
    pub pulse_depth: f64,
    pub pulse_rate: usize,
    pub rush: bool,
    pub sub: f64,
    pub sub_from: f64,
    pub sub_to: f64,
    pub sub_key: bool,
    pub fall: f64,
    pub crack: f64,
    pub body: f64,
    pub body_hz: (f64, f64),
    pub tail: f64,
    pub smear: f64,
    pub ring: f64,
    pub ring_time: f64,
    pub start_db: f64,
    pub width: (f64, f64),
    /// Edges, as the filters want them.
    pub low_cut: f64,
    pub mono: f64,
    pub body_low: f64,
    pub crack_low: f64,
    pub vel_level: f64,
    pub tune: f64,
}

/// Levels at 100 %, so that the parts of a sound are of a size.
const NOISE: f64 = 0.55;
const TONE: f64 = 0.28;
const SUB: f64 = 0.55;
const CRACK: f64 = 0.8;
const BODY: f64 = 0.75;
const RING: f64 = 0.12;
/// Under these the burst and the crack of a hit have nothing, in Hz.
const BODY_LOW: f64 = 45.0;
const CRACK_LOW: f64 = 900.0;

impl Config {
    pub fn new(v: &Values, rate: f64) -> Self {
        let of = |i: usize| f64::from(v[i]);
        let pair = |i: usize| (of(i), of(i + 1));
        let voices = index(v, p::TONE_VOICES).clamp(1, Bank::MOST);
        let detune = of(p::TONE_DETUNE);
        let spread = std::array::from_fn(|n| {
            if n >= voices || voices == 1 {
                return (1.0, 0.0);
            }
            let x = 2.0 * n as f64 / (voices - 1) as f64 - 1.0;
            // Not evenly, or they would all beat together. Neighbours in pitch stand on different sides.
            let x = x * (0.82 + 0.18 * x * x);
            let side = if n % 2 == 0 { x.abs() } else { -x.abs() };
            (2f64.powf(detune * x / 1200.0), if voices == 2 { x } else { side })
        });
        Self {
            curve: of(p::CURVE),
            cut: on(v, p::CUT_AT_END),
            release: of(p::RELEASE) / 1000.0,
            noise: NOISE * of(p::NOISE_LEVEL),
            noise_low: pair(p::NOISE_LOW_FROM),
            noise_high: pair(p::NOISE_HIGH_FROM),
            damping: damping(of(p::NOISE_RESO)),
            slope: Slope::new(of(p::NOISE_SMOOTH), rate),
            tone: TONE * of(p::TONE_LEVEL) / (voices as f64).sqrt(),
            wave: Wave::ALL[index(v, p::TONE_WAVE).min(2)],
            voices,
            spread,
            rise: of(p::TONE_RISE),
            tone_high: pair(p::TONE_HIGH_FROM),
            alarm: of(p::ALARM),
            alarm_beats: p::RATE_BEATS[index(v, p::ALARM_RATE).min(p::RATE_BEATS.len() - 1)],
            alarm_glide: of(p::ALARM_GLIDE),
            pulse_depth: of(p::PULSE_DEPTH),
            pulse_rate: index(v, p::PULSE_RATE),
            rush: on(v, p::RUSH),
            sub: SUB * of(p::SUB_LEVEL),
            sub_from: of(p::SUB_FROM),
            sub_to: of(p::SUB_TO),
            sub_key: on(v, p::SUB_KEY),
            fall: of(p::SUB_FALL),
            crack: CRACK * of(p::CRACK_LEVEL),
            body: BODY * of(p::BODY_LEVEL),
            body_hz: pair(p::BODY_FROM),
            tail: of(p::TAIL),
            smear: of(p::SMEAR),
            ring: RING * of(p::RING_LEVEL),
            ring_time: of(p::RING_TIME),
            start_db: of(p::START_LEVEL),
            width: pair(p::WIDTH_FROM),
            low_cut: edge(of(p::LOW_CUT), rate),
            mono: edge(of(p::MONO_BELOW), rate),
            body_low: edge(BODY_LOW, rate),
            crack_low: edge(CRACK_LOW, rate),
            vel_level: of(p::VEL_LEVEL),
            tune: of(p::TUNE),
        }
    }

    /// After `u` of the way.
    pub fn place(&self, direction: Direction, u: f64) -> Place {
        let full = shape::fullness(direction, u, self.curve);
        let line = |(from, to): (f64, f64)| shape::between(from, to, full);
        Place {
            level: if direction == Direction::Hit { shape::dying(u) } else { gain(self.start_db * (1.0 - full)) },
            noise_low: line(self.noise_low),
            noise_high: line(self.noise_high),
            tone_high: line(self.tone_high),
            rise: self.rise * full,
            width: self.width.0 + (self.width.1 - self.width.0) * full,
        }
    }

    /// Where the sub comes to rest for a note at `hz`.
    pub fn sub_rest(&self, hz: f64) -> f64 {
        if !self.sub_key {
            return self.sub_to;
        }
        // Into the octave from C at 32.7 Hz up.
        const LOWEST: f64 = 32.703_195_662_574_83;
        let octaves = (hz / LOWEST).log2();
        LOWEST * 2f64.powf((octaves + 1e-9).rem_euclid(1.0) - 1e-9)
    }

    /// Seconds from a hit to its last sound.
    pub fn lasts(&self) -> f64 {
        let part = |level: f64, time: f64| if level > 0.0 { time } else { 0.0 };
        part(self.noise + self.tone, self.tail)
            .max(part(self.body, self.tail + crate::noise::Smear::RING))
            .max(part(self.sub, shape::SUB_STAYS * self.fall))
            .max(part(self.ring, self.ring_time))
            .max(part(self.crack, 0.06))
    }
}
