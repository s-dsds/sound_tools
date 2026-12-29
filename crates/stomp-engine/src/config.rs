//! What the voices need of the parameters, worked out: gains instead of decibels, seconds, filters.

use crate::filter::{Coefs, Kind};
use crate::params::{self, index, on, stage, Values, STAGES};
use crate::shape::Drops;
use dsp_kit::clip::Curve;
use dsp_kit::rates::RATE_BEATS;
use std::f64::consts::FRAC_1_SQRT_2;

/// How far along the chain is heard: for the ear while a sound is built.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cut {
    Punch,
    Click,
    /// The tail as this stage leaves it, from 0.
    Stage(u8),
    /// Everything but the shelf at the end.
    Sub,
    #[default]
    Out,
}

impl Cut {
    pub const ALL: [Cut; 7] = [Cut::Punch, Cut::Click, Cut::Stage(0), Cut::Stage(1), Cut::Stage(2), Cut::Sub, Cut::Out];

    /// Whether stage `n` runs.
    pub(crate) fn reaches(self, n: usize) -> bool {
        match self {
            Cut::Punch | Cut::Click => false,
            Cut::Stage(last) => n <= usize::from(last),
            Cut::Sub | Cut::Out => true,
        }
    }

    pub(crate) fn whole(self) -> bool {
        matches!(self, Cut::Sub | Cut::Out)
    }
}

/// Q of each half of a low cut or high cut of 24 dB per octave.
pub const HALF_Q: f64 = 0.5;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Stage {
    pub on: bool,
    pub low: Coefs,
    pub bell: Coefs,
    pub high: Coefs,
    pub curve: Curve,
    pub drive_db: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Scream {
    pub db: f64,
    pub q: f64,
    pub from: f64,
    pub to: f64,
    pub time: f64,
    /// The stage it is pushed into, from 0.
    pub before: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Config {
    pub drops: Drops,
    /// Semitones, start, time.
    pub bend: (f64, f64, f64),
    pub tune: f64,
    pub punch_level: f64,
    pub punch_length: f64,
    pub punch_gain: f64,
    pub punch_bell: Coefs,
    pub click_level: f64,
    pub click_hz: f64,
    pub click_time: f64,
    pub tail_level: f64,
    pub tail_cut: Coefs,
    pub swell: f64,
    pub stages: [Stage; STAGES],
    pub scream: Scream,
    pub chop_depth: f64,
    pub chop_beats: f64,
    pub sub_level: f64,
    pub sub_harmonics: f64,
    pub release: f64,
    pub vel_level: f64,
    pub vel_drive: f64,
    /// Seconds, if keys do not say how long.
    pub one_shot: Option<f64>,
}

pub(crate) fn gain(db: f64) -> f64 {
    10f64.powf(db / 20.0)
}

impl Config {
    /// `rate` is the high one, at which the filters run.
    pub fn new(v: &Values, rate: f64) -> Self {
        let of = |i: usize| f64::from(v[i]);
        let secs = |i: usize| of(i) / 1000.0;
        let cut = |i: usize, kind: Kind| Coefs::new(kind, of(i), rate);
        let bell = |hz: usize, db: usize, q: f64| Coefs::new(Kind::Bell { q, db: of(db) }, of(hz), rate);
        let stages = std::array::from_fn(|n| {
            let at = params::stage(n);
            Stage {
                on: on(v, at + stage::ON),
                low: cut(at + stage::LOW_CUT, Kind::LowCut { q: FRAC_1_SQRT_2 }),
                bell: bell(at + stage::BELL_FREQ, at + stage::BELL_GAIN, of(at + stage::BELL_Q)),
                high: cut(at + stage::HIGH_CUT, Kind::HighCut { q: FRAC_1_SQRT_2 }),
                curve: Curve::ALL[index(v, at + stage::CURVE).min(3)],
                drive_db: of(at + stage::DRIVE),
            }
        });
        Self {
            drops: Drops { fast: (of(params::DROP1), secs(params::DROP1_TIME)), slow: (of(params::DROP2), secs(params::DROP2_TIME)) },
            bend: (of(params::BEND_TO), secs(params::BEND_START), secs(params::BEND_TIME)),
            tune: of(params::TUNE),
            punch_level: of(params::PUNCH_LEVEL),
            punch_length: secs(params::PUNCH_LENGTH),
            punch_gain: gain(of(params::PUNCH_DRIVE)),
            punch_bell: bell(params::PUNCH_TONE, params::PUNCH_TONE_GAIN, 0.9),
            click_level: of(params::CLICK_LEVEL),
            click_hz: of(params::CLICK_FREQ),
            click_time: secs(params::CLICK_TIME),
            tail_level: of(params::TAIL_LEVEL),
            tail_cut: cut(params::TAIL_LOW_CUT, Kind::LowCut { q: HALF_Q }),
            swell: secs(params::SWELL),
            stages,
            scream: Scream {
                db: of(params::SCREAM_GAIN),
                q: of(params::SCREAM_Q),
                from: of(params::SCREAM_FROM),
                to: of(params::SCREAM_TO),
                time: secs(params::SCREAM_TIME),
                before: 1 + index(v, params::SCREAM_PLACE).min(1),
            },
            chop_depth: of(params::CHOP_DEPTH),
            chop_beats: RATE_BEATS[index(v, params::CHOP_RATE).min(RATE_BEATS.len() - 1)],
            sub_level: of(params::SUB_LEVEL),
            sub_harmonics: of(params::SUB_HARMONICS),
            release: secs(params::RELEASE),
            vel_level: of(params::VEL_LEVEL),
            vel_drive: of(params::VEL_DRIVE),
            one_shot: on(v, params::ONE_SHOT).then(|| secs(params::LENGTH)),
        }
    }
}
