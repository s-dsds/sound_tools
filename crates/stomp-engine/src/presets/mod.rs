//! The factory sounds, each with a phrase that shows what it is for.
//!
//! How loud each one is comes from the table in `levels.rs`, which
//! `cargo run --release -p stomp-engine --example stomp-levels` measures and prints.

mod kicks;
mod levels;
mod notes;
pub mod phrases;

use crate::patch::Patch;
use phrases::Phrase;
use std::sync::OnceLock;

/// A sound of the factory and what to play on it.
#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub patch: Patch,
    pub phrase: Phrase,
}

pub const GROUPS: [&str; 3] = ["Kicks", "Basses", "Melody"];

/// All of them, group by group.
pub fn factory() -> &'static [Preset] {
    static ALL: OnceLock<Vec<Preset>> = OnceLock::new();
    ALL.get_or_init(|| {
        let groups = [kicks::all(), notes::basses(), notes::melody()];
        groups
            .into_iter()
            .zip(GROUPS)
            .flat_map(|(presets, group)| presets.into_iter().map(move |p| (p, group)))
            .map(|(mut p, group)| {
                p.patch.group = group.to_owned();
                let db = levels::LEVELS.iter().find(|(name, _)| *name == p.patch.name).map_or(0.0, |l| l.1);
                p.patch = p.patch.with("volume", db);
                p
            })
            .collect()
    })
}

/// Their sounds alone.
pub fn factory_patches() -> Vec<Patch> {
    factory().iter().map(|p| p.patch.clone()).collect()
}

/// What the sounds are written in.
impl Patch {
    fn named(mut self, name: &str) -> Self {
        self.name = name.to_owned();
        self
    }

    fn set(self, values: &[(&str, f32)]) -> Self {
        values.iter().fold(self, |p, (key, value)| p.with(key, *value))
    }

    fn plays(self, phrase: Phrase) -> Preset {
        Preset { patch: self, phrase }
    }

    /// The two falls: semitones and milliseconds.
    fn drops(self, fast: (f32, f32), slow: (f32, f32)) -> Self {
        self.set(&[("drop1", fast.0), ("drop1_time", fast.1), ("drop2", slow.0), ("drop2_time", slow.1)])
    }

    fn punch(self, drive: f32, length: f32) -> Self {
        self.set(&[("punch_drive", drive), ("punch_length", length)])
    }

    /// Stage `n`: low cut; bell frequency, gain, width; drive and curve; high cut.
    fn stage(self, n: usize, low: f32, bell: (f32, f32, f32), (drive, curve): (f32, &str), high: f32) -> Self {
        let key = |s: &str| format!("stage{n}_{s}");
        self.with(&key("low_cut"), low)
            .with(&key("bell_freq"), bell.0)
            .with(&key("bell_gain"), bell.1)
            .with(&key("bell_q"), bell.2)
            .with(&key("drive"), drive)
            .pick(&key("curve"), curve)
            .with(&key("high_cut"), high)
    }

    /// From, to, milliseconds; gain and width.
    fn scream(self, from: f32, to: f32, ms: f32, gain: f32, q: f32) -> Self {
        self.set(&[("scream_from", from), ("scream_to", to), ("scream_time", ms), ("scream_gain", gain), ("scream_q", q)])
    }

    /// As long as this, whatever the key does.
    fn shot(self, ms: f32) -> Self {
        self.set(&[("one_shot", 1.0), ("length", ms)])
    }
}
