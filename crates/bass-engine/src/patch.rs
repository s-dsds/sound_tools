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
/// What oscillators of a new patch play.
pub const FIRST_TABLE: &str = "saw_square";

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

impl Default for Patch {
    fn default() -> Self {
        Self::init()
    }
}

/// Building, and putting right what came from outside.
impl Patch {
    /// The starting point of a new sound: one saw and the sub.
    pub fn init() -> Self {
        let mut patch = Self {
            name: "Init".into(),
            category: "Init".into(),
            values: params::defaults(),
            tables: std::array::from_fn(|_| TableRef::Factory(FIRST_TABLE.into())),
            lfos: std::array::from_fn(|_| Curve::sine()),
            wobble: Wobble(vec![WobbleStep { length: params::RATE_1_4 as u8, rate: params::RATE_1_8 as u8, shape: WobbleShape::Sine, low: 0.0, high: 1.0 }; 4]),
            steps: Steps(vec![1.0, 0.0, 0.5, 0.0, 0.75, 0.0, 0.25, 0.0]),
            slots: Vec::new(),
            macro_names: std::array::from_fn(|i| format!("Macro {}", i + 1)),
            fx_order: Fx::ALL,
        };
        patch.set("osc1_on", 1.0);
        patch
    }

    /// An init patch with a name, for building presets.
    pub fn named(name: &str, category: &str) -> Self {
        Self { name: name.into(), category: category.into(), ..Self::init() }
    }

    /// Sets a parameter by key ("filter1_cutoff") to a plain value; it is brought in range.
    ///
    /// # Panics
    /// If there is no such parameter: only for keys known to be right.
    pub fn set(&mut self, key: &str, value: f32) -> &mut Self {
        let i = params::index_of(key).unwrap_or_else(|| panic!("no parameter {key:?}"));
        self.values[i] = params::table()[i].spec.sanitize(value);
        self
    }
    /// [`set`](Self::set) for building in one expression.
    pub fn with(mut self, key: &str, value: f32) -> Self {
        self.set(key, value);
        self
    }
    /// The value of a parameter by key; None if there is no such parameter.
    pub fn get(&self, key: &str) -> Option<f32> {
        params::index_of(key).map(|i| self.values[i])
    }
    /// Picks a list entry by its label ("Ladder 24"), ignoring case.
    ///
    /// # Panics
    /// If the parameter or the label does not exist.
    pub fn pick(self, key: &str, label: &str) -> Self {
        let i = params::index_of(key).unwrap_or_else(|| panic!("no parameter {key:?}"));
        let v = match params::table()[i].spec.shape {
            dsp_kit::spec::Shape::Choice(labels) => labels.iter().position(|l| l.eq_ignore_ascii_case(label)),
            _ => None,
        };
        let v = v.unwrap_or_else(|| panic!("{key} has no choice {label:?}"));
        self.with(key, v as f32)
    }
    /// Turns blocks on ("osc2", "filter1", "delay").
    pub fn on(mut self, blocks: &[&str]) -> Self {
        for b in blocks {
            self.set(&format!("{b}_on"), 1.0);
        }
        self
    }
    /// Osc `osc` (from 0) plays a factory table.
    pub fn table(mut self, osc: usize, key: &str) -> Self {
        self.tables[osc] = TableRef::Factory(key.into());
        self
    }
    pub fn lfo(mut self, lfo: usize, curve: Curve) -> Self {
        self.lfos[lfo] = curve;
        self
    }
    /// Adds a plain connection.
    pub fn route(self, source: Source, target: &str, amount: f32) -> Self {
        self.slot(Slot { source, target: target.into(), amount, centered: false, bend: 0.0, via: None, off: false })
    }
    pub fn slot(mut self, slot: Slot) -> Self {
        assert!(params::index_of(&slot.target).is_some(), "no parameter {:?}", slot.target);
        self.slots.push(slot);
        self
    }
    /// The wobble lane from (length, rate, shape, low, high), lengths and rates by label ("1/8T").
    pub fn lane(mut self, steps: &[(&str, &str, WobbleShape, f32, f32)]) -> Self {
        let rate = |label: &str| {
            params::RATE_LABELS.iter().position(|l| *l == label).unwrap_or_else(|| panic!("no rate {label:?}")) as u8
        };
        self.wobble = Wobble(steps.iter().map(|&(length, r, shape, low, high)| WobbleStep { length: rate(length), rate: rate(r), shape, low, high }).collect());
        self
    }
    /// Names a macro and sets it.
    pub fn macro_knob(mut self, index: usize, name: &str, value: f32) -> Self {
        self.macro_names[index] = name.into();
        self.with(&format!("macro{}", index + 1), value)
    }

    /// Brings everything in range: values, curves, patterns, tables, at most [`SLOTS`]
    /// connections to parameters that can be moved, each effect once.
    pub fn sanitize(&mut self) {
        for (v, p) in self.values.iter_mut().zip(params::table()) {
            *v = p.spec.sanitize(*v);
        }
        for t in &mut self.tables {
            if let TableRef::User(u) = t {
                let good = !u.samples.is_empty()
                    && u.samples.len() % wavetable::FRAME == 0
                    && u.samples.len() <= wavetable::FRAME * wavetable::MAX_FRAMES
                    && u.samples.iter().all(|&x| crate::file::storable(x) == x);
                if !good {
                    let mut samples: Vec<f32> = u.samples.iter().take(wavetable::FRAME * wavetable::MAX_FRAMES).map(|&x| crate::file::storable(x)).collect();
                    samples.resize(samples.len().max(1).next_multiple_of(wavetable::FRAME), 0.0);
                    *t = TableRef::User(Arc::new(UserTable { name: u.name.clone(), samples }));
                }
            }
        }
        for c in &mut self.lfos {
            c.sanitize();
        }
        self.wobble.0.truncate(WOBBLE_STEPS);
        if self.wobble.0.is_empty() {
            self.wobble = Self::init().wobble;
        }
        let unit = |v: f32| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
        let last_rate = (params::RATE_BEATS.len() - 1) as u8;
        for s in &mut self.wobble.0 {
            *s = WobbleStep { length: s.length.min(last_rate), rate: s.rate.min(last_rate), shape: s.shape, low: unit(s.low), high: unit(s.high) };
        }
        self.steps.0.truncate(SEQ_STEPS);
        if self.steps.0.is_empty() {
            self.steps.0.push(0.0);
        }
        for s in &mut self.steps.0 {
            *s = unit(*s);
        }
        self.slots.retain(|s| params::index_of(&s.target).is_some_and(|i| params::table()[i].modulatable()));
        self.slots.truncate(SLOTS);
        for s in &mut self.slots {
            s.amount = if s.amount.is_finite() { s.amount.clamp(-1.0, 1.0) } else { 0.0 };
            s.bend = if s.bend.is_finite() { s.bend.clamp(-1.0, 1.0) } else { 0.0 };
        }
        if Fx::ALL.iter().any(|f| !self.fx_order.contains(f)) {
            self.fx_order = Fx::ALL;
        }
    }
}
