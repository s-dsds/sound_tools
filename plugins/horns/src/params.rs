//! The host's view of the engine's parameter table: same order, ids, keys and names, shown and
//! typed exactly as the table's own descriptions say.

use dsp_kit::spec::Shape;
use horns_engine::params::{self, sect, section, Param, Values, PLAYER_NAMES};
use plugin_kit::{ParamDef, Params, Scale, Unit};
use std::sync::LazyLock;

/// Index of the volume.
pub const VOLUME: usize = section(sect::VOLUME);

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
/// Where the host files a parameter: under the section or its player.
static MODULES: LazyLock<Vec<&'static str>> =
    LazyLock::new(|| params::table().iter().map(|p| p.player.map_or("Section", |who| PLAYER_NAMES[who])).collect());

/// Every parameter, by index in `horns_engine::params::table()`.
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
    use horns_engine::params::{play, player, table, PARAMS, SAX};

    #[test]
    fn hosts_see_the_engines_table() {
        assert_eq!(defs().len(), PARAMS);
        for (d, p) in defs().iter().zip(table()) {
            assert_eq!((d.id, d.key, d.name), (p.id, p.key.as_str(), p.name.as_str()));
            assert_eq!(d.is_stepped(), p.spec.is_stepped(), "{}", p.key);
            for step in 1..=10 {
                // Not on the edge between two choices, where rounding in f32 and f64 may differ.
                let v = p.spec.from_normalized(step as f32 * 0.0997);
                assert_eq!(d.text(f64::from(v)), p.spec.text(v), "{}", p.key);
                assert_eq!(d.sanitize(f64::from(v)) as f32, v, "{}: values survive the trip", p.key);
            }
        }
        assert_eq!(defs()[VOLUME].text(-60.0), "-inf dB");
        assert_eq!((MODULES[VOLUME], MODULES[player(SAX, play::FALL)]), ("Section", "Saxophone"));
    }
}
