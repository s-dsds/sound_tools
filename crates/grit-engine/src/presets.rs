//! Factory presets, named by what they are for.

use crate::filter::Slope;
use crate::models::{Model, COLOUR_CLOCK};
use crate::settings::{Filter, Settings};

pub struct Preset {
    pub name: &'static str,
    /// The shelf it is on: Breaks, Drums, Bass, Voices, Stabs, Whole mix, Hold.
    pub group: &'static str,
    pub settings: Settings,
}

/// What the sampler user does with a filter: slope and corner.
fn own(slope: Slope, hz: f64) -> Filter {
    Filter::Own(slope, hz)
}

pub fn factory_presets() -> Vec<Preset> {
    use Model::{Drum12, Keys8, Micro8, Rack12};
    let of = |model: Model| Settings { model, ..Settings::default() };
    let mut all = Vec::new();
    let mut add = |group, name, settings| all.push(Preset { name, group, settings });

    add("Breaks", "Break through the rack", Settings { drive: 4.0, rate: Some(26_000.0), level: Some(-1.5), ..of(Rack12) });
    add("Breaks", "Dark break, low rate", Settings { drive: 5.0, rate: Some(13_500.0), level: Some(-2.0), ..of(Rack12) });
    add("Breaks", "Break sampled fast", Settings { drive: 3.0, speed_up: 5.2, level: Some(-1.0), ..of(Drum12) });
    add("Breaks", "Break from a floppy", Settings { drive: 3.0, rate: Some(COLOUR_CLOCK / 214.0), level: Some(-1.0), ..of(Micro8) });
    add("Breaks", "Break up five, metal edge", Settings {
        drive: 3.0,
        rate: Some(32_000.0),
        pitch: 5.0,
        cycle: 22.0,
        crossfade: 0.08,
        level: Some(-1.0),
        ..of(Rack12)
    });
    add("Breaks", "Crushed layer under a clean break", Settings {
        drive: 12.0,
        rate: Some(8_000.0),
        bits: Some(8),
        guard: false,
        mix: 0.35,
        level: Some(-6.0),
        ..of(Drum12)
    });
    add("Drums", "Hard drum machine", Settings { drive: 6.0, level: Some(-3.0), ..of(Drum12) });
    add("Drums", "Overloaded kick", Settings { drive: 20.0, filter: own(Slope::Db24, 7_500.0), level: Some(-7.0), ..of(Drum12) });
    add("Drums", "Snare with ringing top", Settings { drive: 4.0, speed_up: 9.0, level: Some(-2.0), ..of(Drum12) });
    add("Drums", "Hats like sand", Settings { rate: Some(11_000.0), guard: false, jitter: 0.12, ..of(Keys8) });
    add("Drums", "Toy box drums", Settings { drive: 6.0, bits: Some(5), rate: Some(COLOUR_CLOCK / 428.0), filter: own(Slope::Db6, 6_500.0), level: Some(-3.0), ..of(Micro8) });
    add("Bass", "Sub through 8 bit", Settings { drive: 2.0, rate: Some(COLOUR_CLOCK / 286.0), dull: true, ..of(Micro8) });
    add("Bass", "Long low note, worn", Settings { drive: 7.0, rate: Some(9_000.0), noise: Some(-62.0), level: Some(-3.0), ..of(Rack12) });
    add("Bass", "Bass with an edge from the steps", Settings {
        drive: 5.0,
        rate: Some(6_500.0),
        filter: own(Slope::Db12, 9_000.0),
        mix: 0.6,
        level: Some(-2.0),
        ..of(Drum12)
    });
    add("Voices", "Time-stretched voice", Settings { rate: Some(24_000.0), hold: false, pitch: -4.0, cycle: 55.0, crossfade: 0.05, ..of(Rack12) });
    add("Voices", "Voice of tin", Settings { drive: 6.0, rate: Some(9_000.0), pitch: 3.0, cycle: 9.0, crossfade: 0.2, level: Some(-2.0), ..of(Keys8) });
    add("Voices", "Shouter from a cheap disk", Settings { drive: 8.0, rate: Some(COLOUR_CLOCK / 428.0), level: Some(-2.0), ..of(Micro8) });
    add("Voices", "Choir on the first keyboard", Settings { drive: 1.0, width: 0.8, ..of(Keys8) });
    add("Stabs", "Rave stab at low rate", Settings { drive: 5.0, rate: Some(15_000.0), level: Some(-2.0), ..of(Rack12) });
    add("Stabs", "Stab with mirror images", Settings { drive: 3.0, rate: Some(COLOUR_CLOCK / 381.0), filter: Filter::Off, level: Some(-2.0), ..of(Micro8) });
    add("Stabs", "Screaming lead, dirtier", Settings {
        drive: 10.0,
        bits: Some(7),
        rate: Some(17_000.0),
        filter: own(Slope::Db12, 8_500.0),
        level: Some(-5.0),
        ..of(Keys8)
    });
    add("Stabs", "Organ chord on tape and chip", Settings { drive: 2.0, rate: Some(20_000.0), noise: Some(-66.0), jitter: 0.03, ..of(Rack12) });
    add("Whole mix", "The whole tune, 1991", Settings { drive: 3.0, rate: Some(36_000.0), level: Some(-1.0), ..of(Rack12) });
    add("Whole mix", "Four channels in the bedroom", Settings { drive: 2.0, rate: Some(COLOUR_CLOCK / 160.0), width: 0.85, ..of(Micro8) });
    add("Whole mix", "Just the converter", Settings { rate: Some(44_100.0), filter: Filter::Off, ..of(Rack12) });
    add("Whole mix", "Broken clock", Settings { rate: Some(14_000.0), jitter: 0.7, bits: Some(10), ..of(Drum12) });
    add("Hold", "Hold: stutter an eighth", Settings { hold_beats: 0.5, crossfade: 0.05, rate: Some(26_000.0), ..of(Rack12) });
    add("Hold", "Hold: break slows to a crawl", Settings {
        hold_beats: 1.0,
        stretch: 3.0,
        cycle: 45.0,
        crossfade: 0.04,
        rate: Some(26_000.0),
        ..of(Rack12)
    });
    add("Hold", "Hold: voice turns to metal", Settings { hold_beats: 1.0, stretch: 4.0, cycle: 12.0, crossfade: 0.1, ..of(Rack12) });
    add("Hold", "Hold: machine gun", Settings { hold_beats: 0.125, crossfade: 0.02, drive: 4.0, level: Some(-1.0), ..of(Drum12) });
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_are_enough_presets_with_names_of_their_own_and_sane_settings() {
        let all = factory_presets();
        assert!(all.len() >= 24, "{}", all.len());
        for (i, preset) in all.iter().enumerate() {
            assert_eq!(preset.settings, preset.settings.sane(), "{}", preset.name);
            assert!(preset.name.chars().count() <= 36, "{}", preset.name);
            assert!(all[..i].iter().all(|other| other.name != preset.name && other.settings != preset.settings), "{}", preset.name);
            if preset.settings.model == Model::Micro8 {
                let asked = preset.settings.rate.unwrap_or(Model::Micro8.info().rate);
                assert!((Model::Micro8.rate(asked) / asked - 1.0).abs() < 0.001, "{}: {asked} is not a note's rate", preset.name);
            }
        }
        for model in Model::ALL {
            assert!(all.iter().filter(|p| p.settings.model == model).count() >= 4, "{model:?}");
        }
    }
}
