//! The machines, described by what they are.
//!
//! What is known about each class and where from. Where sources differ or say nothing, the choice made
//! here is marked as such.
//!
//! **12-bit rack sampler, late eighties.** Linear 12-bit conversion; a sampling rate the user sets from
//! 7.5 to 48 kHz; bandwidth given as the rate divided by 2.5 (19.2 kHz at 48 kHz): owner's manuals and
//! magazine reviews of 1988. The output filter is a switched-capacitor chip of six poles, a Butterworth
//! with its corner at a fiftieth of its clock (data sheet of the MF6 family). Each voice has a clock of
//! its own, so the pitch changes with the rate of the steps, and nothing is interpolated or left out.
//!
//! **12-bit drum sampler, mid eighties.** Linear 12 bits at a fixed 26.04 kHz. Pitch changes by stepping
//! through the memory at another pace while the converter's clock stays: samples are dropped or
//! repeated. Some outputs have a four-pole filter that moves, some a fixed one, some none. D. T. Yeh,
//! J. Nolting, J. O. Smith, "Physical and behavioral circuit modeling of the SP-12 sampler", ICMC 2007;
//! service documentation of the time. Here the output is open until a filter is chosen.
//!
//! **Four-voice 8-bit home computer.** 8-bit two's complement. Each voice steps at the colour clock
//! (3.546895 MHz in PAL countries) divided by a whole number, the period; notes use 856 down to 113.
//! Voices sit hard left and hard right. A fixed single-pole filter follows (360 ohm into 0.1 uF by the
//! schematics, 4.4 kHz; published measurements say up to 4.9 kHz, which is used here), and one of two
//! poles near 3.3 kHz that a program can switch: the hardware reference manual and published circuit
//! analyses.
//!
//! **8-bit companded sampling keyboard, early eighties.** 8 bits spread by the mu = 255 law, about 72 dB
//! from loudest to quietest for the 48 of plain 8 bits; 27.7 kHz at most, commonly divided down; a
//! simple filter for each voice: magazine reviews of 1981 to 1984, ITU-T G.711 for the law. The rate
//! (half the highest) and the filter's corner here are choices.

use crate::filter::Slope;
use crate::quant::{Clip, Law};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Model {
    #[default]
    Rack12,
    Drum12,
    Micro8,
    Keys8,
}

/// How a machine plays a sample higher or lower.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pitching {
    /// The steps come faster or slower.
    Clock,
    /// The steps keep their pace, samples are dropped or repeated.
    Drop,
    /// The steps' pace can only be the colour clock over a whole number.
    Period,
}

/// The filter a machine has at its output.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Output {
    /// Corner at this part of the rate.
    Follows(Slope, f64),
    Fixed(Slope, f64),
    Open,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Info {
    pub model: Model,
    /// For saved states.
    pub key: &'static str,
    pub name: &'static str,
    /// What it is, in a few words.
    pub what: &'static str,
    pub law: Law,
    pub bits: u32,
    pub clip: Clip,
    /// The rate it takes samples at if nothing else is asked for.
    pub rate: f64,
    pub pitching: Pitching,
    /// Input filter: slope, and corner as a part of the rate.
    pub input: (Slope, f64),
    pub output: Output,
}

pub static MODELS: [Info; 4] = [
    Info {
        model: Model::Rack12,
        key: "rack12",
        name: "Rack 12",
        what: "12-bit rack sampler",
        law: Law::Linear,
        bits: 12,
        clip: Clip::Knee,
        rate: 22_000.0,
        pitching: Pitching::Clock,
        input: (Slope::Db36, 0.4),
        output: Output::Follows(Slope::Db36, 0.4),
    },
    Info {
        model: Model::Drum12,
        key: "drum12",
        name: "Drum 12",
        what: "12-bit drum sampler",
        law: Law::Linear,
        bits: 12,
        clip: Clip::Hard,
        rate: 26_040.0,
        pitching: Pitching::Drop,
        input: (Slope::Db36, 0.42),
        output: Output::Open,
    },
    Info {
        model: Model::Micro8,
        key: "micro8",
        name: "Micro 8",
        what: "8-bit home computer",
        law: Law::Linear,
        bits: 8,
        clip: Clip::Hard,
        rate: COLOUR_CLOCK / 214.0,
        pitching: Pitching::Period,
        input: (Slope::Db12, 0.45),
        output: Output::Fixed(Slope::Db6, 4_900.0),
    },
    Info {
        model: Model::Keys8,
        key: "keys8",
        name: "Keys 8",
        what: "8-bit companded keyboard",
        law: Law::Companded,
        bits: 8,
        clip: Clip::Round,
        rate: 13_850.0,
        pitching: Pitching::Clock,
        input: (Slope::Db24, 0.42),
        output: Output::Follows(Slope::Db12, 0.5),
    },
];

impl Model {
    pub const ALL: [Model; 4] = [Model::Rack12, Model::Drum12, Model::Micro8, Model::Keys8];

    pub fn info(self) -> &'static Info {
        &MODELS[self as usize]
    }

    /// The rate the machine really runs at when `rate` is asked for.
    pub fn rate(self, rate: f64) -> f64 {
        match self.info().pitching {
            Pitching::Period => COLOUR_CLOCK / note_period(rate),
            _ => rate,
        }
    }

    /// How fast the steps come when a sound taken at `rate` is played at `ratio` times its speed, and
    /// how far each step goes in the memory.
    pub fn playback(self, rate: f64, taken_at: f64, ratio: f64) -> (f64, f64) {
        match self.info().pitching {
            Pitching::Clock => (taken_at * ratio, 1.0),
            Pitching::Drop => (rate, taken_at * ratio / rate),
            Pitching::Period => (COLOUR_CLOCK / (COLOUR_CLOCK / (taken_at * ratio)).round().max(MIN_PERIOD), 1.0),
        }
    }
}

/// Colour clock of the home computer in PAL countries, in Hz.
pub const COLOUR_CLOCK: f64 = 3_546_895.0;
/// Shortest period, as far as the memory could be read fast enough.
const MIN_PERIOD: f64 = 57.0;
/// Period of the lowest note.
const LOWEST_NOTE: f64 = 856.0;
/// Notes there is a period for: three octaves, to 113 or so.
pub const PERIOD_NOTES: usize = 36;

/// The period of the note whose rate is nearest to `rate`.
pub fn note_period(rate: f64) -> f64 {
    let note = (12.0 * (rate * LOWEST_NOTE / COLOUR_CLOCK).log2()).round().clamp(0.0, (PERIOD_NOTES - 1) as f64);
    (LOWEST_NOTE * (-note / 12.0).exp2()).round()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_in_the_order_of_the_models() {
        for (i, model) in Model::ALL.into_iter().enumerate() {
            assert_eq!((MODELS[i].model, model as usize), (model, i));
        }
    }

    #[test]
    fn the_home_computer_only_knows_the_rates_of_its_notes() {
        let rates: std::collections::BTreeSet<u64> =
            (3000..40_000).map(|r| (Model::Micro8.rate(f64::from(r)) * 1000.0) as u64).collect();
        assert_eq!(rates.len(), PERIOD_NOTES);
        assert_eq!(note_period(8_287.0), 428.0);
        assert_eq!(note_period(16_574.0), 214.0);
        assert_eq!((note_period(100.0), note_period(1e6)), (856.0, 113.0));
        assert_eq!(Model::Rack12.rate(12_345.6), 12_345.6, "the rack takes any rate");
        let (rate, step) = Model::Micro8.playback(0.0, COLOUR_CLOCK / 214.0, 1.5);
        assert_eq!((rate, step), (COLOUR_CLOCK / 143.0, 1.0), "142.7 is no period");
    }

    #[test]
    fn a_pitch_is_the_same_pitch_by_the_clock_and_by_dropping() {
        for model in [Model::Rack12, Model::Drum12, Model::Keys8] {
            let (rate, step) = model.playback(20_000.0, 20_000.0, 1.5);
            assert!((rate * step - 30_000.0).abs() < 1e-6);
            assert_eq!(step == 1.0, model != Model::Drum12);
        }
    }
}
