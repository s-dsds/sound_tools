//! Patches as JSON files, one extension for each instrument (`.upright`, `.roots`...).
//!
//! `{"format": "dsds.strings", "version": 1, "kind": "roots", "name": ..., "values":
//! {"hand_place": 0.5, ...}, "rig": {"boxes": [...], "cables": [...]}, "grooves": [{"name": ..., "grid": "1/16",
//! "length": 16, "steps": [...]}, ...]}`. What a rig looks like is said at [`crate::rig::file`].
//! `"take": "worn"` and `"origin": "Roots Skank"` say which take of which factory sound it is or once was
//! ([`crate::takes`]). Files from before there were takes have neither: those start from the take that sounds as
//! everything did then, and are taken for the factory sound whose name they have.
//! Reading is lenient: whatever is missing or broken takes its default, unknown fields are
//! ignored. Something that is not a patch at all, or a patch of another instrument, is an error.

use crate::kind::Kind;
use crate::params;
use crate::patch::{Degree, Grid, Groove, Part, Patch, Step, Stroke, STEPS};
use crate::rig::{self, Name};
use crate::takes;
use serde_json::{json, Map, Value};

pub const FORMAT: &str = "dsds.strings";
pub const VERSION: u32 = 1;

/// Why something could not be read as a patch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PatchError {
    /// Not JSON; the parser's words.
    Json(String),
    /// JSON, but not a patch.
    Format,
    /// A patch, but of another instrument: its key.
    Kind(String),
}

impl std::fmt::Display for PatchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PatchError::Json(e) => write!(f, "not a patch file: {e}"),
            PatchError::Format => write!(f, "not a patch file"),
            PatchError::Kind(k) => write!(f, "a sound for {k}"),
        }
    }
}

impl std::error::Error for PatchError {}

fn step_to_json(kind: Kind, s: &Step) -> Value {
    if !s.on && s.wah == Step::OFF.wah {
        return Value::Null;
    }
    let mut out = Map::new();
    if !s.on {
        out.insert("off".into(), json!(true));
    }
    out.insert("style".into(), json!(kind.styles()[usize::from(s.style).min(crate::kind::STYLES - 1)].key));
    out.insert("velocity".into(), json!(s.velocity));
    out.insert("length".into(), json!(s.length));
    // Only what is not as usual, to keep files readable.
    if s.degree != Degree::Root {
        out.insert("note".into(), json!(s.degree.key()));
    }
    if s.part != Part::All {
        out.insert("part".into(), json!(s.part.key()));
    }
    if s.stroke != Stroke::Auto {
        out.insert("stroke".into(), json!(s.stroke.key()));
    }
    if s.shift != 0 {
        out.insert("shift".into(), json!(s.shift));
    }
    if s.wah != Step::OFF.wah {
        out.insert("wah".into(), json!(s.wah));
    }
    Value::Object(out)
}

fn named<T: Copy>(value: &Value, field: &str, all: &[T], key: impl Fn(T) -> &'static str) -> Option<T> {
    let text = value.get(field)?.as_str()?;
    all.iter().copied().find(|t| key(*t) == text)
}

fn step_from_json(kind: Kind, v: &Value) -> Step {
    let mut s = Step::OFF;
    if !v.is_object() {
        return s;
    }
    let number = |field: &str, or: f32| v.get(field).and_then(Value::as_f64).map_or(or, |n| n as f32);
    s.on = !v.get("off").and_then(Value::as_bool).unwrap_or(false);
    s.style = v.get("style").and_then(Value::as_str).and_then(|k| kind.style_named(k)).unwrap_or(0) as u8;
    s.velocity = number("velocity", s.velocity);
    s.length = number("length", s.length);
    s.wah = number("wah", s.wah);
    s.shift = number("shift", 0.0) as i8;
    s.degree = named(v, "note", &Degree::ALL, Degree::key).unwrap_or_default();
    s.part = named(v, "part", &Part::ALL, Part::key).unwrap_or_default();
    s.stroke = named(v, "stroke", &Stroke::ALL, Stroke::key).unwrap_or_default();
    s.sanitized()
}

fn groove_to_json(kind: Kind, g: &Groove) -> Value {
    // Steps past the end too: they are back when the pattern is made longer again.
    let last = g.steps.iter().rposition(|s| s.on || *s != Step::OFF).map_or(0, |i| i + 1);
    let steps: Vec<Value> = g.steps[..last.max(g.active().len())].iter().map(|s| step_to_json(kind, s)).collect();
    json!({ "name": g.name(), "grid": g.grid.name(), "length": g.active().len(), "steps": steps })
}

fn groove_from_json(kind: Kind, v: &Value) -> Groove {
    let mut g = Groove::empty();
    g.set_name(v.get("name").and_then(Value::as_str).unwrap_or(""));
    g.grid = named(v, "grid", &Grid::ALL, Grid::name).unwrap_or_default();
    if let Some(steps) = v.get("steps").and_then(Value::as_array).filter(|s| !s.is_empty()) {
        let length = v.get("length").and_then(Value::as_u64).map_or(steps.len(), |n| n as usize);
        g.len = length.clamp(1, STEPS) as u8;
        for (to, from) in g.steps.iter_mut().zip(steps) {
            *to = step_from_json(kind, from);
        }
    }
    g.sanitized()
}

impl Patch {
    pub fn to_json(&self) -> String {
        let table = params::table(self.kind);
        // The knobs of the rig are saved with their boxes, by name.
        let values = params::exposed(self.kind).iter().filter(|i| params::boxed(**i).is_none());
        let values: Map<String, Value> = values.map(|&i| (table[i].key.clone(), json!(self.values[i]))).collect();
        let grooves: Vec<Value> = self.grooves.iter().map(|g| groove_to_json(self.kind, g)).collect();
        let take = self.kind.takes().get(usize::from(self.take)).map(|t| t.key);
        let mut value = json!({
            "format": FORMAT,
            "version": VERSION,
            "kind": self.kind.key(),
            "name": self.name,
            "category": self.category,
            "take": take,
            "origin": self.origin.as_str(),
            "values": values,
            "rig": rig::file::to_fields(&self.board()),
        });
        if !self.kind.is_effect() {
            value["grooves"] = json!(grooves);
        }
        // Cannot fail: no maps with odd keys, no failing serializers.
        serde_json::to_string_pretty(&value).unwrap_or_default()
    }

    /// Reads a patch of `kind`.
    pub fn from_json(kind: Kind, bytes: &[u8]) -> Result<Self, PatchError> {
        let value: Value = serde_json::from_slice(bytes).map_err(|e| PatchError::Json(e.to_string()))?;
        if value.get("format").and_then(Value::as_str) != Some(FORMAT) {
            return Err(PatchError::Format);
        }
        match value.get("kind").and_then(Value::as_str) {
            Some(k) if k == kind.key() => {}
            Some(k) => return Err(PatchError::Kind(k.to_owned())),
            None => return Err(PatchError::Format),
        }
        let text = |field: &str, or: &str| value.get(field).and_then(Value::as_str).unwrap_or(or).to_owned();
        let take = value.get("take").map_or(kind.take_before(), |t| t.as_str().and_then(|t| kind.take_named(t)).unwrap_or(0));
        let mut patch = Patch::recorded(kind, take, &text("name", "Untitled"), &text("category", ""));
        if value.get("take").is_none() && kind != Kind::Upright && !kind.is_effect() {
            // Worn is not quite what was heard then: its cable is shorter.
            patch.set("pickup_cable", 0.0);
        }
        if value.get("origin").is_some() || takes::origin(&patch).is_none() {
            patch.origin = Name::new(&text("origin", ""));
        }
        let table = params::table(kind);
        for &i in params::exposed(kind).iter().filter(|i| params::boxed(**i).is_none()) {
            if let Some(v) = value.get("values").and_then(|v| v.get(&table[i].key)).and_then(Value::as_f64) {
                patch.values[i] = table[i].spec.sanitize(v as f32);
            }
        }
        if let Some(board) = value.get("rig").and_then(rig::file::from_fields) {
            patch.set_board(&board);
        }
        if let Some(grooves) = value.get("grooves").and_then(Value::as_array) {
            for (to, from) in patch.grooves.iter_mut().zip(grooves) {
                *to = groove_from_json(kind, from);
            }
        }
        Ok(patch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::factory_patches;
    use crate::takes::factory_take;

    #[test]
    fn a_patch_survives_the_trip() {
        for kind in Kind::INSTRUMENTS {
            let mut patch = Patch::named(kind, "Tëst", "Dub").with("hand_place", 0.123).on(&["echo"]);
            let mut g = Groove::empty();
            g.set_name("One drop");
            (g.grid, g.len) = (Grid::EighthTriplet, 12);
            g.steps[2] = Step { on: true, style: 5, velocity: 0.33, length: 2.5, degree: Degree::LowFifth, part: Part::Note, stroke: Stroke::Up, shift: -3, wah: 0.9 };
            g.steps[3].wah = 0.1;
            patch = patch.groove(3, g);
            assert_eq!(Patch::from_json(kind, patch.to_json().as_bytes()), Ok(patch));
        }
    }

    #[test]
    fn an_effect_is_saved_without_patterns() {
        let kind = Kind::Dubwise;
        let patch = Patch::named(kind, "T\u{eb}st", "Echo").with("desk_hand1", 0.3).with("desk_input", 5.0).with("throw", 1.0);
        let text = patch.to_json();
        assert!(!text.contains("grooves") && !text.contains("hand_place"));
        assert_eq!(Patch::from_json(kind, text.as_bytes()), Ok(patch));
        assert_eq!(Patch::from_json(Kind::Roots, text.as_bytes()), Err(PatchError::Kind("dubwise".into())));
    }

    #[test]
    fn the_least_a_file_can_say_is_enough_for_all_five() {
        // Written by hand or by something else: what it is for, and nothing more.
        for kind in Kind::ALL {
            let text = format!(r#"{{"format":"dsds.strings","kind":"{}","name":"By hand"}}"#, kind.key());
            let read = Patch::from_json(kind, text.as_bytes()).unwrap();
            assert_eq!((read.kind, read.name.as_str()), (kind, "By hand"));
        }
        let effect = Patch::from_json(Kind::Dubwise, br#"{"format":"dsds.strings","kind":"dubwise"}"#).unwrap();
        assert!(effect.values == Patch::init(Kind::Dubwise).values, "nothing was said, so nothing is turned");
    }

    #[test]
    fn a_file_says_which_take_of_which_sound_it_is() {
        for kind in Kind::INSTRUMENTS {
            for take in 0..kind.takes().len() {
                let mut patch = factory_take(kind, 2, take).clone();
                patch.name = "Mine".into();
                let json = patch.to_json();
                assert!(json.contains(&format!("\"take\": \"{}\"", kind.takes()[take].key)));
                let back = Patch::from_json(kind, json.as_bytes()).unwrap();
                assert_eq!((usize::from(back.take), back.origin.as_str()), (take, factory_patches(kind)[2].name.as_str()));
                assert_eq!(back, patch);
            }
        }
    }

    #[test]
    fn a_file_from_before_there_were_takes_loads_as_it_did() {
        let read = |name: &str, more: &str| {
            let text = format!(r#"{{"format":"dsds.strings","kind":"wacka","name":"{name}","values":{{"hand_place":0.3}}{more}}}"#);
            Patch::from_json(Kind::Wacka, text.as_bytes()).unwrap()
        };
        let old = read("Stakeout", "");
        assert_eq!((usize::from(old.take), old.origin.as_str()), (Kind::Wacka.take_before(), "Stakeout"));
        assert_eq!((old.get("pickup_cable"), old.get("hand_place")), (Some(0.0), Some(0.3)), "what it did not know yet");
        assert_eq!(read("My own", "").origin, Name::EMPTY);
        assert!(read("My own", "").in_take(0).is_none(), "nobody knows what it was made from");
        // One from a version that knows more than this one.
        let odd = read("Stakeout", r#","take":"moon","origin":7"#);
        assert_eq!((odd.take, odd.origin), (0, Name::EMPTY));
    }

    #[test]
    fn steps_past_the_end_are_kept() {
        let mut g = Groove::empty();
        for i in [0, 4, 8, 12] {
            g.steps[i] = Step { on: true, ..Step::OFF };
        }
        g.steps[14].wah = 0.9;
        g.len = 8;
        let patch = Patch::init(Kind::Wacka).groove(0, g);
        let back = Patch::from_json(Kind::Wacka, patch.to_json().as_bytes()).unwrap();
        assert_eq!(back.grooves[0], g);
    }

    #[test]
    fn broken_files_give_what_can_be_had() {
        let text = r#"{"format":"dsds.strings","kind":"roots","values":{"hand_place":9,"hand_dig":"x","nonsense":1},
            "grooves":[{"grid":"1/7","steps":[null,{"style":"nope","velocity":-4,"note":"h"},5]},7]}"#;
        let p = Patch::from_json(Kind::Roots, text.as_bytes()).unwrap();
        assert_eq!((p.get("hand_place"), p.get("hand_dig")), (Some(1.0), Patch::init(Kind::Roots).get("hand_dig")));
        assert_eq!((p.grooves[0].len, p.grooves[0].steps[1].on, p.grooves[0].steps[1].velocity), (3, true, 0.0));
        assert_eq!(p.grooves[1], Groove::empty());
    }

    #[test]
    fn a_patch_of_another_instrument_is_refused() {
        let json = Patch::init(Kind::Wacka).to_json();
        assert_eq!(Patch::from_json(Kind::Roots, json.as_bytes()), Err(PatchError::Kind("wacka".into())));
        assert_eq!(Patch::from_json(Kind::Roots, b"{}"), Err(PatchError::Format));
        assert!(matches!(Patch::from_json(Kind::Roots, b"\x00"), Err(PatchError::Json(_))));
    }
}
