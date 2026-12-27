//! Every control, in the units a musician reads.

use crate::filter::Slope;
use crate::models::{Model, Output};
use crate::quant::{MAX_BITS, MIN_BITS};
use dsp_kit::rates::{RATE_1_4, RATE_BEATS};

/// The output filter.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Filter {
    /// The one the machine has.
    #[default]
    Model,
    Off,
    /// Slope, and corner in Hz.
    Own(Slope, f64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub model: Model,
    /// Into the converter, in dB.
    pub drive: f64,
    /// `None`: as many as the machine has.
    pub bits: Option<u32>,
    /// Samples taken a second; `None`: the machine's.
    pub rate: Option<f64>,
    /// Semitones the sound is sped up by before it is sampled, and played slower by after: the way to
    /// save memory and to get grain.
    pub speed_up: f64,
    /// Uneven clock: how far a sample may be taken late, as a part of the time between two.
    pub jitter: f64,
    /// Hiss before the converter, in dB below full scale; `None`: none.
    pub noise: Option<f64>,
    /// The filter that keeps out what the rate cannot hold.
    pub guard: bool,
    pub filter: Filter,
    /// The switchable filter of the home computer: 12 dB per octave from 3.3 kHz.
    pub dull: bool,
    pub mono: bool,
    /// 1: the channels as they are, 0: both in the middle.
    pub width: f64,
    /// Semitones, by cycles, the length unchanged.
    pub pitch: f64,
    /// Length of a cycle in milliseconds.
    pub cycle: f64,
    /// Crossfade between cycles, as a part of the cycle: 0..=0.5.
    pub crossfade: f64,
    /// Catches the last [`Settings::hold_beats`] and repeats them.
    pub hold: bool,
    /// Shortened while holding, only the beginning of what was caught repeats.
    pub hold_beats: f64,
    /// How long the caught piece takes, 1 being its own length; its pitch stays.
    pub stretch: f64,
    pub mix: f64,
    /// Output level in dB; `None`: silence.
    pub level: Option<f64>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            model: Model::Rack12,
            drive: 0.0,
            bits: None,
            rate: None,
            speed_up: 0.0,
            jitter: 0.0,
            noise: None,
            guard: true,
            filter: Filter::Model,
            dull: false,
            mono: false,
            width: 1.0,
            pitch: 0.0,
            cycle: 40.0,
            crossfade: 0.15,
            hold: false,
            hold_beats: RATE_BEATS[RATE_1_4],
            stretch: 1.0,
            mix: 1.0,
            level: Some(0.0),
        }
    }
}

pub const MIN_RATE: f64 = 1_000.0;
pub const MAX_RATE: f64 = 48_000.0;
pub const MIN_CYCLE: f64 = 2.0;
pub const MAX_CYCLE: f64 = 200.0;
/// The home computer's switchable filter, in Hz.
pub const DULL_HZ: f64 = 3_275.0;

pub fn from_db(db: f64) -> f64 {
    10f64.powf(db / 20.0)
}

impl Settings {
    /// Everything within its range; what is not a number becomes the default.
    pub fn sane(self) -> Self {
        let d = Self::default();
        let clean = |v: f64, lo: f64, hi: f64, other: f64| if v.is_finite() { v.clamp(lo, hi) } else { other };
        Self {
            drive: clean(self.drive, -24.0, 48.0, d.drive),
            bits: self.bits.map(|b| b.clamp(MIN_BITS, MAX_BITS)),
            rate: self.rate.map(|r| clean(r, MIN_RATE, MAX_RATE, 22_000.0)),
            speed_up: clean(self.speed_up, 0.0, 12.0, d.speed_up),
            jitter: clean(self.jitter, 0.0, 1.0, d.jitter),
            noise: self.noise.map(|n| clean(n, -120.0, 0.0, -120.0)),
            filter: match self.filter {
                Filter::Own(slope, hz) => Filter::Own(slope, clean(hz, 20.0, 24_000.0, 24_000.0)),
                other => other,
            },
            width: clean(self.width, 0.0, 1.0, d.width),
            pitch: clean(self.pitch, -24.0, 24.0, d.pitch),
            cycle: clean(self.cycle, MIN_CYCLE, MAX_CYCLE, d.cycle),
            crossfade: clean(self.crossfade, 0.0, 0.5, d.crossfade),
            hold_beats: clean(self.hold_beats, 1.0 / 64.0, 8.0, d.hold_beats),
            stretch: clean(self.stretch, 0.25, 4.0, d.stretch),
            mix: clean(self.mix, 0.0, 1.0, d.mix),
            level: self.level.map(|l| clean(l, -120.0, 24.0, 0.0)),
            ..self
        }
    }

    pub fn bits_used(&self) -> u32 {
        self.bits.unwrap_or(self.model.info().bits)
    }

    /// The pace of the machine's clock.
    pub fn machine_rate(&self) -> f64 {
        self.model.rate(self.rate.unwrap_or(self.model.info().rate))
    }

    /// Samples taken for each second of the sound: less than [`Settings::machine_rate`] when the sound
    /// is sped up first.
    pub fn taken_rate(&self) -> f64 {
        self.machine_rate() * (-self.speed_up / 12.0).exp2()
    }

    pub fn ratio(&self) -> f64 {
        (self.pitch / 12.0).exp2()
    }

    /// The output filter at work: slope and corner, or nothing.
    pub fn output_filter(&self) -> Option<(Slope, f64)> {
        match self.filter {
            Filter::Off => None,
            Filter::Own(slope, hz) => Some((slope, hz)),
            Filter::Model => match self.model.info().output {
                Output::Follows(slope, part) => Some((slope, part * self.machine_rate())),
                Output::Fixed(slope, hz) => Some((slope, hz)),
                Output::Open => None,
            },
        }
    }

    /// Whether the home computer's second filter is at work.
    pub fn dull_filter(&self) -> bool {
        self.dull && self.model == Model::Micro8
    }

    /// Gain of everything after the steps at `hz`, for drawing.
    pub fn output_gain(&self, hz: f64) -> f64 {
        let main = self.output_filter().map_or(1.0, |(slope, corner)| slope.gain(hz, corner));
        main * if self.dull_filter() { Slope::Db12.gain(hz, DULL_HZ) } else { 1.0 }
    }
}
