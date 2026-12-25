//! A complete sound: parameter values plus everything that is not a number on a knob.
//!
//! A [`Patch`] is what presets, saved projects, undo and the editor work with. The audio thread
//! never sees one: it gets the parameter values and a `Program` compiled from the rest.

use crate::params::{self, Values};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

pub const OSCS: usize = params::osc::COPIES;
pub const LFOS: usize = params::lfo::COPIES;
pub const MACROS: usize = params::macros::COPIES;
/// Most modulation connections.
pub const SLOTS: usize = 32;
/// Most points of a curve.
pub const POINTS: usize = 32;
/// Most steps of the wobble lane.
pub const WOBBLE_STEPS: usize = 16;
/// Most steps of the step sequencer.
pub const SEQ_STEPS: usize = 32;

/// A point of a [`Curve`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Point {
    /// 0..=1 along the cycle.
    pub x: f32,
    /// 0..=1.
    pub y: f32,
    /// Bend of the line to the next point: 0 straight, -1..=1.
    #[serde(default)]
    pub bend: f32,
}

/// One cycle of an LFO: lines between points. Sorted by `x`; the first is at 0 and the last at 1.
/// Two points at the same `x` are a jump.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Curve(pub Vec<Point>);

/// What moves a parameter. Unipolar sources run 0..=1, bipolar ones -1..=1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Env1, Env2, Env3,
    Lfo1, Lfo2, Lfo3, Lfo4,
    Wobble, Steps, Chaos,
    Macro1, Macro2, Macro3, Macro4, Macro5, Macro6, Macro7, Macro8,
    Velocity,
    /// Bipolar, 0 at C2 (36), 1 five octaves up.
    Key,
    ModWheel,
    /// Bipolar.
    PitchBend,
    Pressure,
    /// A new value for each note, bipolar.
    Random,
    /// 0 and 1 on every other note.
    Alternate,
}

impl Source {
    pub const COUNT: usize = 25;
    pub const ALL: [Source; Self::COUNT] = {
        use Source::*;
        [
            Env1, Env2, Env3, Lfo1, Lfo2, Lfo3, Lfo4, Wobble, Steps, Chaos, Macro1, Macro2, Macro3, Macro4, Macro5, Macro6,
            Macro7, Macro8, Velocity, Key, ModWheel, PitchBend, Pressure, Random, Alternate,
        ]
    };
    pub fn index(self) -> usize {
        self as usize
    }
    pub fn name(self) -> &'static str {
        const NAMES: [&str; Source::COUNT] = [
            "Env 1", "Env 2", "Env 3", "LFO 1", "LFO 2", "LFO 3", "LFO 4", "Wobble", "Steps", "Chaos", "Macro 1", "Macro 2",
            "Macro 3", "Macro 4", "Macro 5", "Macro 6", "Macro 7", "Macro 8", "Velocity", "Key", "Mod Wheel", "Pitch Bend",
            "Pressure", "Random", "Alternate",
        ];
        NAMES[self.index()]
    }
    pub fn bipolar(self) -> bool {
        matches!(self, Source::Chaos | Source::Key | Source::PitchBend | Source::Random)
    }
}

/// One connection of the modulation matrix.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Slot {
    pub source: Source,
    /// Key of a modulatable parameter ("filter1_cutoff").
    pub target: String,
    /// -1..=1 of the target's whole control range.
    pub amount: f32,
    /// Centres a unipolar source on the knob position: it then moves both ways, by half as much.
    #[serde(default)]
    pub centered: bool,
    /// Bends the source: 0 straight, -1..=1.
    #[serde(default)]
    pub bend: f32,
    /// A second source that scales the amount (its absolute value).
    #[serde(default)]
    pub via: Option<Source>,
    #[serde(default)]
    pub off: bool,
}

/// Shape of the wobbles in a step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WobbleShape {
    #[default]
    Sine,
    Triangle,
    /// Opens at once and closes slowly.
    Down,
    /// Opens slowly and shuts.
    Up,
    Square,
    /// Opens fast, stays, closes: the "yoi" mouth.
    Mouth,
    /// Stays open for the whole step.
    Open,
    /// Stays shut for the whole step.
    Closed,
}

/// One step of the wobble lane.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WobbleStep {
    /// Length: index into `params::RATE_LABELS`.
    pub length: u8,
    /// Length of one wobble: index into `params::RATE_LABELS`. Each step starts a new wobble.
    pub rate: u8,
    pub shape: WobbleShape,
    /// Where the wobble starts and how high it opens, 0..=1.
    pub low: f32,
    pub high: f32,
}

/// The wobble lane: steps played one after another, over and over.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Wobble(pub Vec<WobbleStep>);

/// The step sequencer: levels 0..=1.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Steps(pub Vec<f32>);

/// The effects, in the order the sound goes through them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fx { Dist1, Filter, Dist2, Squash, Hyper, Phaser, Shifter, Eq, Delay, Reverb }

impl Fx {
    pub const COUNT: usize = 10;
    /// The order of a new patch.
    pub const ALL: [Fx; Self::COUNT] = {
        use Fx::*;
        [Dist1, Filter, Dist2, Squash, Hyper, Phaser, Shifter, Eq, Delay, Reverb]
    };
    pub fn name(self) -> &'static str {
        ["Distortion 1", "Filter", "Distortion 2", "Squash", "Hyper", "Phaser", "Shifter", "EQ", "Delay", "Reverb"][self as usize]
    }
    /// The block and copy of its parameters.
    pub fn block(self) -> (&'static params::Block, usize) {
        match self {
            Fx::Dist1 => (&params::DIST, 0),
            Fx::Dist2 => (&params::DIST, 1),
            Fx::Filter => (&params::FXFILTER, 0),
            Fx::Squash => (&params::SQUASH, 0),
            Fx::Hyper => (&params::HYPER, 0),
            Fx::Phaser => (&params::PHASER, 0),
            Fx::Shifter => (&params::SHIFTER, 0),
            Fx::Eq => (&params::EQ, 0),
            Fx::Delay => (&params::DELAY, 0),
            Fx::Reverb => (&params::REVERB, 0),
        }
    }
}

/// A wavetable made or imported by the user, kept inside the patch so projects are complete.
#[derive(Clone, Debug, PartialEq)]
pub struct UserTable {
    pub name: String,
    /// Frames of `wavetable::FRAME` samples, one after another.
    pub samples: Vec<f32>,
}

/// Which wavetable an oscillator plays.
#[derive(Clone, Debug, PartialEq)]
pub enum TableRef {
    /// A key of `wavetable::factory_tables()`.
    Factory(String),
    User(Arc<UserTable>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Patch {
    pub name: String,
    pub category: String,
    pub values: Values,
    pub tables: [TableRef; OSCS],
    pub lfos: [Curve; LFOS],
    pub wobble: Wobble,
    pub steps: Steps,
    pub slots: Vec<Slot>,
    pub macro_names: [String; MACROS],
    pub fx_order: [Fx; Fx::COUNT],
}

/// Parameter values by key, for saving.
pub fn values_by_key(values: &Values) -> BTreeMap<String, f64> {
    params::table().iter().zip(values).map(|(p, v)| (p.key.clone(), f64::from(*v))).collect()
}
