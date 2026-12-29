//! The automatable parameters: the master controls, then four trims for each pad of bank A, then the
//! master controls that came later.
//!
//! Ids are permanent: the master controls are 1 to 9, the macros 20 to 29, and pad `n` (1 to 16) has its
//! Level, Pan, Tune, Decay and Output at `100 + 10·(n − 1)` and the four ids after it. The list grows only
//! at its end.

use pads_engine::{BusSettings, Controls, PadTrim, BANK_PADS, MACROS, OUTPUTS};
use plugin_kit::{ParamDef, Params, Scale, Unit};

pub const VOLUME: usize = 0;
pub const ROOM: usize = 1;
pub const ROOM_SIZE: usize = 2;
pub const ROOM_DECAY: usize = 3;
pub const ROOM_DAMP: usize = 4;
pub const GLUE: usize = 5;
pub const CLIP: usize = 6;
pub const HUMANIZE: usize = 7;
/// How many master parameters come before the pad trims; [`GRIT`] is after them.
pub const MASTER: usize = 8;
/// Trims per pad, in this order.
pub const TRIMS: usize = 4;
pub const TRIM_LEVEL: usize = 0;
pub const TRIM_PAN: usize = 1;
pub const TRIM_TUNE: usize = 2;
pub const TRIM_DECAY: usize = 3;
pub const GRIT: usize = MASTER + TRIMS * BANK_PADS;
/// The outputs of the pads of bank A: 0 is what the kit says, then the outputs from 1 on.
pub const PAD_OUTPUT: usize = GRIT + 1;
/// The macros, as [`pads_engine::MACRO_NAMES`] has them.
pub const MACRO: usize = PAD_OUTPUT + BANK_PADS;
/// Every parameter.
pub const COUNT: usize = MACRO + MACROS;
/// The master controls in the order the sound passes them.
pub const CONTROLS: [usize; 9] = [VOLUME, ROOM, ROOM_SIZE, ROOM_DECAY, ROOM_DAMP, GLUE, GRIT, CLIP, HUMANIZE];
/// Every parameter the window shows: the master controls, the outputs, the macros.
pub const SHOWN: [usize; CONTROLS.len() + BANK_PADS + MACROS] = {
    let mut all = [0; CONTROLS.len() + BANK_PADS + MACROS];
    let mut i = 0;
    while i < all.len() {
        all[i] = if i < CONTROLS.len() { CONTROLS[i] } else { PAD_OUTPUT + i - CONTROLS.len() };
        i += 1;
    }
    all
};
/// Those a ready-made kit sets, in the order of [`bus_values`].
pub const BUS: [usize; 8] = [ROOM, ROOM_SIZE, ROOM_DECAY, ROOM_DAMP, GLUE, GRIT, CLIP, HUMANIZE];

/// What a kit wants of the room and the main bus, as values of the [`BUS`] parameters.
pub fn bus_values(b: &BusSettings) -> [f64; BUS.len()] {
    // By way of their text: 0.3 as an f32 is no round number as an f64.
    [b.room, b.room_size, b.room_decay, b.room_damp, b.glue, b.grit, b.clip, b.humanize].map(|v| (f64::from(v) * 1e4).round() / 1e4)
}

/// Index of trim `trim` (one of the `TRIM_*`) of pad `pad` (0..16).
pub const fn trim_index(pad: usize, trim: usize) -> usize {
    MASTER + pad * TRIMS + trim
}

/// The CLAP id of trim `trim` of pad `pad` (0..16).
pub const fn trim_id(pad: usize, trim: usize) -> u32 {
    100 + 10 * pad as u32 + trim as u32
}

const fn def(id: u32, key: &'static str, name: &'static str, min: f64, max: f64, default: f64, unit: Unit) -> ParamDef {
    ParamDef { id, key, name, min, max, default, unit, scale: Scale::Linear }
}

/// What the output of a pad can be set to: what the kit says, or one of [`crate::OUTPUT_NAMES`].
static ROUTES: [&str; OUTPUTS + 1] = {
    let mut all = ["As in Kit"; OUTPUTS + 1];
    let mut i = 0;
    while i < OUTPUTS {
        all[i + 1] = crate::OUTPUT_NAMES[i];
        i += 1;
    }
    all
};

const fn turn(index: usize, key: &'static str) -> ParamDef {
    def(20 + index as u32, key, pads_engine::MACRO_NAMES[index], -1.0, 1.0, 0.0, Unit::Percent)
}

const SEMITONES: Unit = Unit::Suffix { decimals: 1, suffix: "st" };

macro_rules! table {
    ($($n:literal),*) => {
        /// Order must match the index constants above. Ids and keys are permanent.
        pub static DEFS: [ParamDef; COUNT] = [
            def(1, "volume", "Volume", -60.0, 12.0, -3.0, Unit::Decibels),
            def(2, "room", "Room", 0.0, 1.0, 0.2, Unit::Percent),
            def(3, "room_size", "Room Size", 0.0, 1.0, 0.4, Unit::Percent),
            ParamDef { scale: Scale::Log, ..def(4, "room_decay", "Room Decay", 0.1, 4.0, 0.8, Unit::Suffix { decimals: 2, suffix: "s" }) },
            def(5, "room_damp", "Room Damp", 0.0, 1.0, 0.5, Unit::Percent),
            def(6, "glue", "Glue", 0.0, 1.0, 0.0, Unit::Percent),
            def(7, "clip", "Clip", 0.0, 1.0, 0.0, Unit::Percent),
            def(8, "humanize", "Humanize", 0.0, 1.0, 0.0, Unit::Percent),
            $(
                def(trim_id($n - 1, TRIM_LEVEL), concat!("pad", $n, "_level"), concat!("Pad ", $n, " Level"), -60.0, 12.0, 0.0, Unit::Decibels),
                def(trim_id($n - 1, TRIM_PAN), concat!("pad", $n, "_pan"), concat!("Pad ", $n, " Pan"), -1.0, 1.0, 0.0, Unit::Percent),
                def(trim_id($n - 1, TRIM_TUNE), concat!("pad", $n, "_tune"), concat!("Pad ", $n, " Tune"), -24.0, 24.0, 0.0, SEMITONES),
                ParamDef {
                    scale: Scale::Log,
                    ..def(trim_id($n - 1, TRIM_DECAY), concat!("pad", $n, "_decay"), concat!("Pad ", $n, " Decay"), 0.1, 4.0, 1.0, Unit::Percent)
                },
            )*
            def(9, "grit", "Grit", 0.0, 1.0, 0.0, Unit::Percent),
            $(
                def(
                    trim_id($n - 1, TRIMS), concat!("pad", $n, "_output"), concat!("Pad ", $n, " Output"), 0.0, OUTPUTS as f64, 0.0,
                    Unit::Choice { labels: &ROUTES },
                ),
            )*
            turn(0, "kick_punch"),
            turn(1, "kick_click"),
            turn(2, "kick_body"),
            turn(3, "snare_crack"),
            turn(4, "snare_body"),
            turn(5, "snare_noise"),
            turn(6, "snare_hold"),
            turn(7, "hat_tone"),
            turn(8, "cymbal_tone"),
            turn(9, "drum_drive"),
        ];
    };
}

table!(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16);

/// Linear gain of a level in dB whose bottom is silence.
pub fn level_gain(db: f64) -> f32 {
    if db <= DEFS[VOLUME].min {
        0.0
    } else {
        10f64.powf(db / 20.0) as f32
    }
}

/// Engine controls for the current parameter values.
pub fn controls(p: &Params) -> Controls {
    Controls {
        volume: level_gain(p.get(VOLUME)),
        room: p.get(ROOM) as f32,
        room_size: p.get(ROOM_SIZE) as f32,
        room_decay: p.get(ROOM_DECAY) as f32,
        room_damp: p.get(ROOM_DAMP) as f32,
        glue: p.get(GLUE) as f32,
        grit: p.get(GRIT) as f32,
        clip: p.get(CLIP) as f32,
        humanize: p.get(HUMANIZE) as f32,
        trims: std::array::from_fn(|pad| PadTrim {
            level: level_gain(p.get(trim_index(pad, TRIM_LEVEL))),
            pan: p.get(trim_index(pad, TRIM_PAN)) as f32,
            tune: p.get(trim_index(pad, TRIM_TUNE)) as f32,
            decay: p.get(trim_index(pad, TRIM_DECAY)) as f32,
            output: p.get(PAD_OUTPUT + pad) as u8,
        }),
        macros: std::array::from_fn(|i| p.get(MACRO + i) as f32),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_has_unique_ids_and_keys_and_defaults_in_range() {
        let p = Params::new(&DEFS);
        for (i, d) in DEFS.iter().enumerate() {
            assert!(d.min < d.max && (d.min..=d.max).contains(&d.default), "{}", d.name);
            assert_eq!(p.index_of_id(d.id), Some(i), "duplicate id {}", d.id);
            assert_eq!(p.index_of_key(d.key), Some(i), "duplicate key {}", d.key);
            assert_eq!(d.is_stepped(), (PAD_OUTPUT..MACRO).contains(&i), "{}", d.name);
        }
        let names: Vec<&str> = DEFS[..MASTER].iter().map(|d| d.name).collect();
        assert_eq!(names, ["Volume", "Room", "Room Size", "Room Decay", "Room Damp", "Glue", "Clip", "Humanize"]);
        assert_eq!((DEFS[trim_index(0, TRIM_LEVEL)].id, DEFS[trim_index(0, TRIM_LEVEL)].name), (100, "Pad 1 Level"));
        assert_eq!((DEFS[trim_index(15, TRIM_DECAY)].id, DEFS[trim_index(15, TRIM_DECAY)].key), (253, "pad16_decay"));
        assert_eq!(DEFS[trim_index(9, TRIM_TUNE)].name, "Pad 10 Tune");
        assert_eq!(DEFS[trim_index(3, TRIM_PAN)].key, "pad4_pan");
        for pad in 0..BANK_PADS {
            for trim in 0..TRIMS {
                assert_eq!(DEFS[trim_index(pad, trim)].id, trim_id(pad, trim));
            }
        }
        assert_eq!((DEFS[GRIT].id, DEFS[GRIT].key, DEFS[GRIT].default), (9, "grit", 0.0));
        assert!((0..MASTER).chain([GRIT]).all(|i| CONTROLS.contains(&i)));
    }

    #[test]
    fn a_kits_wishes_for_the_bus_arrive_in_the_engine() {
        let p = Params::new(&DEFS);
        for kit in pads_engine::kits::kits() {
            for (i, v) in BUS.into_iter().zip(bus_values(&kit.bus)) {
                p.set(i, v);
            }
            let volume = Controls { volume: controls(&p).volume, ..Controls::default() };
            assert_eq!(controls(&p), kit.bus.on(volume), "{}", kit.name);
        }
    }

    #[test]
    fn the_defaults_are_the_engine_defaults_three_db_down() {
        let p = Params::new(&DEFS);
        let c = controls(&p);
        let d = Controls::default();
        assert!((c.volume - 0.7079).abs() < 1e-4, "{}", c.volume);
        assert_eq!(Controls { volume: d.volume, ..c }, d);
        p.set(VOLUME, -60.0);
        assert_eq!(controls(&p).volume, 0.0, "the bottom of Volume is silence");
        p.set(VOLUME, 12.0);
        assert!(controls(&p).volume <= pads_engine::MAX_GAIN);
        p.set(trim_index(4, TRIM_LEVEL), -60.0);
        p.set(trim_index(4, TRIM_PAN), -0.5);
        p.set(trim_index(4, TRIM_TUNE), 7.0);
        p.set(trim_index(4, TRIM_DECAY), 0.25);
        assert_eq!(controls(&p).trims[4], PadTrim { level: 0.0, pan: -0.5, tune: 7.0, decay: 0.25, output: 0 });
        assert_eq!(controls(&p).trims[5], PadTrim::default());
        let out = &DEFS[PAD_OUTPUT + 5];
        assert_eq!((out.id, out.name, out.text(0.0), out.text(1.0), out.text(2.0)), (154, "Pad 6 Output", "As in Kit".into(), "Main".into(), "Out 2".into()));
        p.set(PAD_OUTPUT + 5, 2.0);
        assert_eq!(controls(&p).trims[5].output, 2);
        p.set(MACRO + 9, -0.5);
        assert_eq!((controls(&p).macros[9], DEFS[MACRO + 9].name, DEFS[MACRO + 9].id), (-0.5, "Drum Drive", 29));
    }

    #[test]
    fn values_read_as_text_in_their_units() {
        assert_eq!(DEFS[VOLUME].text(-3.0), "-3.0 dB");
        assert_eq!(DEFS[VOLUME].text(-60.0), "-inf dB");
        assert_eq!(DEFS[ROOM_DECAY].text(0.8), "0.80 s");
        assert_eq!(DEFS[trim_index(0, TRIM_DECAY)].text(4.0), "400 %");
        assert!((DEFS[trim_index(0, TRIM_DECAY)].from_normalized(0.5) - 0.1 * 40f64.sqrt()).abs() < 1e-12, "log scale");
        assert_eq!(DEFS[trim_index(0, TRIM_TUNE)].text(-12.0), "-12.0 st");
        assert_eq!(DEFS[trim_index(0, TRIM_TUNE)].parse("7 st"), Some(7.0));
    }
}
