//! The factory's settings, named by what they are for. Those with "(Send)" give only the space, for a cable
//! that runs beside the dry sound.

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
const ROOMS: &str = "Rooms";
const PLATES: &str = "Plates";
const HALLS: &str = "Chamber and Halls";
const DRUMS: &str = "Snares";
const INSERTS: &str = "Inserts";

const ON: f32 = 1.0;
const ALL: (usize, f32) = (MIX, 1.0);
// Choices by name.
const CHAMBER: (usize, f32) = (TYPE, 1.0);
const PLATE: (usize, f32) = (TYPE, 2.0);
const HALL: (usize, f32) = (TYPE, 3.0);
const SIXTEENTH: (usize, f32) = (PRE_SYNC, 5.0);

static PRESETS: [Preset; 18] = [
    preset(START, "A Plain Room", "As the knobs stand: a room of 0.6 s, a quarter of it mixed in.", &[]),
    preset(ROOMS, "Band Room (Send)", "One small room for a whole funk or ska band: felt, not heard as an echo.", &[
        (DECAY, 0.35), (SIZE, 0.35), (LOW_CUT, 200.0), (HIGH_CUT, 12_000.0), ALL,
    ]),
    preset(ROOMS, "Tight Booth (Send)", "The smallest: a quarter of a second around something too dry.", &[
        (DECAY, 0.25), (SIZE, 0.0), (LOW_CUT, 220.0), (HIGH_CUT, 11_000.0), ALL,
    ]),
    preset(ROOMS, "Wood Drum Room (Send)", "Half a second round a drum kit, warm at the bottom.", &[
        (DECAY, 0.5), (SIZE, 0.55), (LOW_DECAY, 1.05), (HIGH_DECAY, 0.5), (HIGH_AT, 4500.0), (LOW_CUT, 120.0), (HIGH_CUT, 12_000.0), ALL,
    ]),
    preset(PLATES, "Snare Plate (Send)", "Smooth and bright behind a snare, a moment late.", &[
        PLATE, (DECAY, 1.4), (PRE, 15.0), (LOW_DECAY, 0.8), (HIGH_DECAY, 0.65), (HIGH_AT, 6000.0), (LOW_CUT, 250.0), ALL,
    ]),
    preset(PLATES, "Vocal Plate (Send)", "Behind a voice, a lead or a saxophone, which stay in front of it.", &[
        PLATE, (DECAY, 1.9), (PRE, 30.0), (LOW_DECAY, 0.8), (HIGH_DECAY, 0.55), (LOW_CUT, 250.0), (HIGH_CUT, 12_000.0), ALL,
    ]),
    preset(PLATES, "Silk Plate (Send)", "Long and in slow motion, for keys and strings.", &[
        PLATE, (DECAY, 2.4), (SIZE, 0.8), (LOW_DECAY, 0.85), (LOW_CUT, 220.0), (MOVEMENT, 0.6), (PRE, 10.0), ALL,
    ]),
    preset(PLATES, "Pre-delayed Sixteenth (Send)", "For hard leads: the plate waits a sixteenth and steps back while they play.", &[
        PLATE, (DECAY, 1.6), SIXTEENTH, (LOW_CUT, 400.0), (DUCK, 6.0), ALL,
    ]),
    preset(HALLS, "Brass Chamber (Send)", "Hard walls for a horn section.", &[
        CHAMBER, (DECAY, 1.1), (HIGH_DECAY, 0.6), (LOW_CUT, 200.0), (HIGH_CUT, 12_000.0), ALL,
    ]),
    preset(HALLS, "Clean Hall (Send)", "A large hall that stays out of the way.", &[
        HALL, (DECAY, 2.4), (SIZE, 0.6), (LOW_CUT, 200.0), ALL,
    ]),
    preset(HALLS, "Wide Dark Hall (Send)", "Under pads: long, soft and without glitter.", &[
        HALL, (DECAY, 4.5), (SIZE, 1.0), (HIGH_DECAY, 0.3), (HIGH_AT, 3500.0), (LOW_CUT, 180.0), (HIGH_CUT, 9000.0), (WIDTH, 1.2),
        (MOVEMENT, 0.5), ALL,
    ]),
    preset(HALLS, "Deep Drop (Send)", "Six seconds behind an impact, held down while anything else plays.", &[
        HALL, (DECAY, 6.0), (SIZE, 1.0), (LOW_CUT, 400.0), (HIGH_DECAY, 0.45), (DUCK, 9.0), (WIDTH, 1.2), ALL,
    ]),
    preset(DRUMS, "Bright Short Room (Send)", "Short with all its top: snares that should be large and still short.", &[
        (DECAY, 0.45), (HIGH_DECAY, 0.9), (HIGH_AT, 7000.0), (LOW_CUT, 250.0), (HIGH_CUT, 18_000.0), ALL,
    ]),
    preset(DRUMS, "Short Bright Plate (Send)", "Under a second and bright, for a snare in a busy song.", &[
        PLATE, (DECAY, 0.8), (HIGH_DECAY, 0.85), (HIGH_AT, 7000.0), (LOW_DECAY, 0.8), (LOW_CUT, 300.0),
        (HIGH_CUT, 17_000.0), (PRE, 8.0), ALL,
    ]),
    preset(DRUMS, "Gated Snare (Send)", "The big snare of the eighties: a wall of plate, then nothing.", &[
        PLATE, (GATE_ON, ON), (GATE_TIME, 220.0), (GATE_FALL, 40.0), (HIGH_DECAY, 0.8), (LOW_CUT, 180.0), ALL,
    ]),
    preset(DRUMS, "Gated Short (Send)", "The same in half the time, for quick songs.", &[
        PLATE, (GATE_ON, ON), (GATE_TIME, 130.0), (GATE_FALL, 25.0), (HIGH_DECAY, 0.8), (LOW_CUT, 200.0), ALL,
    ]),
    preset(INSERTS, "A Little Room", "Put straight behind an instrument that is too dry.", &[
        (DECAY, 0.45), (SIZE, 0.4), (LOW_CUT, 180.0), (HIGH_CUT, 12_000.0), (MIX, 0.15),
    ]),
    preset(INSERTS, "A Little Plate", "Straight behind a lead or keys, for shine and length.", &[
        PLATE, (DECAY, 1.6), (PRE, 20.0), (LOW_CUT, 250.0), (MIX, 0.12),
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
            assert_eq!(p.name.ends_with("(Send)"), p.settings().get(MIX) == 1.0, "{}", p.name);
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
