//! Presets of the struck-string keyboard.

use super::{preset, Preset, Use, SMALL, TENS, TWELVES};

/// Pickups as the parameter counts them.
const LOWER: f32 = 0.0;
const UPPER: f32 = 1.0;
const BOTH: f32 = 2.0;
const AGAINST: f32 = 3.0;

/// The switches by their first letters, in the order they sit on the panel: "btms" is all of them.
fn strung(name: &str, made_for: Use, level: f32, pickup: f32, switches: &str, values: &[(&str, f32)]) -> Preset {
    let on = |letter: char| f32::from(switches.contains(letter));
    let mut all = vec![
        ("strings_pickup", pickup),
        ("strings_brilliant", on('b')),
        ("strings_treble", on('t')),
        ("strings_medium", on('m')),
        ("strings_soft", on('s')),
    ];
    all.extend_from_slice(values);
    preset(name, "Struck strings", made_for, "Struck strings", level, &all)
}

pub(super) fn all() -> Vec<Preset> {
    vec![
        strung("Bright Comping", Use::Comp, -10.8, BOTH, "btm", &[("keys_hardness", 0.6), ("amp_drive", 0.25), ("keys_noise", 0.35)]),
        strung("Muted Percussive", Use::Comp, -4.0, LOWER, "btm", &[
            ("strings_mute", 0.75), ("keys_hardness", 0.7), ("keys_noise", 0.5), ("amp_drive", 0.35),
        ]),
        strung("Thin and Hollow", Use::Comp, -12.4, AGAINST, "tm", &[("keys_hardness", 0.55), ("amp_drive", 0.2)]),
        strung("Bass Riff", Use::Riff, -7.5, LOWER, "tms", &[("keys_hardness", 0.55), ("amp_drive", 0.35), ("amp_bass", 3.0)]),
        strung("Lower Warmth", Use::Comp, -9.6, LOWER, "ms", &[("keys_hardness", 0.45), ("amp_drive", 0.25)]),
        strung("Upper Wire", Use::Comp, -12.8, UPPER, "bt", &[("keys_hardness", 0.8), ("amp_drive", 0.2), ("amp_treble", 1.0)]),
        strung("Half Muted", Use::Comp, -4.6, BOTH, "btm", &[
            ("strings_mute", 0.45), ("keys_hardness", 0.6), ("keys_noise", 0.4), ("amp_drive", 0.3), ("amp_speaker", TENS),
        ]),
        strung("Small Amp Funk", Use::Comp, -9.9, LOWER, "btm", &[("keys_hardness", 0.65), ("amp_drive", 0.55), ("amp_speaker", SMALL)]),
        strung("Reggae Clicks", Use::Bubble, -4.9, UPPER, "tm", &[
            ("strings_mute", 0.6), ("keys_hardness", 0.5), ("keys_noise", 0.55), ("amp_bass", -4.0), ("amp_drive", 0.3), ("amp_speaker", SMALL),
        ]),
        strung("Offbeat Pluck", Use::Chop, -5.8, BOTH, "tm", &[
            ("strings_mute", 0.3), ("keys_release", 0.6), ("amp_bass", -5.0), ("amp_drive", 0.25), ("amp_speaker", TWELVES),
        ]),
        strung("Old Parlour", Use::Ballad, -19.2, UPPER, "btm", &[
            ("keys_hardness", 0.85), ("keys_decay", 1.5), ("keys_release", 1.6), ("keys_dynamics", 0.3), ("amp_drive", 0.0),
        ]),
        strung("Rubber Bass", Use::Riff, -4.1, LOWER, "s", &[
            ("strings_mute", 0.4), ("keys_hardness", 0.25), ("amp_bass", 4.0), ("amp_drive", 0.4), ("keys_noise", 0.2),
        ]),
        strung("Growling Riff", Use::Riff, -7.9, BOTH, "btm", &[("keys_hardness", 0.7), ("amp_drive", 0.8), ("amp_speaker", TWELVES)]),
    ]
}
