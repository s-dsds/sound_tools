//! The factory kits.

use crate::patch::Patch;
use std::sync::OnceLock;

type Settings = &'static [(&'static str, f32)];

/// Name, group, what differs from the defaults.
const KITS: [(&str, &str, Settings); 5] = [
    (
        "Dry Funk",
        "Close",
        &[
            ("kick_size", 20.0), ("kick_tune", 2.0), ("kick_damping", 0.6), ("kick_ring", 0.3), ("kick_front", 0.0),
            ("kick_bury", 0.65), ("kick_beater", 0.3), ("kick_slap", 0.4),
            ("snare_depth", 5.5), ("snare_tune", 3.0), ("snare_damping", 0.85), ("snare_ring", 0.4), ("snare_shell", 0.35),
            ("wires", 0.85), ("strainer", 0.75), ("rim", 0.16),
            ("toms_size", 1.0), ("toms_damping", 0.5), ("toms_ring", 0.7), ("toms_bottom", 0.4),
            ("hats_weight", 0.35), ("hats_tone", 0.55), ("hats_damping", 0.45),
            ("crash_size", 16.0), ("crash_tone", 0.55), ("ride_size", 20.0), ("ride_weight", 0.55), ("cymbals_damping", 0.35),
            ("tip", 0.5), ("mic_close", 0.0), ("mic_over", -7.0), ("mic_room", -22.0), ("room_size", 0.1),
            ("room_decay", 0.25), ("buzz", 0.4), ("volume", -5.0),
        ],
    ),
    (
        "Tight Ska",
        "Close",
        &[
            ("kick_size", 20.0), ("kick_tune", 3.5), ("kick_damping", 0.3), ("kick_ring", 0.35), ("kick_front", 0.6),
            ("kick_beater", 0.45), ("kick_bury", 0.35), ("kick_slap", 0.4),
            ("snare_depth", 5.0), ("snare_tune", 6.0), ("snare_damping", 0.3), ("snare_ring", 0.6), ("snare_shell", 0.7),
            ("strainer", 0.6), ("rim", 0.24),
            ("toms_tune", 2.0), ("toms_damping", 0.25), ("toms_ring", 0.8),
            ("hats_weight", 0.5), ("hats_tone", 0.65),
            ("crash_size", 15.0), ("crash_tone", 0.75), ("ride_weight", 0.7), ("ride_tone", 0.6),
            ("tip", 0.6), ("mic_close", -2.0), ("mic_over", -3.0), ("mic_room", -12.0), ("room_size", 0.3),
            ("room_decay", 0.45), ("volume", -8.5),
        ],
    ),
    (
        "Big Evening",
        "Room",
        &[
            ("kick_size", 22.0), ("kick_tune", -1.0), ("kick_damping", 0.5), ("kick_ring", 0.4), ("kick_front", 0.2),
            ("kick_beater", 0.5), ("kick_slap", 0.3), ("kick_level", 3.0), ("kick_bury", 0.5),
            ("snare_depth", 6.5), ("snare_tune", 0.0), ("snare_damping", 0.35), ("snare_ring", 0.8), ("snare_shell", 0.45),
            ("wires", 0.9), ("strainer", 0.45), ("rim", 0.25),
            ("toms_size", 1.0), ("toms_tune", -1.0), ("toms_damping", 0.2), ("toms_ring", 1.5), ("toms_bottom", 0.8),
            ("toms_bend", 0.5),
            ("hats_tone", 0.75), ("hats_weight", 0.45), ("crash_size", 17.0), ("crash_weight", 0.4), ("crash_tone", 0.75),
            ("cymbals_damping", 0.1),
            ("tip", 0.55), ("mic_close", 0.0), ("mic_over", -5.0), ("mic_room", -10.0), ("room_size", 0.5),
            ("room_decay", 0.7), ("volume", -13.0),
        ],
    ),
    (
        "Open Room",
        "Room",
        &[
            ("kick_size", 22.0), ("kick_front", 1.0), ("kick_damping", 0.15), ("kick_ring", 0.6), ("kick_bury", 0.15),
            ("kick_beater", 0.35),
            ("snare_depth", 6.5), ("snare_tune", 1.0), ("snare_damping", 0.1), ("snare_ring", 0.9),
            ("toms_damping", 0.1), ("toms_ring", 1.6), ("toms_bottom", 0.8), ("hats_tone", 0.6), ("crash_tone", 0.6),
            ("ride_size", 21.0), ("cymbals_damping", 0.1),
            ("mic_close", -6.0), ("mic_over", 0.0), ("mic_room", -6.0), ("room_size", 0.5), ("room_decay", 0.8), ("volume", -8.5),
        ],
    ),
    (
        "Soft Sticks",
        "Room",
        &[
            ("kick_size", 22.0), ("kick_tune", -1.0), ("kick_front", 1.0), ("kick_damping", 0.2), ("kick_ring", 0.6),
            ("kick_bury", 0.1), ("kick_beater", 0.15), ("kick_slap", 0.25),
            ("snare_depth", 6.5), ("snare_tune", -1.0), ("snare_damping", 0.2), ("snare_ring", 0.9), ("strainer", 0.4),
            ("rim", 0.08),
            ("toms_tune", -1.0), ("toms_damping", 0.15), ("toms_ring", 1.5), ("toms_bottom", 0.8), ("hats_weight", 0.3),
            ("hats_tone", 0.4),
            ("crash_weight", 0.25), ("crash_tone", 0.45), ("ride_size", 21.0), ("ride_weight", 0.4), ("ride_tone", 0.4),
            ("cymbals_damping", 0.1), ("cymbals_air", 2.0),
            ("tip", 0.2), ("mic_close", -8.0), ("mic_over", 0.0), ("mic_room", -9.0), ("room_size", 0.5), ("room_decay", 0.8), ("volume", -6.0),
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
        KITS.iter().map(make).collect()
    })
}

pub fn factory_patches() -> Vec<Patch> {
    factory().to_vec()
}
