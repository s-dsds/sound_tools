//! The factory sounds.

use crate::patch::Patch;
use std::sync::OnceLock;

type Settings = &'static [(&'static str, f32)];

/// Name, group, what differs from the defaults.
const SOUNDS: [(&str, &str, Settings); 4] = [
    (
        "Funk Congas",
        "Hands",
        &[("skins_ring", 0.85), ("skins_tone", 0.55), ("shaker_level", -2.0), ("tambourine_level", -2.0), ("bells_ring", 0.75), ("room", 0.12)],
    ),
    (
        "Dry Close",
        "Hands",
        &[
            ("skins_ring", 0.7), ("skins_tone", 0.45), ("bells_ring", 0.6), ("tambourine_ring", 0.75), ("shaker_fill", 0.6),
            ("claps_people", 3.0), ("room", 0.0),
        ],
    ),
    (
        "Evening Percussion",
        "Room",
        &[
            ("skins_level", -2.0), ("skins_tune", 1.0), ("skins_ring", 1.1), ("skins_tone", 0.7), ("tambourine_level", 2.0),
            ("tambourine_tune", 1.0), ("tambourine_ring", 1.1), ("shaker_level", 1.0), ("shaker_tune", 1.0), ("shaker_fill", 0.75),
            ("bells_level", -2.0), ("claps_people", 6.0), ("room", 0.3),
        ],
    ),
    (
        "Street Corner",
        "Room",
        &[
            ("skins_level", 1.0), ("skins_tune", 1.0), ("skins_tone", 0.75), ("bells_level", 2.0), ("bells_ring", 1.2), ("bells_pan", 0.0),
            ("tambourine_skin", 0.6), ("shaker_fill", 0.25), ("claps_people", 7.0), ("wood_level", 1.0), ("vary", 0.65), ("room", 0.35),
        ],
    ),
];

/// All of them; the first is what a new instance starts with.
pub fn factory() -> &'static [Patch] {
    static ALL: OnceLock<Vec<Patch>> = OnceLock::new();
    ALL.get_or_init(|| {
        let make = |(name, group, values): &(&str, &str, Settings)| {
            let mut patch = values.iter().fold(Patch::init(), |p, (key, value)| p.with(key, *value));
            (patch.name, patch.group) = ((*name).to_owned(), (*group).to_owned());
            patch
        };
        SOUNDS.iter().map(make).collect()
    })
}

pub fn factory_patches() -> Vec<Patch> {
    factory().to_vec()
}
