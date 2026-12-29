//! The factory's settings, named by what they are for. What a preset does not mention is as in
//! [`Settings::default`].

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

const BASS: &str = "Bass";
const DANCE: &str = "Dance";
const ROOM: &str = "Music & Effects";
const BEATS: &str = "On the Beat";
const PLAYED: &str = "By Notes";

const ON: f32 = 1.0;
const OFF: f32 = 0.0;
const BEAT: f32 = 1.0;
const NOTES: f32 = 3.0;
// Choices of Every.
const EIGHTH: f32 = 2.0;
const HALF: f32 = 4.0;

static PRESETS: [Preset; 17] = [
    preset(BASS, "Sub Out of the Way", "Kick to Key: the sub is gone while the kick begins, the rest gives a little.", &[]),
    preset(BASS, "Neuro Bass", "Kick to Key: the sub gone and quickly back, the middle 4 dB down.", &[
        (HIGH.depth, 4.0), (HIGH.back, 90.0),
    ]),
    preset(BASS, "Reese and Pads", "Kick to Key: both bands 6 dB down, for what fills the middle.", &[
        (LOW.depth, 6.0), (LOW.back, 120.0), (HIGH.depth, 6.0), (HIGH.back, 120.0),
    ]),
    preset(BASS, "Gentle Bass Guitar", "Kick to Key: 3 dB off the bottom, slowly enough that nobody notices.", &[
        (LOW.depth, 3.0), (LOW.back, 80.0), (HIGH.depth, 0.0), (FALL, 8.0),
    ]),
    preset(DANCE, "Hard Dance Pump", "Kick to Key: no sub beside the kick, all else 9 dB down and back before the next at 160.", &[
        (LOW.back, 110.0), (HIGH.depth, 9.0), (HIGH.back, 110.0), (SPLIT, 180.0),
    ]),
    preset(DANCE, "Fast Kick Pump", "Kick to Key: the same for kicks at 200 beats a minute.", &[
        (LOW.back, 75.0), (HIGH.depth, 9.0), (HIGH.back, 75.0), (SPLIT, 180.0),
    ]),
    preset(DANCE, "House Swell", "Kick to Key: everything goes down 24 dB and swells back late.", &[
        (SPLIT_ON, OFF), (LOW.depth, 24.0), (LOW.back, 260.0), (LOW.bend, 0.6),
    ]),
    preset(ROOM, "Snare Makes Room", "Snare to Key: the middle gives 5 dB for the length of the crack.", &[
        (LISTEN_LOW, 150.0), (LISTEN_HIGH, 400.0), (LOW.depth, 0.0), (HIGH.depth, 5.0), (HIGH.stay, 30.0), (HIGH.back, 60.0),
    ]),
    preset(ROOM, "Reverb Return", "Drums to Key: the room steps back at every hit and blooms behind it.", &[
        (SPLIT_ON, OFF), (LOW.depth, 9.0), (LOW.back, 220.0), (LOW.bend, 0.0), (LISTEN_HIGH, 1000.0),
    ]),
    preset(ROOM, "Harder Hits Duck Deeper", "Drums to Key: soft hits hardly count, loud ones take 8 dB.", &[
        (SPLIT_ON, OFF), (LOW.depth, 8.0), (LOW.back, 140.0), (LOW.bend, 0.0), (LISTEN_HIGH, 1000.0), (BY_LEVEL, 1.0),
    ]),
    preset(BEATS, "Every Beat without a Key", "The sub gone and the rest 6 dB down on every beat, back within half a beat.", &[
        (TRIGGER, BEAT), (LENGTHS, ON), (LOW.stay_beats, 0.0625), (LOW.back_beats, 0.4), (HIGH.depth, 6.0), (HIGH.back_beats, 0.4),
    ]),
    preset(BEATS, "Swell on Every Beat", "Everything 24 dB down on the beat and back just before the next.", &[
        (TRIGGER, BEAT), (LENGTHS, ON), (SPLIT_ON, OFF), (LOW.depth, 24.0), (LOW.stay_beats, 0.0), (LOW.back_beats, 0.85), (LOW.bend, 0.6),
    ]),
    preset(BEATS, "Two and Four", "Room for a snare on the second and the fourth beat.", &[
        (TRIGGER, BEAT), (EVERY, HALF), (SHIFT, 4.0), (LOW.depth, 0.0), (HIGH.depth, 5.0), (HIGH.stay, 30.0), (HIGH.back, 60.0),
    ]),
    preset(BEATS, "Chopped Eighths", "A pulse of eighths out of anything that is held.", &[
        (TRIGGER, BEAT), (EVERY, EIGHTH), (LENGTHS, ON), (SPLIT_ON, OFF), (LOW.depth, 36.0), (LOW.stay_beats, 0.125), (LOW.back_beats, 0.2),
        (LOW.bend, 0.0),
    ]),
    preset(PLAYED, "Hard Kick by Notes", "The kick's notes to Duck: no sub beside the kick, all else 9 dB down, for 140 to 170.", &[
        (TRIGGER, NOTES), (LOW.back, 110.0), (HIGH.depth, 9.0), (HIGH.back, 110.0), (SPLIT, 180.0),
    ]),
    preset(PLAYED, "Fast Hard Kick by Notes", "The kick's notes to Duck: the same for 170 to 220, back between eighths.", &[
        (TRIGGER, NOTES), (LOW.back, 75.0), (HIGH.depth, 9.0), (HIGH.back, 75.0), (SPLIT, 180.0),
    ]),
    preset(PLAYED, "Soft Notes Duck Less", "The kick's notes to Duck: ghost notes give a little room, hard ones all of it.", &[
        (TRIGGER, NOTES), (HIGH.depth, 6.0), (HIGH.back, 90.0), (BY_LEVEL, ON),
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
            assert!(!p.name.contains(','), "{}: lists are written with commas", p.name);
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
