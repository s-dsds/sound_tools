//! Sounds straight from the pickups: preamp, speaker and tremolo off, hardly any noise of the keys.
//!
//! They stand behind all the older ones, whose places in the list stay as they were.

use super::{preset, Preset, Use};

fn clean(name: &str, made_for: Use, model: &str, level: f32, values: &[(&str, f32)]) -> Preset {
    let mut all = vec![("amp_on", 0.0), ("amp_drive", 0.0), ("keys_noise", 0.12), ("keys_age", 0.12)];
    all.extend_from_slice(values);
    preset(name, model, made_for, model, level, &all)
}

pub(super) fn all() -> Vec<Preset> {
    vec![
        clean("Reed Bark", Use::Stab, "Reed piano", -14.9, &[
            ("reed_gap", 0.7), ("reed_height", 0.43), ("reed_drive", 0.65), ("keys_hardness", 0.55), ("keys_dynamics", 1.0),
        ]),
        clean("Clean Reed Stabs", Use::Stab, "Reed piano", -16.6, &[
            ("reed_gap", 0.5), ("reed_height", 0.38), ("reed_drive", 0.35), ("keys_hardness", 0.65), ("keys_release", 0.6),
        ]),
        clean("Clean Tine Comp", Use::Comp, "Tine piano", -13.3, &[
            ("tine_gap", 0.4), ("tine_height", 0.32), ("keys_hardness", 0.6), ("tine_bell", 0.5), ("keys_release", 0.7),
        ]),
        clean("Clean Damped Strings", Use::Comp, "Struck strings", -19.3, &[
            ("strings_pickup", 2.0), ("strings_mute", 0.2), ("keys_hardness", 0.4), ("keys_release", 0.5),
        ]),
    ]
}
