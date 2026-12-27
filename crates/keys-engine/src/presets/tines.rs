//! Presets of the tine piano.

use super::{preset, Preset, Use, SMALL, TENS, TWELVES};

fn tine(name: &str, made_for: Use, level: f32, values: &[(&str, f32)]) -> Preset {
    preset(name, "Tine piano", made_for, "Tine piano", level, values)
}

pub(super) fn all() -> Vec<Preset> {
    vec![
        tine("Warm Ballad", Use::Ballad, -9.9, &[
            ("tine_gap", 0.58), ("tine_height", 0.29), ("keys_hardness", 0.4), ("tine_bell", 0.35), ("tine_bar", 0.7),
            ("amp_drive", 0.15), ("amp_bass", 1.5), ("amp_treble", -1.0),
        ]),
        tine("Barking Hard", Use::Stab, -11.6, &[
            ("tine_gap", 0.2), ("tine_height", 0.24), ("keys_hardness", 0.65), ("tine_bell", 0.45), ("amp_drive", 0.35), ("amp_treble", 1.0),
        ]),
        tine("Clear Bell", Use::Bell, -6.5, &[
            ("tine_gap", 0.6), ("tine_height", 0.41), ("keys_hardness", 0.85), ("tine_bell", 0.9), ("tine_bar", 0.6), ("keys_decay", 1.4),
            ("amp_drive", 0.0), ("amp_bass", -3.0), ("amp_treble", 4.0),
        ]),
        tine("Wandering Suitcase", Use::Ballad, -10.2, &[
            ("tine_gap", 0.45), ("tine_height", 0.31), ("amp_drive", 0.25), ("amp_speaker", TWELVES), ("amp_bass", 2.0),
            ("trem_on", 1.0), ("trem_rate", 3.6), ("trem_depth", 0.6), ("trem_width", 1.0),
        ]),
        tine("Reggae Chord Chop", Use::Chop, -6.8, &[
            ("tine_gap", 0.3), ("tine_height", 0.27), ("keys_hardness", 0.6), ("keys_release", 0.45), ("amp_drive", 0.4),
            ("amp_bass", -7.0), ("amp_treble", 2.0), ("amp_speaker", SMALL),
        ]),
        tine("Dub Chord", Use::Chop, -3.4, &[
            ("tine_gap", 0.45), ("tine_height", 0.15), ("keys_hardness", 0.35), ("keys_release", 0.8), ("amp_drive", 0.45),
            ("amp_bass", -3.0), ("amp_treble", -6.0), ("amp_speaker", TWELVES),
        ]),
        tine("Octave Voicing", Use::Stab, -12.5, &[
            ("tine_gap", 0.42), ("tine_height", 0.04), ("keys_age", 0.12), ("keys_hardness", 0.5), ("amp_drive", 0.2),
        ]),
        tine("Late Night", Use::Ballad, -7.7, &[
            ("tine_gap", 0.75), ("tine_height", 0.37), ("keys_hardness", 0.18), ("tine_bell", 0.15), ("tine_bar", 0.8), ("keys_decay", 1.3),
            ("amp_drive", 0.2), ("amp_treble", -5.0), ("amp_bass", 2.0), ("keys_noise", 0.4),
        ]),
        tine("Slow Bloom", Use::Ballad, -11.1, &[
            ("tine_gap", 0.5), ("tine_height", 0.20), ("keys_hardness", 0.3), ("tine_bar", 1.0), ("keys_decay", 2.2), ("keys_release", 3.0),
            ("trem_on", 1.0), ("trem_rate", 0.7), ("trem_depth", 0.45), ("trem_width", 1.0),
        ]),
        tine("Never Serviced", Use::Comp, -7.6, &[
            ("keys_age", 1.0), ("tine_gap", 0.4), ("tine_height", 0.24), ("keys_noise", 0.65), ("keys_release", 1.8), ("amp_drive", 0.35),
            ("amp_speaker", TENS),
        ]),
        tine("Breakbeat Chords", Use::Stab, -12.7, &[
            ("tine_gap", 0.38), ("tine_height", 0.34), ("keys_hardness", 0.75), ("tine_bell", 0.75), ("keys_release", 1.6), ("amp_drive", 0.1),
            ("amp_bass", -4.0), ("amp_treble", 3.0), ("trem_on", 1.0), ("trem_rate", 5.4), ("trem_depth", 0.4), ("trem_width", 1.0),
        ]),
        tine("Funk Sixteenths", Use::Comp, -8.2, &[
            ("tine_gap", 0.25), ("tine_height", 0.34), ("keys_hardness", 0.7), ("keys_release", 0.6), ("amp_drive", 0.3), ("amp_bass", -2.0),
            ("amp_treble", 2.0), ("amp_speaker", TENS),
        ]),
        tine("Pushed Too Far", Use::Stab, -8.5, &[
            ("tine_gap", 0.25), ("tine_height", 0.20), ("keys_hardness", 0.6), ("amp_drive", 0.85), ("amp_bass", -3.0), ("amp_speaker", TWELVES),
        ]),
        tine("Tine Bass", Use::Riff, -9.3, &[
            ("tine_gap", 0.4), ("tine_height", 0.37), ("keys_hardness", 0.45), ("tine_bell", 0.2), ("keys_release", 0.6), ("amp_drive", 0.35),
            ("amp_bass", 4.0), ("amp_treble", -3.0),
        ]),
    ]
}
