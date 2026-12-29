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

const MASTER: &str = "Master";
const BUS: &str = "Bus";

const ON: f32 = 1.0;
const OFF: f32 = 0.0;
/// Hold At that is never reached.
const NEVER: f32 = 0.0;

static PRESETS: [Preset; 13] = [
    preset(MASTER, "Only the Limiter", "Peaks held under -1 dB, nothing else; Drive makes it loud.", &[]),
    preset(MASTER, "Clean and Open", "For a band in a room: nothing works on the sound but the limiter. Drive 0 to 4 dB.", &[
        (MONO_ON, ON), (MONO_BELOW, 80.0), (RELEASE, 60.0), (TARGET, -12.5),
    ]),
    preset(MASTER, "Clean and Level", "Three bands gently held, so that the mix stays even. Drive 2 to 4 dB.", &[
        (BANDS_ON, ON), (AMOUNT, 0.3), (LIFT[0], 0.0), (LIFT[1], 0.0), (LIFT[2], 0.0),
        (HOLD_AT[0], -20.0), (HOLD_AT[1], -20.0), (HOLD_AT[2], -30.0), (ATTACK, 15.0), (BAND_RELEASE, 160.0),
        (MONO_ON, ON), (CLIP_ON, ON), (CLIP_ABOVE, 3.0), (DRIVE, 3.0), (RELEASE, 50.0), (TARGET, -11.5),
    ]),
    preset(MASTER, "Clean and Loud", "The tips cut, the rest limited: loud without a colour.", &[
        (MONO_ON, ON), (CLIP_ON, ON), (DRIVE, 5.0), (TARGET, -9.5),
    ]),
    preset(MASTER, "Bass Music", "Bands held and lifted, wide on top, pushed hard.", &[
        (BANDS_ON, ON), (AMOUNT, 0.4), (WIDTH[2], 1.2), (MONO_ON, ON), (CLIP_ON, ON), (DRIVE, 8.0), (TARGET, -7.5),
    ]),
    preset(MASTER, "Hard Dance", "A kick that fills everything, held in its place. The kick brings its own clipping.", &[
        (BANDS_ON, ON), (HOLD_RATIO, 3.0), (HOLD_AT[0], -14.0), (HOLD_AT[1], NEVER), (HOLD_AT[2], NEVER),
        (LIFT[0], 0.0), (LIFT[1], 2.0), (LIFT[2], 2.0), (WIDTH[2], 1.15), (MONO_ON, ON), (MONO_BELOW, 130.0),
        (CLIP_ON, ON), (DRIVE, 8.0), (RELEASE, 25.0), (TARGET, -7.0),
    ]),
    preset(MASTER, "Only the Clip", "The tips cut at -1 dB, nothing else.", &[
        (LIMIT_ON, OFF), (CLIP_ON, ON), (CLIP_ABOVE, 0.0),
    ]),
    // ---- for a group of instruments
    preset(BUS, "Drum Bus Tight", "Each band held after its blow has passed: the drums stand closer.", &[
        (BANDS_ON, ON), (AMOUNT, 0.6), (LIFT[0], 0.0), (LIFT[1], 0.0), (LIFT[2], 0.0), (HOLD_AT[2], -26.0),
        (ATTACK, 15.0), (BAND_RELEASE, 80.0), (LIMIT_ON, OFF),
    ]),
    preset(BUS, "Drum Bus Thick", "What lies between the blows is lifted: room, ghost notes, the body.", &[
        (BANDS_ON, ON), (LIFT[0], 0.0), (LIFT[1], 6.0), (LIFT[2], 6.0), (LIFT_AT[1], -30.0), (LIFT_AT[2], -34.0),
        (ATTACK, 15.0), (BAND_RELEASE, 80.0), (LIMIT_ON, OFF),
    ]),
    preset(BUS, "Bass Bus Steady", "Every note as loud as the next, the bottom in the middle.", &[
        (BANDS_ON, ON), (AMOUNT, 0.7), (HOLD_RATIO, 4.0), (LIFT[0], 0.0), (LIFT[1], 0.0), (LIFT[2], 0.0),
        (HOLD_AT[0], -22.0), (HOLD_AT[1], -24.0), (HOLD_AT[2], -34.0), (ATTACK, 20.0), (MONO_ON, ON), (LIMIT_ON, OFF),
    ]),
    preset(BUS, "Bass Bus Upward", "Growls and details come forward, the bottom stays where it is.", &[
        (BANDS_ON, ON), (AMOUNT, 0.6), (LIFT[0], 0.0), (LIFT[1], 9.0), (LIFT[2], 9.0), (LIFT_AT[1], -24.0), (LIFT_AT[2], -28.0),
        (HOLD_AT[0], -24.0), (HOLD_AT[1], -24.0), (HOLD_AT[2], -24.0), (MONO_ON, ON), (LIMIT_ON, OFF),
    ]),
    preset(BUS, "Wide Top", "Only the highs reach further out.", &[
        (BANDS_ON, ON), (AMOUNT, 0.0), (WIDTH[2], 1.4), (LIMIT_ON, OFF),
    ]),
    preset(BUS, "Tame the Top", "Cymbals and harsh highs are held when they get loud.", &[
        (BANDS_ON, ON), (AMOUNT, 1.0), (HOLD_RATIO, 3.0), (HOLD_AT[0], NEVER), (HOLD_AT[1], NEVER), (HOLD_AT[2], -30.0),
        (LIFT[0], 0.0), (LIFT[1], 0.0), (LIFT[2], 0.0), (ATTACK, 5.0), (LIMIT_ON, OFF),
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
            let first = presets().iter().position(|q| q.group == p.group).unwrap();
            assert!(presets()[first..=i].iter().all(|q| q.group == p.group), "{}", p.name);
        }
        assert_eq!(presets()[0].settings(), Settings::default());
    }
}
