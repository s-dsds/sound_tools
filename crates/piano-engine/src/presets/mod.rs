//! The factory sounds, each with a phrase that shows what it is for.
//!
//! How loud each one is comes from the table in `levels.rs`, which the example `piano-levels` measures and
//! prints.

mod levels;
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

pub const GROUPS: [&str; 2] = ["Upright", "Grand"];

fn preset(group: usize, name: &str, phrase: Phrase, values: &[(&str, f32)]) -> Preset {
    let mut patch = values.iter().fold(Patch::init(), |p, (key, value)| p.with(key, *value));
    (patch.name, patch.group) = (name.to_owned(), GROUPS[group].to_owned());
    let db = levels::LEVELS.iter().find(|(n, _)| *n == name).map_or(0.0, |l| l.1);
    Preset { patch: patch.with("volume", db), phrase }
}

/// All of them, group by group.
pub fn factory() -> &'static [Preset] {
    static ALL: OnceLock<Vec<Preset>> = OnceLock::new();
    ALL.get_or_init(|| {
        vec![
            preset(0, "Upright Dry", phrases::COMP, &[("size", 0.0), ("hammer", 0.55), ("detune", 0.3), ("lid", 0.6), ("knock", 0.35), ("width", 0.4)]),
            preset(0, "Dance Hall Upright", phrases::OFFBEAT, &[
                ("size", 0.0), ("hammer", 0.9), ("detune", 4.0), ("lid", 0.8), ("knock", 0.4), ("board", 0.42), ("width", 0.35), ("release", 0.8),
            ]),
            preset(0, "Soft Felt", phrases::BALLAD, &[
                ("size", 0.25), ("hammer", 0.05), ("detune", 0.3), ("lid", 0.35), ("knock", 0.4), ("dynamics", 0.8), ("board", 0.42), ("release", 1.5), ("width", 0.6),
            ]),
            preset(1, "Studio Grand", phrases::COMP, &[("size", 1.0), ("hammer", 0.45), ("detune", 0.2), ("lid", 0.6), ("knock", 0.25), ("width", 0.55)]),
            preset(1, "Bright Evening Grand", phrases::OCTAVES, &[
                ("size", 0.85), ("hammer", 0.8), ("detune", 0.4), ("lid", 0.95), ("knock", 0.25), ("board", 0.3), ("width", 0.6),
            ]),
        ]
    })
}

/// Their sounds alone.
pub fn factory_patches() -> Vec<Patch> {
    factory().iter().map(|p| p.patch.clone()).collect()
}
