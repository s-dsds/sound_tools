//! The factory sounds, each with a phrase that shows what it is for.
//!
//! The groups are files. How loud each one is comes from the table in `levels.rs`, which
//! `cargo run --example glass-levels` measures and prints.

mod basses;
mod bells;
mod keys;
mod levels;
pub mod phrases;
mod waves;

use crate::params::{self, RADIANS};
use crate::patch::Patch;
use phrases::Phrase;
use std::sync::OnceLock;

/// A sound of the factory and what to play on it.
#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub patch: Patch,
    pub phrase: Phrase,
}

pub const GROUPS: [&str; 4] = ["Keys", "Brass, Pads & Leads", "Bells & Plucks", "Basses"];

/// All of them, group by group.
pub fn factory() -> &'static [Preset] {
    static ALL: OnceLock<Vec<Preset>> = OnceLock::new();
    ALL.get_or_init(|| {
        let groups = [keys::all(), waves::all(), bells::all(), basses::all()];
        groups
            .into_iter()
            .zip(GROUPS)
            .flat_map(|(presets, group)| presets.into_iter().map(move |p| (p, group)))
            .map(|(mut p, group)| {
                p.patch.group = group.to_owned();
                p.patch = p.patch.levelled();
                p
            })
            .collect()
    })
}

/// Their sounds alone.
pub fn factory_patches() -> Vec<Patch> {
    factory().iter().map(|p| p.patch.clone()).collect()
}

/// A new sound in which nothing is heard yet.
fn new(name: &str, algorithm: &str) -> Patch {
    let mut patch = Patch::init().with("op1_level", params::SILENT).pick("algorithm", algorithm);
    patch.name = name.to_owned();
    patch
}

/// The fall of an operator: milliseconds to the top, for 60 dB, down to a level, for 60 dB again,
/// to a level it stays at, and for 60 dB after the key.
type Fall = (f32, f32, f32, f32, f32, f32);

/// What the sounds are written in.
impl Patch {
    /// At its level from the table; a sound that is not in it yet stays at 0 dB.
    fn levelled(self) -> Self {
        let db = levels::LEVELS.iter().find(|(name, _)| *name == self.name).map_or(0.0, |l| l.1);
        self.with("volume", db)
    }

    fn plays(self, phrase: Phrase) -> Preset {
        Preset { patch: self, phrase }
    }

    fn set(self, values: &[(&str, f32)]) -> Self {
        values.iter().fold(self, |p, (key, value)| p.with(key, *value))
    }

    /// Operator `n` heard at `db`, `ratio` times the key, softened by `vel`.
    fn heard(self, n: usize, ratio: f32, db: f32, vel: f32) -> Self {
        self.op(n, &[("level", db), ("ratio", ratio), ("vel", vel)])
    }

    /// Operator `n` bending another by `radians` at full velocity.
    fn bends(self, n: usize, ratio: f32, radians: f32, vel: f32) -> Self {
        self.op(n, &[("level", 20.0 * (radians / RADIANS).log10()), ("ratio", ratio), ("vel", vel)])
    }

    fn op(self, n: usize, values: &[(&str, f32)]) -> Self {
        values.iter().fold(self, |p, (key, value)| p.with(&format!("op{n}_{key}"), *value))
    }

    /// Operators `ns` with this fall.
    fn falls(self, ns: &[usize], (attack, decay1, level, decay2, sustain, release): Fall) -> Self {
        let values = [("attack", attack), ("decay1", decay1), ("break", level), ("decay2", decay2), ("sustain", sustain), ("release", release)];
        ns.iter().fold(self, |p, n| p.op(*n, &values))
    }

    /// The same value for several operators.
    fn each(self, ns: &[usize], key: &str, value: f32) -> Self {
        ns.iter().fold(self, |p, n| p.op(*n, &[(key, value)]))
    }
}
