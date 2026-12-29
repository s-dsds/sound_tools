//! The host's view of the engine's parameter table: same order, ids, keys and names, shown and
//! typed as the table's own descriptions say.

use dsp_kit::spec::Shape;
use plugin_kit::{ParamDef, Params, Scale, Unit};
use percussion_engine::params::{Values, COUNT, FADERS, TABLE};
use std::sync::LazyLock;

static DEFS: LazyLock<Vec<ParamDef>> = LazyLock::new(|| {
    TABLE
        .iter()
        .enumerate()
        .map(|(i, p)| ParamDef {
            id: p.id,
            key: p.spec.key,
            name: p.spec.name,
            min: f64::from(p.spec.min),
            max: f64::from(p.spec.max),
            default: f64::from(p.spec.default),
            unit: Unit::Spec { spec: &p.spec, silent_min: FADERS.contains(&i) },
            scale: if matches!(p.spec.shape, Shape::Log { .. } | Shape::LogPercent) { Scale::Log } else { Scale::Linear },
        })
        .collect()
});

/// Where the host files each parameter.
static MODULES: LazyLock<Vec<&'static str>> = LazyLock::new(|| TABLE.iter().map(|p| p.module).collect());

/// The parameters at their defaults.
pub fn new() -> Params {
    Params::with_modules(&DEFS, &MODULES)
}

/// The current values. Safe on the audio thread.
pub fn read(params: &Params) -> Values {
    std::array::from_fn::<f32, COUNT, _>(|i| params.get(i) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_see_the_engines_table() {
        assert_eq!(DEFS.len(), COUNT);
        for (d, p) in DEFS.iter().zip(&TABLE) {
            assert_eq!((d.id, d.key, d.name), (p.id, p.spec.key, p.spec.name));
            assert_eq!(d.is_stepped(), p.spec.is_stepped(), "{}", d.key);
            for step in 1..=10 {
                // Not on the edge between two choices, where rounding in f32 and f64 may differ.
                let v = p.spec.from_normalized(step as f32 * 0.0997);
                assert_eq!(d.text(f64::from(v)), p.spec.text(v), "{}", d.key);
                assert_eq!(d.sanitize(f64::from(v)) as f32, v, "{}: values survive the trip", d.key);
            }
        }
        assert!(FADERS.iter().all(|i| DEFS[*i].text(-60.0) == "-inf dB"));
        let params = new();
        assert_eq!(read(&params), percussion_engine::params::defaults());
    }
}
