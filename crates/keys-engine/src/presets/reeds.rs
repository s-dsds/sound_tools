//! Presets of the reed piano.

use super::{preset, Preset, Use, SMALL, TENS};

fn reed(name: &str, made_for: Use, level: f32, values: &[(&str, f32)]) -> Preset {
    preset(name, "Reed piano", made_for, "Reed piano", level, values)
}

pub(super) fn all() -> Vec<Preset> {
    vec![
        reed("Soul Stabs", Use::Stab, -9.7, &[
            ("reed_gap", 0.3), ("reed_height", 0.31), ("keys_hardness", 0.6), ("amp_drive", 0.35), ("amp_speaker", SMALL),
        ]),
        reed("Sweet Reed", Use::Ballad, -9.7, &[
            ("reed_gap", 0.6), ("reed_height", 0.37), ("keys_hardness", 0.35), ("amp_drive", 0.15), ("amp_treble", -1.5), ("amp_bass", 2.0),
        ]),
        reed("Reed Bite", Use::Comp, -7.8, &[
            ("reed_gap", 0.12), ("reed_height", 0.27), ("keys_hardness", 0.75), ("amp_drive", 0.45), ("amp_treble", 2.0), ("amp_speaker", SMALL),
        ]),
        reed("Trembling Reed", Use::Ballad, -9.5, &[
            ("reed_gap", 0.4), ("reed_height", 0.34), ("amp_drive", 0.25), ("amp_speaker", SMALL), ("amp_bass", 2.0),
            ("trem_on", 1.0), ("trem_rate", 5.6), ("trem_depth", 0.5), ("trem_width", 0.0),
        ]),
        reed("Ska Offbeat", Use::Chop, -4.3, &[
            ("reed_gap", 0.25), ("reed_height", 0.31), ("keys_hardness", 0.7), ("keys_release", 0.5), ("amp_drive", 0.35), ("amp_bass", -6.0),
            ("amp_treble", 3.0), ("amp_speaker", TENS),
        ]),
        reed("Rocksteady Bubble", Use::Bubble, -5.8, &[
            ("reed_gap", 0.4), ("reed_height", 0.24), ("keys_hardness", 0.45), ("keys_release", 0.6), ("amp_drive", 0.35), ("amp_bass", -2.0),
            ("amp_treble", -2.0), ("amp_speaker", SMALL),
        ]),
        reed("Smoky Corner", Use::Ballad, -6.2, &[
            ("reed_gap", 0.7), ("reed_height", 0.27), ("keys_hardness", 0.2), ("keys_noise", 0.5), ("amp_drive", 0.35), ("amp_treble", -5.0),
            ("amp_speaker", SMALL), ("trem_on", 1.0), ("trem_rate", 4.6), ("trem_depth", 0.3), ("trem_width", 0.0),
        ]),
        reed("Hollow Reed", Use::Bubble, -2.6, &[
            ("reed_gap", 0.2), ("reed_height", 0.03), ("keys_age", 0.1), ("keys_hardness", 0.5), ("amp_drive", 0.2),
        ]),
        reed("Torn Speaker", Use::Stab, -8.9, &[
            ("reed_gap", 0.25), ("reed_height", 0.27), ("keys_hardness", 0.6), ("amp_drive", 0.9), ("amp_bass", -4.0), ("amp_speaker", SMALL),
        ]),
        reed("Reed Bass", Use::Riff, -11.2, &[
            ("reed_gap", 0.35), ("reed_height", 0.31), ("keys_hardness", 0.5), ("keys_release", 0.5), ("amp_drive", 0.4), ("amp_bass", 6.0),
            ("amp_treble", -3.0),
        ]),
    ]
}
