//! The automatable parameters, and how they and the engine's settings translate into each other.

use dsp_kit::rates::{RATE_BEATS, RATE_LABELS};
use grit_engine::filter::Slope;
use grit_engine::quant::MIN_BITS;
use grit_engine::{Filter, Model, Settings};
use plugin_kit::{ParamDef, Params, Scale, Unit};

pub const MODEL: usize = 0;
pub const DRIVE: usize = 1;
pub const BITS: usize = 2;
pub const OWN_RATE: usize = 3;
pub const RATE: usize = 4;
pub const SPEED_UP: usize = 5;
pub const JITTER: usize = 6;
pub const NOISE: usize = 7;
pub const GUARD: usize = 8;
pub const FILTER: usize = 9;
pub const CUTOFF: usize = 10;
pub const DULL: usize = 11;
pub const MONO: usize = 12;
pub const WIDTH: usize = 13;
pub const PITCH: usize = 14;
pub const CYCLE: usize = 15;
pub const CROSSFADE: usize = 16;
pub const HOLD: usize = 17;
pub const HOLD_LENGTH: usize = 18;
pub const STRETCH: usize = 19;
pub const MIX: usize = 20;
pub const LEVEL: usize = 21;
pub const SYNC: usize = 22;
pub const BPM: usize = 23;

/// How many belong to the sound; the ones after it (tempo) are no preset's business.
pub const SOUND: usize = SYNC;

pub static MODEL_LABELS: [&str; 4] = ["Rack 12", "Drum 12", "Micro 8", "Keys 8"];
/// The machine's own, then 4 to 16.
pub static BITS_LABELS: [&str; 14] = ["Model", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16"];
pub static FILTER_LABELS: [&str; 6] = ["Model", "Off", "6 dB", "12 dB", "24 dB", "36 dB"];
/// The note lengths from a bar down.
const LONGEST: usize = 3;
pub static HOLD_LABELS: [&str; RATE_LABELS.len() - LONGEST] = {
    let mut out = [""; RATE_LABELS.len() - LONGEST];
    let mut i = 0;
    while i < out.len() {
        out[i] = RATE_LABELS[LONGEST + i];
        i += 1;
    }
    out
};

const fn def(id: u32, key: &'static str, name: &'static str, min: f64, max: f64, default: f64, unit: Unit) -> ParamDef {
    ParamDef { id, key, name, min, max, default, unit, scale: Scale::Linear }
}

const fn log(id: u32, key: &'static str, name: &'static str, min: f64, max: f64, default: f64, unit: Unit) -> ParamDef {
    ParamDef { scale: Scale::Log, ..def(id, key, name, min, max, default, unit) }
}

const fn choice(id: u32, key: &'static str, name: &'static str, labels: &'static [&'static str], default: f64) -> ParamDef {
    def(id, key, name, 0.0, (labels.len() - 1) as f64, default, Unit::Choice { labels })
}

const HZ: Unit = Unit::Suffix { decimals: 0, suffix: "Hz" };
const SEMITONES: Unit = Unit::Suffix { decimals: 2, suffix: "st" };

/// Order must match the index constants above. Ids and keys are permanent.
pub static DEFS: [ParamDef; 24] = [
    choice(1, "model", "Model", &MODEL_LABELS, 0.0),
    def(2, "drive", "Drive", -12.0, 36.0, 0.0, Unit::Suffix { decimals: 1, suffix: "dB" }),
    choice(3, "bits", "Bits", &BITS_LABELS, 0.0),
    def(4, "own_rate", "Own Rate", 0.0, 1.0, 0.0, Unit::Toggle),
    log(5, "rate", "Rate", 1_000.0, 48_000.0, 22_000.0, HZ),
    def(6, "speed_up", "Sampled Fast", 0.0, 12.0, 0.0, SEMITONES),
    def(7, "jitter", "Clock Jitter", 0.0, 1.0, 0.0, Unit::Percent),
    def(8, "noise", "Noise", -90.0, -20.0, -90.0, Unit::Decibels),
    def(9, "guard", "Input Filter", 0.0, 1.0, 1.0, Unit::Toggle),
    choice(10, "filter", "Filter", &FILTER_LABELS, 0.0),
    log(11, "cutoff", "Cutoff", 100.0, 20_000.0, 8_000.0, HZ),
    def(12, "dull", "3.3 kHz Filter", 0.0, 1.0, 0.0, Unit::Toggle),
    def(13, "mono", "Mono", 0.0, 1.0, 0.0, Unit::Toggle),
    def(14, "width", "Width", 0.0, 1.0, 1.0, Unit::Percent),
    def(15, "pitch", "Pitch", -12.0, 12.0, 0.0, SEMITONES),
    log(16, "cycle", "Cycle", 2.0, 200.0, 40.0, Unit::Suffix { decimals: 1, suffix: "ms" }),
    def(17, "crossfade", "Crossfade", 0.0, 0.5, 0.15, Unit::Percent),
    def(18, "hold", "Hold", 0.0, 1.0, 0.0, Unit::Toggle),
    choice(19, "hold_length", "Hold Length", &HOLD_LABELS, 6.0),
    log(20, "stretch", "Hold Stretch", 0.25, 4.0, 1.0, Unit::Percent),
    def(21, "mix", "Mix", 0.0, 1.0, 1.0, Unit::Percent),
    def(22, "level", "Level", -60.0, 12.0, 0.0, Unit::Decibels),
    def(23, "sync", "Tempo Sync", 0.0, 1.0, 1.0, Unit::Toggle),
    def(24, "bpm", "Manual BPM", 40.0, 240.0, 120.0, Unit::Suffix { decimals: 1, suffix: "bpm" }),
];

/// Where hosts file the parameters.
pub static MODULES: [&str; 24] = [
    "Machine", "Machine", "Machine", "Machine", "Machine", "Machine", "Machine", "Machine", "Machine", "Filter", "Filter", "Filter",
    "Machine", "Machine", "Cycle", "Cycle", "Cycle", "Cycle", "Cycle", "Cycle", "Output", "Output", "Tempo", "Tempo",
];

pub fn new() -> Params {
    Params::with_modules(&DEFS, &MODULES)
}

/// The engine's settings for the present values.
pub fn settings(p: &Params) -> Settings {
    let index = |i: usize| p.get(i).max(0.0) as usize;
    let on = |i: usize| p.get(i) >= 0.5;
    let slope = |i: usize| Slope::ALL[i.min(Slope::ALL.len() - 1)];
    Settings {
        model: Model::ALL[index(MODEL).min(Model::ALL.len() - 1)],
        drive: p.get(DRIVE),
        bits: index(BITS).checked_sub(1).map(|b| b as u32 + MIN_BITS),
        rate: on(OWN_RATE).then(|| p.get(RATE)),
        speed_up: p.get(SPEED_UP),
        jitter: p.get(JITTER),
        noise: Some(p.get(NOISE)).filter(|db| *db > DEFS[NOISE].min),
        guard: on(GUARD),
        filter: match index(FILTER) {
            0 => Filter::Model,
            1 => Filter::Off,
            n => Filter::Own(slope(n - 2), p.get(CUTOFF)),
        },
        dull: on(DULL),
        mono: on(MONO),
        width: p.get(WIDTH),
        pitch: p.get(PITCH),
        cycle: p.get(CYCLE),
        crossfade: p.get(CROSSFADE),
        hold: on(HOLD),
        hold_beats: RATE_BEATS[(LONGEST + index(HOLD_LENGTH)).min(RATE_BEATS.len() - 1)],
        stretch: p.get(STRETCH),
        mix: p.get(MIX),
        level: Some(p.get(LEVEL)).filter(|db| *db > DEFS[LEVEL].min),
    }
}

/// The value of each of the first [`SOUND`] parameters for these settings. A control that has no effect
/// with them (a rate the machine chooses, a corner of a filter that is off) goes to its default.
pub fn values(s: &Settings) -> [f64; SOUND] {
    let flag = |on: bool| f64::from(u8::from(on));
    let (filter, cutoff) = match s.filter {
        Filter::Model => (0, None),
        Filter::Off => (1, None),
        Filter::Own(slope, hz) => (2 + Slope::ALL.iter().position(|x| *x == slope).unwrap_or(0), Some(hz)),
    };
    let nearest = |beats: f64| {
        let off = |i: &usize| (RATE_BEATS[LONGEST + i] / beats).log2().abs();
        (0..HOLD_LABELS.len()).min_by(|a, b| off(a).total_cmp(&off(b))).unwrap_or(0)
    };
    let mut v = [0.0; SOUND];
    v[MODEL] = s.model as usize as f64;
    v[DRIVE] = s.drive;
    v[BITS] = s.bits.map_or(0.0, |b| f64::from(b - MIN_BITS + 1));
    v[OWN_RATE] = flag(s.rate.is_some());
    v[RATE] = s.rate.unwrap_or(DEFS[RATE].default);
    v[SPEED_UP] = s.speed_up;
    v[JITTER] = s.jitter;
    v[NOISE] = s.noise.unwrap_or(DEFS[NOISE].min);
    v[GUARD] = flag(s.guard);
    v[FILTER] = filter as f64;
    v[CUTOFF] = cutoff.unwrap_or(DEFS[CUTOFF].default);
    v[DULL] = flag(s.dull);
    v[MONO] = flag(s.mono);
    v[WIDTH] = s.width;
    v[PITCH] = s.pitch;
    v[CYCLE] = s.cycle;
    v[CROSSFADE] = s.crossfade;
    v[HOLD] = flag(s.hold);
    v[HOLD_LENGTH] = nearest(s.hold_beats) as f64;
    v[STRETCH] = s.stretch;
    v[MIX] = s.mix;
    v[LEVEL] = s.level.unwrap_or(DEFS[LEVEL].min);
    v
}

/// The host's tempo, if held pieces follow it: Tempo Sync is on and the host reports one.
pub fn host_tempo(p: &Params, host_bpm: Option<f64>) -> Option<f64> {
    host_bpm.filter(|bpm| p.get(SYNC) >= 0.5 && bpm.is_finite() && *bpm > 0.0)
}

/// The tempo at work: the host's when synced and known, otherwise the manual one.
pub fn tempo(p: &Params, host_bpm: Option<f64>) -> f64 {
    host_tempo(p, host_bpm).unwrap_or_else(|| p.get(BPM))
}

#[cfg(test)]
mod tests {
    use super::*;
    use grit_engine::factory_presets;

    #[test]
    fn the_table_is_consistent() {
        let p = new();
        for (index, key) in [(GUARD, "guard"), (DULL, "dull"), (PITCH, "pitch"), (HOLD_LENGTH, "hold_length"), (LEVEL, "level"), (BPM, "bpm")] {
            assert_eq!(DEFS[index].key, key);
        }
        for (i, d) in DEFS.iter().enumerate() {
            assert_eq!(d.id, i as u32 + 1, "ids follow the table");
            assert!(d.min < d.max && (d.min..=d.max).contains(&d.default), "{}", d.name);
            assert_eq!((p.index_of_id(d.id), p.index_of_key(d.key)), (Some(i), Some(i)), "{}", d.name);
            if let Unit::Choice { labels } = d.unit {
                assert_eq!(labels.len() as f64, d.max + 1.0, "{}", d.name);
            }
        }
        assert_eq!(DEFS[HOLD_LENGTH].text(6.0), "1/4");
        assert_eq!(DEFS[NOISE].text(-90.0), "-inf dB");
        for (label, model) in MODEL_LABELS.iter().zip(Model::ALL) {
            assert_eq!(*label, model.info().name);
        }
    }

    #[test]
    fn defaults_are_the_engines_own() {
        let p = new();
        assert_eq!(settings(&p), Settings::default());
        let plain: Vec<f64> = DEFS[..SOUND].iter().map(|d| d.default).collect();
        assert_eq!(values(&Settings::default())[..], plain[..]);
    }

    #[test]
    fn every_factory_preset_survives_being_put_into_parameters() {
        let p = new();
        for preset in factory_presets() {
            for (i, v) in values(&preset.settings).into_iter().enumerate() {
                p.set(i, v);
                assert_eq!(p.get(i), v, "{}: {} is within its range", preset.name, DEFS[i].name);
            }
            assert_eq!(settings(&p), preset.settings, "{}", preset.name);
        }
    }

    #[test]
    fn the_bottom_of_noise_and_level_is_none() {
        let p = new();
        p.set(LEVEL, -60.0);
        assert_eq!((settings(&p).level, settings(&p).noise), (None, None));
        p.set(NOISE, -50.0);
        assert_eq!(settings(&p).noise, Some(-50.0));
        p.set(BITS, 13.0);
        assert_eq!(settings(&p).bits, Some(16));
    }

    #[test]
    fn the_tempo_follows_the_host_only_when_synced() {
        let p = new();
        assert_eq!((tempo(&p, Some(170.0)), tempo(&p, None), tempo(&p, Some(f64::NAN))), (170.0, 120.0, 120.0));
        p.set(SYNC, 0.0);
        assert_eq!(tempo(&p, Some(170.0)), 120.0);
    }
}
