//! The host's view of an instrument's parameters: ids, keys and names, shown and typed exactly as
//! the engine's table says.
//!
//! All instruments and the effect share one table with room for everything; each shows only what it has. In
//! here, in the core and in the editor a parameter is its index in that *whole* table (so that
//! `HAND.at(hand::PLACE)` means the same everywhere). Only the host counts differently: its
//! parameter number n is `exposed(kind)[n]`, and ids of parameters the instrument does not show do
//! not exist for it.
//!
//! The last of the table are the switch and the eight knobs of each place of the rig. They are there
//! in every rig, 0..=1 each, for a host may not lose parameters while it plays; what they are called
//! and how they read is up to the device that stands there now, so [`name`], [`text`] and [`parse`]
//! take the rig. Those of no use now are hidden.

use dsp_kit::spec::Shape;
use clack_extensions::params::{ParamInfo, ParamInfoFlags, ParamInfoWriter};
use clack_plugin::utils::{ClapId, Cookie};
use plugin_kit::{ParamDef, Params, Scale, Unit};
use std::sync::LazyLock;
use string_engine::params::{self, boxed, groove, master, play, Param, Values, GROOVE, MASTER, PARAMS, PLAY};
use string_engine::rig::names;
use string_engine::{Kind, Rig};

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

/// Where the host files a parameter: the player's things together. For those of the rig see
/// [`write_info`].
fn module(p: &Param) -> &'static str {
    match p.block.key {
        "play" | "bass" | "chord" => "Player",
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

/// What parameter `index` is called while the rig is `rig`: "Strum Time", "Tape Echo: Repeats".
pub fn name(rig: &Rig, kind: Kind, index: usize) -> String {
    names::name(rig, kind, index)
}

/// A value as shown: "12 ms", "-inf dB", "1/8.".
pub fn text(rig: &Rig, kind: Kind, index: usize, value: f64) -> String {
    match (boxed(index), defs(kind).get(index)) {
        (Some(_), _) => names::text(rig, kind, index, value as f32),
        (None, Some(def)) => def.text(value),
        (None, None) => String::new(),
    }
}

/// What somebody typed, as a value; None if it makes no sense.
pub fn parse(rig: &Rig, kind: Kind, index: usize, typed: &str) -> Option<f64> {
    match boxed(index) {
        Some(_) => names::parse(rig, kind, index, typed.trim()).map(f64::from),
        None => defs(kind).get(index)?.parse(typed),
    }
}

/// Where a double click takes it.
pub fn default(rig: &Rig, kind: Kind, index: usize) -> f64 {
    f64::from(names::default(rig, kind, index))
}

/// Tells the host about a parameter. Of what may change with the rig, a host that is told so reads
/// name, folder and whether it is hidden again; range and steps are the same in every rig.
pub fn write_info(rig: &Rig, kind: Kind, index: usize, writer: &mut ParamInfoWriter) {
    let Some(def) = defs(kind).get(index) else { return };
    let mut flags = ParamInfoFlags::IS_AUTOMATABLE;
    if def.is_stepped() {
        flags |= ParamInfoFlags::IS_STEPPED;
    }
    if !names::in_use(rig, kind, index) {
        flags |= ParamInfoFlags::IS_HIDDEN;
    }
    let of_box = boxed(index).and_then(|(place, _)| names::box_name(rig, place)).map(|name| format!("Rig/{name}"));
    let module = if boxed(index).is_some() { "Rig" } else { VIEWS[kind as usize].modules[index] };
    writer.set(&ParamInfo {
        id: ClapId::new(def.id),
        flags,
        cookie: Cookie::empty(),
        name: name(rig, kind, index).as_bytes(),
        module: of_box.as_deref().unwrap_or(module).as_bytes(),
        min_value: def.min,
        max_value: def.max,
        default_value: default(rig, kind, index),
    });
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
    use string_engine::params::{box_at, exposed, table, FOOT};
    use string_engine::Board;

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
        assert_eq!((modules[FOOT.at(0)], modules[RIGHT_KEYS], modules[VOLUME]), ("Foot", "Player", "Master"));
        assert!(modules.iter().all(|m| !m.is_empty()));
    }

    #[test]
    fn a_box_reads_as_its_device_does_and_all_else_as_the_table() {
        let kind = Kind::Roots;
        let mut board = Board::EMPTY;
        board.put("tape_echo", (0.0, 0.0), &[]).unwrap();
        let rig = board.rig;
        let time = box_at(0, 1 + rig.device(0).unwrap().knob("time").unwrap());
        assert!(name(&rig, kind, time).starts_with("Tape Echo: "));
        let quarter = parse(&rig, kind, time, " 1/4 ").unwrap();
        assert_eq!(text(&rig, kind, time, quarter), "1/4");
        assert_eq!((text(&rig, kind, VOLUME, -60.0), parse(&rig, kind, VOLUME, "-6 dB")), ("-inf dB".into(), Some(-6.0)));
        assert_eq!((text(&rig, kind, PARAMS, 0.0), parse(&rig, kind, PARAMS, "1")), (String::new(), None));
        // Whatever stands there, the host sees the same range.
        let ranges = |i: usize| (defs(kind)[i].min, defs(kind)[i].max, defs(kind)[i].is_stepped());
        for p in 0..12 {
            assert_eq!(ranges(box_at(p, 0)), (0.0, 1.0, true));
            assert!((1..9).all(|k| ranges(box_at(p, k)) == (0.0, 1.0, false)));
        }
    }
}
