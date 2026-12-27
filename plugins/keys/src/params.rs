//! The host's view of the engine's parameter table: same order, ids, keys and names, shown and typed exactly
//! as the table's own descriptions say.

use dsp_kit::spec::Shape;
use keys_engine::params::{self, Param, Values, MASTER};
use plugin_kit::{ParamDef, Params, Scale, Unit};
use std::sync::LazyLock;

/// Index of the master volume.
pub const VOLUME: usize = params::PARAMS - params::master::COUNT + params::master::VOLUME;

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

static DEFS: LazyLock<Vec<ParamDef>> = LazyLock::new(|| params::table().iter().enumerate().map(|(i, p)| def(i, p)).collect());
/// Where the host files each parameter.
static MODULES: LazyLock<Vec<&'static str>> = LazyLock::new(|| params::table().iter().map(|p| p.block.name).collect());

/// Every parameter, by index in `keys_engine::params::table()`.
pub fn defs() -> &'static [ParamDef] {
    &DEFS
}

/// The parameters at their defaults.
pub fn new() -> Params {
    debug_assert_eq!(VOLUME, MASTER.at(params::master::VOLUME));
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
    use keys_engine::params::{table, PARAMS, STRINGS};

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
        assert_eq!((defs()[VOLUME].key, defs()[VOLUME].text(-60.0).as_str()), ("master_volume", "-inf dB"));
        assert_eq!((MODULES[0], MODULES[STRINGS.at(0)], MODULES[VOLUME]), ("Keys", "Strings", "Master"));
    }
}
