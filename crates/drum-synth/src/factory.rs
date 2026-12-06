//! The factory sounds and the default kit.

use crate::{Model, Sound};

/// A sound from its model and (key, value) pairs over the defaults.
fn make(model: Model, settings: &[(&str, f32)]) -> Sound {
    settings.iter().fold(Sound::new(model), |sound, &(key, value)| sound.with(key, value))
}

/// Every factory sound, grouped by model; the first of each model is its default sound.
const SOUNDS: [(&str, Model, &[(&str, f32)]); 32] = [
    ("Kick", Model::Kick, &[]),
    (
        "Punchy kick",
        Model::Kick,
        &[("tune", 2.0), ("decay", 0.22), ("punch_time", 6.0), ("beater", 0.6), ("click", 0.6), ("body", 0.85), ("air", 0.6), ("tone", 0.8), ("drive", 0.55)],
    ),
    ("Soft kick", Model::Kick, &[("tune", 3.0), ("decay", 0.3), ("punch", 0.2), ("beater", 0.0), ("click", 0.1), ("body", 0.5), ("air", 0.5), ("tone", 0.3), ("drive", 0.0)]),
    ("Long sub kick", Model::Kick, &[("tune", -3.0), ("decay", 1.2), ("punch", 0.5), ("punch_time", 30.0), ("click", 0.25), ("body", 0.35), ("air", 0.15), ("drive", 0.25)]),
    ("Snare", Model::Snare, &[]),
    ("Tight snare", Model::Snare, TIGHT_SNARE),
    ("Piccolo snare", Model::Snare, &[("tune", 7.0), ("decay", 0.25), ("snares", 0.6), ("snare_decay", 0.35), ("snare_tone", 0.75), ("crack", 0.5), ("ring", 0.5), ("drive", 0.3)]),
    ("Deep snare", Model::Snare, &[("tune", -4.0), ("decay", 0.5), ("snares", 0.5), ("snare_decay", 0.6), ("snare_tone", 0.3), ("ring", 0.6), ("bend", 0.08)]),
    ("Brush snare", Model::Snare, &[("brush", 1.0), ("crack", 0.0), ("rim", 0.2), ("snares", 0.75), ("snare_decay", 0.45), ("snare_tone", 0.5), ("ring", 0.2), ("drive", 0.1)]),
    ("Tom", Model::Tom, &[]),
    ("Floor tom", Model::Tom, &[("tune", -7.0), ("decay", 1.5), ("heads", 0.5)]),
    ("Low tom", Model::Tom, &[("tune", -3.0), ("decay", 1.25)]),
    ("High tom", Model::Tom, &[("tune", 5.0), ("decay", 0.9), ("bend", 0.08)]),
    ("Closed hat", Model::Hat, &[]),
    ("Loose closed hat", Model::Hat, &[("open", 0.12), ("decay", 0.1), ("sizzle", 0.7), ("edge", 0.4)]),
    ("Pedal hat", Model::Hat, PEDAL_HAT),
    ("Half-open hat", Model::Hat, &[("open", 0.45), ("sizzle", 0.7), ("edge", 0.35)]),
    ("Open hat", Model::Hat, OPEN_HAT),
    ("Crash", Model::Cymbal, &[]),
    ("Dark crash", Model::Cymbal, &[("tune", -2.0), ("decay", 3.5), ("tone", 0.25), ("character", 3.0)]),
    ("Ride", Model::Cymbal, RIDE),
    ("Ride bell", Model::Cymbal, &[("size", 0.4), ("decay", 4.0), ("bloom", 0.4), ("ping", 0.0), ("bell", 0.8), ("tone", 0.1), ("wash", 0.1)]),
    ("Splash", Model::Cymbal, &[("tune", 7.0), ("size", 0.0), ("decay", 1.2), ("bloom", 0.5), ("tone", 0.65), ("character", 5.0)]),
    ("China", Model::Cymbal, &[("tune", -1.0), ("decay", 2.5), ("bloom", 0.4), ("trash", 1.0), ("character", 7.0)]),
    ("Clap", Model::Clap, &[]),
    ("Room clap", Model::Clap, &[("decay", 0.45), ("hands", 6.0), ("spread", 12.0), ("room", 0.8), ("tone", 0.4)]),
    ("Side stick", Model::Perc, &[]),
    ("Cowbell", Model::Perc, &[("material", 1.0)]),
    ("Woodblock", Model::Perc, &[("material", 2.0)]),
    ("Clave", Model::Perc, &[("material", 3.0)]),
    ("Conga", Model::Perc, &[("material", 4.0)]),
    ("Low conga", Model::Perc, &[("material", 4.0), ("tune", -5.0)]),
];

const TIGHT_SNARE: &[(&str, f32)] =
    &[("tune", 3.0), ("decay", 0.2), ("snares", 0.65), ("snare_decay", 0.3), ("snare_tone", 0.6), ("crack", 0.6), ("ring", 0.25), ("drive", 0.4)];

const RIDE: &[(&str, f32)] =
    &[("size", 0.85), ("decay", 4.5), ("bloom", 0.2), ("ping", 1.0), ("tone", 0.15), ("wash", 0.35), ("stick", 0.5)];

const PEDAL_HAT: &[(&str, f32)] = &[("stick", 0.0), ("chick", 1.0), ("decay", 0.1)];

const OPEN_HAT: &[(&str, f32)] = &[("open", 0.9), ("sizzle", 0.6), ("edge", 0.6)];

pub(crate) fn sounds() -> Vec<(&'static str, Sound)> {
    SOUNDS.iter().map(|&(name, model, settings)| (name, make(model, settings))).collect()
}

pub(crate) fn kit() -> [(&'static str, Sound); 16] {
    use Model::*;
    let layout: [(&str, Model, &[(&str, f32)]); 16] = [
        ("Kick", Kick, &[]),
        ("Side stick", Perc, &[]),
        ("Snare", Snare, &[]),
        ("Clap", Clap, &[]),
        ("Snare 2", Snare, TIGHT_SNARE),
        ("Floor tom", Tom, &[("tune", -7.0), ("decay", 1.5), ("heads", 0.5)]),
        ("Closed hat", Hat, &[]),
        ("Floor tom 2", Tom, &[("tune", -4.5), ("decay", 1.35), ("heads", 0.5)]),
        ("Pedal hat", Hat, PEDAL_HAT),
        ("Low tom", Tom, &[("tune", -2.0), ("decay", 1.2)]),
        ("Open hat", Hat, OPEN_HAT),
        ("Mid tom", Tom, &[("tune", 1.0)]),
        ("High-mid tom", Tom, &[("tune", 4.0)]),
        ("Crash", Cymbal, &[]),
        ("High tom", Tom, &[("tune", 6.5), ("decay", 0.9), ("bend", 0.08)]),
        ("Ride", Cymbal, RIDE),
    ];
    layout.map(|(name, model, s)| (name, make(model, s)))
}
