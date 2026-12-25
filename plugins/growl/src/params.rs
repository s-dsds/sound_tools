//! The host's view of the engine's parameter table: same order, ids, keys and names, shown and
//! typed exactly as the table's own descriptions say.

use bass_engine::params::{self, Block, Param, Values, MASTER};
use dsp_kit::spec::Shape;
use plugin_kit::{ParamDef, Params, Scale, Unit};
use std::sync::LazyLock;

/// The effect blocks, filed together in the host's list.
const EFFECTS: [&Block; 9] = [
    &params::DIST, &params::SQUASH, &params::HYPER, &params::PHASER, &params::FXFILTER, &params::SHIFTER, &params::EQ, &params::DELAY,
    &params::REVERB,
];

/// Index of the master volume.
pub const VOLUME: usize = MASTER.at(0, params::master::VOLUME);
/// Index of the switch that turns the rate keys on.
pub const RATE_KEYS: usize = params::WOBBLE.at(0, params::wobble::KEYS);
/// Index of the tuning of everything.
pub const TUNE: usize = params::VOICE.at(0, params::voice::TUNE);

fn def(index: usize, p: &'static Param) -> ParamDef {
    let s = &p.spec;
    ParamDef {
        id: p.id,
        key: &p.key,
        name: &p.name,
        min: f64::from(s.min),
        max: f64::from(s.max),
        default: f64::from(s.default),
        unit: Unit::Spec { spec: s, silent_min: index == VOLUME },
        scale: if matches!(s.shape, Shape::Log { .. } | Shape::LogPercent) { Scale::Log } else { Scale::Linear },
    }
}

/// Where the host files a parameter: "Osc 1", "Macros", "Effects/Delay".
fn module(p: &Param) -> String {
    let name = if p.block.key == "macros" {
        "Macros".to_owned()
    } else if p.block.copies > 1 {
        format!("{} {}", p.block.name, p.copy + 1)
    } else {
        p.block.name.to_owned()
    };
    if EFFECTS.iter().any(|b| b.key == p.block.key) {
        format!("Effects/{name}")
    } else {
        name
    }
}

static DEFS: LazyLock<Vec<ParamDef>> = LazyLock::new(|| params::table().iter().enumerate().map(|(i, p)| def(i, p)).collect());
/// Leaked once per process: the host interface wants paths that live as long as the library.
static MODULES: LazyLock<Vec<&'static str>> = LazyLock::new(|| params::table().iter().map(|p| &*module(p).leak()).collect());

/// Every parameter, by index in `bass_engine::params::table()`.
pub fn defs() -> &'static [ParamDef] {
    &DEFS
}

/// The parameters at their defaults.
pub fn new() -> Params {
    Params::with_modules(defs(), &MODULES)
}

/// Copies the current values into `out`. Safe on the audio thread.
pub fn read(params: &Params, out: &mut Values) {
    for (i, v) in out.iter_mut().enumerate() {
        *v = params.get(i) as f32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bass_engine::params::{table, DELAY, DIST, LFO, OSC, PARAMS};

    #[test]
    fn hosts_see_the_engines_table() {
        assert_eq!(defs().len(), PARAMS);
        for (d, p) in defs().iter().zip(table()) {
            assert_eq!((d.id, d.key, d.name), (p.id, p.key.as_str(), p.name.as_str()));
            assert_eq!(d.is_stepped(), p.spec.is_stepped(), "{}", p.key);
            for step in 0..=10 {
                // Not on the edge between two choices, where rounding in f32 and f64 may differ.
                let n = step as f32 * 0.0997;
                let v = p.spec.from_normalized(n);
                if !(d.key == "master_volume" && step == 0) {
                    assert_eq!(d.text(f64::from(v)), p.spec.text(v), "{}", p.key);
                }
                assert!((d.from_normalized(f64::from(n)) as f32 - v).abs() <= 1e-4 * v.abs().max(1.0), "{} at {n}", p.key);
                assert_eq!(d.sanitize(f64::from(v)) as f32, v, "{}: values survive the trip", p.key);
            }
        }
        assert_eq!(defs()[VOLUME].text(-60.0), "-inf dB");
        assert_eq!(defs()[RATE_KEYS].key, "wobble_keys");
        assert_eq!(defs()[TUNE].key, "voice_tune");
    }

    #[test]
    fn modules_group_the_parameters() {
        let at = |i: usize| MODULES[i];
        assert_eq!((at(OSC.at(0, 3)), at(LFO.at(3, 0)), at(DELAY.at(0, 0)), at(DIST.at(1, 0))), ("Osc 1", "LFO 4", "Effects/Delay", "Effects/Distortion 2"));
        assert_eq!((at(params::MACROS.at(4, 0)), at(VOLUME)), ("Macros", "Master"));
    }
}
