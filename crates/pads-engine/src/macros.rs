//! Ten controls that mean the same in every kit, for what is inside a synthesized drum: each turns, in the
//! drums of bank A that have such a thing, the one parameter that comes nearest to its name.
//!
//! At 0 a drum is as its kit has it; at 1 and -1 that parameter stands at the end of its range, in between it
//! goes there in a straight line. A hit takes the values it is struck with.

use drum_synth::{Model, Sound};

pub const MACROS: usize = 10;

/// What they are called, in the order of [`crate::Controls::macros`].
pub const MACRO_NAMES: [&str; MACROS] = [
    "Kick Punch", "Kick Click", "Kick Body", "Snare Crack", "Snare Body", "Snare Noise", "Snare Hold", "Hat Tone", "Cymbal Tone",
    "Drum Drive",
];

/// Macro, model, the key of its parameter, and whether that goes the other way.
type Row = (usize, Model, &'static str, bool);

const ROWS: &[Row] = &[
    (0, Model::ClubKick, "punch", false),
    (0, Model::Kick, "punch", false),
    (0, Model::PlayedKick, "bend", false),
    (1, Model::ClubKick, "click", false),
    (1, Model::Kick, "click", false),
    (1, Model::PlayedKick, "slap", false),
    (2, Model::ClubKick, "body", false),
    (2, Model::Kick, "body", false),
    (2, Model::PlayedKick, "muffle", true),
    (3, Model::ClubSnare, "crack", false),
    (3, Model::Snare, "crack", false),
    (3, Model::PlayedSnare, "tip", false),
    (4, Model::ClubSnare, "body", false),
    (4, Model::Snare, "ring", false),
    (4, Model::PlayedSnare, "depth", false),
    (5, Model::ClubSnare, "noise", false),
    (5, Model::Snare, "snares", false),
    (5, Model::PlayedSnare, "wires", false),
    (6, Model::ClubSnare, "noise_hold", false),
    (6, Model::Snare, "snare_decay", false),
    (6, Model::PlayedSnare, "strainer", true),
    (7, Model::ClubHat, "tone", false),
    (7, Model::Hat, "tone", false),
    (7, Model::PlayedHat, "tone", false),
    (8, Model::ClubRide, "tone", false),
    (8, Model::Cymbal, "tone", false),
    (8, Model::PlayedCymbal, "tone", false),
];

/// The last one is about every drum: how dense it is, or how hot it went to tape.
const DRIVE: usize = MACROS - 1;
const DRIVE_KEYS: [&str; 2] = ["finish", "drive"];

/// `sound` with these macros (-1..=1 each; all at 0 it stays as it is, to the bit).
pub(crate) fn turned(sound: &Sound, macros: &[f32; MACROS]) -> Sound {
    let mut out = *sound;
    if macros.iter().all(|m| *m == 0.0) {
        return out;
    }
    let mut turn = |key: &str, amount: f32| {
        let Some(i) = out.model.index_of(key).filter(|_| amount != 0.0) else { return };
        let spec = &out.model.specs()[i];
        let at = spec.to_normalized(out.values[i]);
        let end = if amount > 0.0 { 1.0 } else { 0.0 };
        out.values[i] = spec.sanitize(spec.from_normalized(at + (end - at) * amount.abs()));
    };
    for &(which, model, key, back) in ROWS.iter().filter(|r| r.1 == sound.model) {
        debug_assert!(model.index_of(key).is_some());
        turn(key, if back { -macros[which] } else { macros[which] });
    }
    DRIVE_KEYS.into_iter().for_each(|key| turn(key, macros[DRIVE]));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_names_a_parameter_its_model_has() {
        for (which, model, key, _) in ROWS {
            assert!(*which < DRIVE && model.index_of(key).is_some(), "{} has no {key}", model.name());
        }
    }

    #[test]
    fn a_macro_goes_from_the_kits_own_value_to_either_end() {
        for (which, model, key, back) in ROWS {
            let own = Sound::new(*model);
            let spec = &model.specs()[model.index_of(key).unwrap()];
            let at = |amount: f32| {
                let mut all = [0.0; MACROS];
                all[*which] = amount;
                turned(&own, &all)
            };
            assert_eq!(at(0.0), own);
            let (up, down) = if *back { (spec.min, spec.max) } else { (spec.max, spec.min) };
            assert!((at(1.0).get(key) - up).abs() < 1e-3 * spec.max.abs(), "{} {key}", model.name());
            assert!((at(-1.0).get(key) - down).abs() < 1e-3 * spec.max.abs(), "{} {key}", model.name());
            let others = |s: Sound| (0..model.specs().len()).filter(|i| s.values[*i] != own.values[*i]).count();
            assert!(others(at(0.5)) <= 1, "{} {key}: it turns one thing", model.name());
        }
    }
}
