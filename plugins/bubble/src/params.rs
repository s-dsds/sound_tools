//! The host's view of the engine's parameter table: same order, ids, keys and names, shown and
//! typed exactly as the table's own descriptions say.

use bubble_engine::params::{Values, TABLE, VOLUME};
use dsp_kit::spec::Shape;
use plugin_kit::{ParamDef, Params, Scale, Unit};
use std::sync::LazyLock;

static DEFS: LazyLock<Vec<ParamDef>> = LazyLock::new(|| {
    let def = |(index, p): (usize, &'static bubble_engine::params::Param)| ParamDef {
        id: p.id,
        key: p.spec.key,
        name: p.spec.name,
        min: f64::from(p.spec.min),
        max: f64::from(p.spec.max),
        default: f64::from(p.spec.default),
        unit: Unit::Spec { spec: &p.spec, silent_min: index == VOLUME },
        scale: if matches!(p.spec.shape, Shape::Log { .. } | Shape::LogPercent) { Scale::Log } else { Scale::Linear },
    };
    TABLE.iter().enumerate().map(def).collect()
});
static MODULES: LazyLock<Vec<&'static str>> = LazyLock::new(|| TABLE.iter().map(|p| p.block).collect());

/// Every parameter, by its place in `bubble_engine::params::TABLE`.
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

    #[test]
    fn hosts_see_the_engines_table() {
        for (d, p) in defs().iter().zip(&TABLE) {
            assert_eq!((d.id, d.key, d.name, d.is_stepped()), (p.id, p.spec.key, p.spec.name, p.spec.is_stepped()));
            for step in 0..=10 {
                let v = p.spec.from_normalized(step as f32 * 0.0997);
                assert_eq!(d.sanitize(f64::from(v)) as f32, v, "{}: values survive the trip", p.spec.key);
                let same = d.from_normalized(f64::from(step) * 0.0997) as f32;
                assert!((same - v).abs() <= 1e-4 * v.abs().max(1.0), "{}", p.spec.key);
            }
        }
        assert_eq!(defs()[VOLUME].text(-60.0), "-inf dB");
    }
}
