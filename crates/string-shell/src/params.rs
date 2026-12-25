//! The host's view of an instrument's parameters: ids, keys and names, shown and typed exactly as
//! the engine's table says.
//!
//! All four instruments share one table with room for everything; each shows only what it has. In
//! here, in the core and in the editor a parameter is its index in that *whole* table (so that
//! `WAH.at(wah::PEDAL)` means the same everywhere). Only the host counts differently: its
//! parameter number n is `exposed(kind)[n]`, and ids of parameters the instrument does not show do
//! not exist for it.

use dsp_kit::spec::Shape;
use plugin_kit::{ParamDef, Params, Scale, Unit};
use std::sync::LazyLock;
use string_engine::params::{self, groove, master, play, Param, Values, GROOVE, MASTER, PARAMS, PLAY};
use string_engine::Kind;

/// Index of the volume.
pub const VOLUME: usize = MASTER.at(master::VOLUME);
/// Index of what the right hand keys do.
pub const RIGHT_KEYS: usize = PLAY.at(play::RIGHT_KEYS);
/// Index of the range of the pitch wheel, in semitones.
pub const BEND: usize = PLAY.at(play::BEND);
/// Index of the pattern that plays.
pub const SLOT: usize = GROOVE.at(groove::SLOT);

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

/// Where the host files a parameter: pedals and the desk together, the player's things together.
fn module(p: &Param) -> &'static str {
    match p.block.key {
        "play" | "bass" | "chord" => "Player",
        "comp" => "Pedals/Compressor",
        "wah" => "Pedals/Wah",
        "fuzz" => "Pedals/Fuzz",
        "phaser" => "Pedals/Phaser",
        "echo" => "Desk/Echo",
        "spring" => "Desk/Spring",
        "dub" => "Desk/Filters",
        "room" => "Desk/Room",
        _ => p.block.name,
    }
}

/// Everything the host may ask about an instrument, made once.
struct View {
    defs: Vec<ParamDef>,
    modules: Vec<&'static str>,
    shown: [bool; PARAMS],
}

static VIEWS: LazyLock<[View; Kind::ALL.len()]> = LazyLock::new(|| {
    Kind::ALL.map(|kind| {
        let table = params::table(kind);
        let mut shown = [false; PARAMS];
        params::exposed(kind).iter().for_each(|&i| shown[i] = true);
        View {
            defs: table.iter().enumerate().map(|(i, p)| def(i, p)).collect(),
            modules: table.iter().map(module).collect(),
            shown,
        }
    })
});

/// The whole table, one row for each index, shown or not.
pub fn defs(kind: Kind) -> &'static [ParamDef] {
    &VIEWS[kind as usize].defs
}

/// Whether the instrument has parameter `index`. Safe on the audio thread once [`new`] has run.
pub fn shows(kind: Kind, index: usize) -> bool {
    VIEWS[kind as usize].shown.get(index).copied().unwrap_or(false)
}

/// The parameters at the instrument's defaults.
pub fn new(kind: Kind) -> Params {
    Params::with_modules(defs(kind), &VIEWS[kind as usize].modules)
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
    use string_engine::params::{exposed, table, WAH};

    #[test]
    fn hosts_see_the_engines_table() {
        for kind in Kind::ALL {
            assert_eq!(defs(kind).len(), PARAMS);
            for (i, (d, p)) in defs(kind).iter().zip(table(kind)).enumerate() {
                assert_eq!((d.id, d.key, d.name), (p.id, p.key.as_str(), p.name.as_str()));
                assert_eq!(d.is_stepped(), p.spec.is_stepped(), "{}", p.key);
                assert_eq!(shows(kind, i), exposed(kind).contains(&i));
                for step in 0..=10 {
                    // Not on the edge between two choices, where rounding in f32 and f64 may differ.
                    let n = step as f32 * 0.0997;
                    let v = p.spec.from_normalized(n);
                    if !(i == VOLUME && step == 0) {
                        assert_eq!(d.text(f64::from(v)), p.spec.text(v), "{}", p.key);
                    }
                    assert!((d.from_normalized(f64::from(n)) as f32 - v).abs() <= 1e-4 * v.abs().max(1.0), "{} at {n}", p.key);
                    assert_eq!(d.sanitize(f64::from(v)) as f32, v, "{}: values survive the trip", p.key);
                }
            }
            assert_eq!(defs(kind)[VOLUME].text(-60.0), "-inf dB");
            assert_eq!(
                [VOLUME, RIGHT_KEYS, BEND, SLOT].map(|i| defs(kind)[i].key),
                ["master_volume", "play_right_keys", "play_bend", "groove_slot"],
            );
            assert!(!shows(kind, PARAMS + 3));
        }
    }

    #[test]
    fn modules_group_the_parameters() {
        let modules = &VIEWS[Kind::Wacka as usize].modules;
        assert_eq!((modules[WAH.at(0)], modules[RIGHT_KEYS], modules[VOLUME]), ("Pedals/Wah", "Player", "Master"));
        assert!(modules.iter().all(|m| !m.is_empty()));
    }
}
