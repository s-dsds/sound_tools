//! The factory's settings, named by what they are for.

use crate::params::*;
use crate::Settings;

/// One ready-made setting.
#[derive(Clone, Copy, Debug)]
pub struct Preset {
    pub group: &'static str,
    pub name: &'static str,
    /// One sentence for a tooltip.
    pub hint: &'static str,
    values: &'static [(usize, f32)],
}

impl Preset {
    pub fn settings(&self) -> Settings {
        self.values.iter().fold(Settings::default(), |s, &(i, v)| s.with(i, v))
    }
}

/// All of them, group by group.
pub fn presets() -> &'static [Preset] {
    &PRESETS
}

pub fn find(name: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.name == name)
}

const fn preset(group: &'static str, name: &'static str, hint: &'static str, values: &'static [(usize, f32)]) -> Preset {
    Preset { group, name, hint, values }
}

const START: &str = "Start";
const CHORUSES: &str = "Chorus";
const STRINGS: &str = "Ensemble";
const PHASERS: &str = "Phaser";
const FLANGERS: &str = "Flanger";
const ROTORS: &str = "Rotor";

const ON: f32 = 1.0;
const ALL: (usize, f32) = (MIX, 1.0);
// Choices by name.
const AS_ENSEMBLE: (usize, f32) = (KIND, ENSEMBLE as f32);
const AS_PHASER: (usize, f32) = (KIND, PHASER as f32);
const AS_FLANGER: (usize, f32) = (KIND, FLANGER as f32);
const AS_ROTOR: (usize, f32) = (KIND, ROTOR as f32);
const SIX: (usize, f32) = (STAGES, 1.0);

static PRESETS: [Preset; 15] = [
    preset(START, "A Plain Chorus", "As the knobs stand: four voices round the sound, the sound itself in the middle.", &[]),
    preset(CHORUSES, "Clean Guitar Chorus", "Slow and wide, for picked and strummed clean guitars.", &[
        (RATE, 0.55), (DEPTH, 0.35), (LOW_KEEP, 150.0),
    ]),
    preset(CHORUSES, "Wide Electric Piano", "Opens a tine or reed piano that stands in the middle.", &[
        (RATE, 0.8), (DEPTH, 0.3), (WIDTH, 1.0),
    ]),
    preset(CHORUSES, "Glass and Chorus", "Quick and shallow, for bright digital pianos and bells.", &[
        (RATE, 1.1), (DEPTH, 0.25), (WIDTH, 0.9), (LOW_KEEP, 200.0),
    ]),
    preset(CHORUSES, "Fretless Sheen", "Only the upper notes of a bass move, its floor stays where it is.", &[
        (RATE, 0.4), (DEPTH, 0.3), (LOW_KEEP, 250.0), (MIX, 0.4),
    ]),
    preset(CHORUSES, "Just Wider", "For what is too much in the middle: hardly moves.", &[
        (RATE, 0.3), (DEPTH, 0.15), (WIDTH, 1.0), (MIX, 0.3),
    ]),
    preset(CHORUSES, "Chorus Only (Send)", "The voices without the sound, for a cable that runs beside it.", &[
        (RATE, 0.5), (DEPTH, 0.4), (WIDTH, 1.0), (LOW_KEEP, 20.0), ALL,
    ]),
    preset(STRINGS, "String Ensemble", "Six voices with a slow and a quick movement: one player becomes a section.", &[
        AS_ENSEMBLE, (DEPTH, 0.9), (WIDTH, 1.0), (MIX, 0.65),
    ]),
    preset(PHASERS, "Slow Phase Piano", "A tine piano that turns over in five seconds.", &[
        AS_PHASER, SIX, (RATE, 0.18), (FEEDBACK, 0.25), (DEPTH, 0.5),
    ]),
    preset(PHASERS, "Funk Guitar Phase", "Two notches over scratched sixteenths.", &[
        AS_PHASER, (RATE, 0.5), (DEPTH, 0.5), (MIDDLE, 800.0),
    ]),
    preset(PHASERS, "Clav Phase", "Quicker, for damped strings under a keyboard.", &[
        AS_PHASER, (RATE, 0.9), (DEPTH, 0.4), (MIDDLE, 900.0), (FEEDBACK, 0.15),
    ]),
    preset(FLANGERS, "Jet Turn", "Overtakes the dry sound and falls back again, for a break or a whole mix.", &[
        AS_FLANGER, (THROUGH_ZERO, ON), (RATE, 0.1), (DEPTH, 0.9), (WIDTH, 0.3),
    ]),
    preset(FLANGERS, "Metal Bass Flange", "Rings over a bass whose floor stays dry.", &[
        AS_FLANGER, (RATE, 0.12), (DEPTH, 0.5), (MIDDLE, 400.0), (FEEDBACK, 0.6), (LOW_KEEP, 180.0),
    ]),
    preset(ROTORS, "Slow Rotor", "Horn and drum turning slowly, for organ and guitar.", &[
        AS_ROTOR, (DEPTH, 1.0), (WIDTH, 1.0), (LOW_KEEP, 40.0), ALL,
    ]),
    preset(ROTORS, "Fast Rotor", "The same at full speed: change Rotor Speed and it runs up.", &[
        AS_ROTOR, (ROTOR_SPEED, ON), (DEPTH, 1.0), (WIDTH, 1.0), (LOW_KEEP, 40.0), ALL,
    ]),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_has_its_own_name_and_says_each_thing_once() {
        for (i, p) in presets().iter().enumerate() {
            assert!(presets()[..i].iter().all(|q| q.name != p.name), "{} twice", p.name);
            assert!(!p.hint.is_empty() && find(p.name).is_some());
            for (j, &(index, value)) in p.values.iter().enumerate() {
                let spec = &PARAMS[index].spec;
                assert!(p.values[..j].iter().all(|q| q.0 != index), "{}: {} twice", p.name, spec.name);
                assert_eq!(spec.sanitize(value), value, "{}: {} out of range", p.name, spec.name);
            }
            // Groups stand together.
            let first = presets().iter().position(|q| q.group == p.group).unwrap();
            assert!(presets()[first..=i].iter().all(|q| q.group == p.group), "{}", p.name);
        }
        assert_eq!(presets()[0].settings(), Settings::default());
    }
}
