//! The host's view of the engine's table of parameters: same order, ids, keys and names, shown and typed as
//! the table itself says.

use dsp_kit::spec::Shape;
use plugin_kit::{ParamDef, Params, Scale, Unit};
use std::sync::LazyLock;
use space_engine::params::{COUNT, EARLY, LATE, PARAMS};
use space_engine::Settings;

static DEFS: LazyLock<[ParamDef; COUNT]> = LazyLock::new(|| {
    std::array::from_fn(|i| {
        let s = &PARAMS[i].spec;
        ParamDef {
            id: PARAMS[i].id,
            key: s.key,
            name: s.name,
            min: f64::from(s.min),
            max: f64::from(s.max),
            default: f64::from(s.default),
            unit: Unit::Spec { spec: s, silent_min: i == EARLY || i == LATE },
            scale: if matches!(s.shape, Shape::Log { .. } | Shape::LogPercent) { Scale::Log } else { Scale::Linear },
        }
    })
});
/// The sections, as groups in the host's list.
static MODULES: LazyLock<[&'static str; COUNT]> = LazyLock::new(|| std::array::from_fn(|i| PARAMS[i].section));

/// The parameters at their defaults.
pub fn new() -> Params {
    Params::with_modules(&*DEFS, &*MODULES)
}

/// The values as the engine wants them. Safe on the audio thread.
pub fn settings(params: &Params) -> Settings {
    Settings::from_fn(|i| params.get(i) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_see_the_engines_table_and_values_survive_the_trip() {
        let params = new();
        assert_eq!((params.len(), settings(&params)), (COUNT, Settings::default()));
        for (i, p) in PARAMS.iter().enumerate() {
            let d = params.def(i);
            assert_eq!((d.id, d.key, d.is_stepped()), (p.id, p.spec.key, p.spec.is_stepped()));
            for step in 1..10 {
                // Not on the edge between two choices, where rounding in f32 and f64 may differ.
                let v = p.spec.from_normalized(step as f32 * 0.0997);
                assert_eq!(d.text(f64::from(v)), p.spec.text(v), "{}", p.spec.name);
                params.set(i, f64::from(v));
                assert_eq!(settings(&params).get(i), f64::from(v), "{}", p.spec.name);
            }
        }
        assert_eq!(params.def(LATE).text(-60.0), "-inf dB");
    }
}
