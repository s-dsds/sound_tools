//! The host's view of the engine's parameter table: same order, ids, keys and names, shown and
//! typed exactly as the table's own descriptions say.

use dsp_kit::spec::Shape;
use layers_engine::params::{is_silent_at_min, Param, COUNT, PARAMS};
use layers_engine::Controls;
use plugin_kit::{ParamDef, Params, Scale, Unit};
use std::sync::LazyLock;

fn def(index: usize, p: &'static Param) -> ParamDef {
    let s = &p.spec;
    // By way of their text: 0.1 as an f32 is no round number as an f64.
    let exact = |v: f32| v.to_string().parse().unwrap_or(f64::from(v));
    ParamDef {
        id: p.id,
        key: s.key,
        name: s.name,
        min: exact(s.min),
        max: exact(s.max),
        default: exact(s.default),
        unit: Unit::Spec { spec: s, silent_min: is_silent_at_min(index) },
        scale: if matches!(s.shape, Shape::Log { .. } | Shape::LogPercent) { Scale::Log } else { Scale::Linear },
    }
}

static DEFS: LazyLock<Vec<ParamDef>> = LazyLock::new(|| PARAMS.iter().enumerate().map(|(i, p)| def(i, p)).collect());
static MODULES: LazyLock<Vec<&'static str>> = LazyLock::new(|| PARAMS.iter().map(|p| p.module).collect());

/// Every parameter, by index in [`PARAMS`].
pub fn defs() -> &'static [ParamDef] {
    &DEFS
}

/// The parameters at their defaults.
pub fn new() -> Params {
    debug_assert_eq!(DEFS.len(), COUNT);
    Params::with_modules(defs(), &MODULES)
}

/// What the current values ask of the engine. Safe on the audio thread.
pub fn controls(params: &Params) -> Controls {
    Controls::read(|i| params.get(i) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_see_the_engines_table_with_unique_ids_and_keys() {
        let p = new();
        assert_eq!(controls(&p), Controls::default());
        for (i, d) in defs().iter().enumerate() {
            assert_eq!((p.index_of_id(d.id), p.index_of_key(d.key)), (Some(i), Some(i)), "{}", d.key);
            assert!(d.min < d.max && (d.min..=d.max).contains(&d.default), "{}", d.key);
            assert_eq!(d.is_stepped(), PARAMS[i].spec.is_stepped(), "{}", d.key);
        }
        let named = |name: &str| defs().iter().find(|d| d.name == name).map(|d| (d.id, d.min, d.max, d.default));
        assert_eq!(named("Offset"), Some((5, 0.0, 1.0, 0.0)));
        assert_eq!(named("Reverse"), Some((6, 0.0, 1.0, 0.0)));
        assert_eq!(named("Stretch"), Some((7, 0.25, 4.0, 1.0)));
        assert_eq!(named("Layer 16 Tune").map(|d| d.0), Some(253));
        let text = |key: &str, v: f64| defs()[p.index_of_key(key).unwrap()].text(v);
        assert_eq!([text("volume", -60.0), text("gain", 12.0), text("filter", 2.0)], ["-inf dB", "+12.0 dB", "Low 24"]);
    }
}
