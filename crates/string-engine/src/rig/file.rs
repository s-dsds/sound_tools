//! Rigs in JSON: a part of a patch, or small files of their own.
//!
//! `{"format": "dsds.rig", "version": 1, "name": "Tin Yard", "boxes": [{"place": 0, "device": "wah", "x": 1, "y": 0,
//! "on": true, "knobs": {"model": "Velvet", "heel": 420}}, ...], "cables": [{"from": "in", "to": 0, "gain": 1},
//! {"from": 0, "to": "out"}, ...], "wheel": {"cable": 3, "to": 1}, "pressure": {"box": 0, "knob": "pedal", "to": 1}}`.
//!
//! Knobs are in their own units and lists by their words, so that a range or a list may grow. Reading is
//! as lenient as with patches: what is missing or broken takes its default, and what nobody knows is left
//! out.

use super::board::{unpacked, Board};
use super::graph::{Cable, DeviceBox, End, Grip, Handle, Name, BOXES, CABLES, HANDS};
use super::shelf;
use crate::file::PatchError;
use dsp_kit::spec::{Shape, Spec};
use serde_json::{json, Map, Value};

pub const FORMAT: &str = "dsds.rig";
pub const VERSION: u32 = 1;
const HAND: [&str; HANDS] = ["wheel", "pressure"];

/// With as few digits as say which f32 it is.
fn number(v: f32) -> Value {
    v.to_string().parse::<f64>().map_or(Value::Null, |v| json!(v))
}

/// A knob in its own unit, so that reading it back gives the same position again wherever that is
/// possible.
fn knob_to_json(spec: &Spec, at: f32) -> Value {
    let v = spec.from_normalized(at);
    match spec.shape {
        Shape::Choice(labels) => labels.get(v as usize).map_or(number(v), |l| json!(l)),
        Shape::Toggle => json!(v >= 0.5),
        _ => {
            let (mut up, mut down) = (v, v);
            for _ in 0..6 {
                if let Some(same) = [up, down].into_iter().find(|v| spec.to_normalized(*v) == at) {
                    return number(same);
                }
                (up, down) = (up.next_up(), down.next_down());
            }
            number(v)
        }
    }
}

fn knob_from_json(spec: &Spec, v: &Value) -> Option<f32> {
    let plain = match (v, spec.shape) {
        (Value::String(s), Shape::Choice(labels)) => labels.iter().position(|l| l.eq_ignore_ascii_case(s))? as f32,
        (Value::Bool(on), _) => f32::from(u8::from(*on)),
        _ => v.as_f64()? as f32,
    };
    Some(spec.to_normalized(plain))
}

fn end_to_json(end: End) -> Value {
    match end {
        End::Input(0) => json!("in"),
        End::Input(i) => json!(format!("in {}", i + 1)),
        End::Box(i) => json!(i),
        End::Output => json!("out"),
    }
}

fn end_from_json(v: &Value) -> Option<End> {
    match v {
        Value::String(s) if s == "out" => Some(End::Output),
        Value::String(s) if s == "in" => Some(End::Input(0)),
        Value::String(s) => s.strip_prefix("in ")?.parse::<u8>().ok()?.checked_sub(1).map(End::Input),
        _ => u8::try_from(v.as_u64()?).ok().map(End::Box),
    }
}

/// The parts of a rig as fields.
pub(crate) fn to_fields(board: &Board) -> Map<String, Value> {
    let board = board.sanitized();
    let mut boxes = Vec::new();
    for i in 0..BOXES {
        let (Some(b), Some(model)) = (board.rig.boxes[i], board.rig.device(i)) else { continue };
        let row = &board.knobs[i];
        let knobs: Map<String, Value> =
            model.knobs.iter().zip(&row[1..]).map(|(spec, at)| (spec.key.to_owned(), knob_to_json(spec, *at))).collect();
        boxes.push(json!({ "place": i, "device": model.key, "x": number(b.x), "y": number(b.y), "on": row[0] >= 0.5, "knobs": knobs }));
    }
    // By place in the list, as the hands count; what is empty in between stays so.
    let last = board.rig.cables.iter().rposition(Option::is_some).map_or(0, |i| i + 1);
    let cable = |c: &Option<Cable>| {
        c.map_or(Value::Null, |c| json!({ "from": end_to_json(c.from), "to": end_to_json(c.to), "gain": number(c.gain) }))
    };
    let mut out = Map::new();
    out.insert("name".into(), json!(board.rig.name.as_str()));
    out.insert("boxes".into(), Value::Array(boxes));
    out.insert("cables".into(), board.rig.cables[..last].iter().map(cable).collect());
    for (name, grip) in HAND.iter().zip(board.rig.hands) {
        let Some(g) = grip else { continue };
        let what = match g.on {
            Handle::Cable(i) => json!({ "cable": i, "to": number(g.to) }),
            Handle::Knob { place, knob } => {
                let Some(spec) = board.rig.device(place.into()).and_then(|m| m.knobs.get(usize::from(knob))) else { continue };
                json!({ "box": place, "knob": spec.key, "to": number(g.to) })
            }
        };
        out.insert((*name).into(), what);
    }
    out
}

/// What can be read of a rig; None: it has no list of boxes, so it is none.
pub(crate) fn from_fields(v: &Value) -> Option<Board> {
    let mut board = Board::EMPTY;
    board.rig.name = Name::new(v.get("name").and_then(Value::as_str).unwrap_or(""));
    for b in v.get("boxes")?.as_array()? {
        let Some(place) = b.get("place").and_then(Value::as_u64).map(|p| p as usize).filter(|p| *p < BOXES) else { continue };
        let Some(row) = b.get("device").and_then(Value::as_str).and_then(shelf::row) else { continue };
        let Some(model) = shelf::model(row).filter(|_| board.rig.boxes[place].is_none()) else { continue };
        let at = |key: &str| b.get(key).and_then(Value::as_f64).unwrap_or(0.0) as f32;
        board.rig.boxes[place] = Some(DeviceBox { device: row, x: at("x"), y: at("y") });
        let knobs = &mut board.knobs[place];
        *knobs = unpacked(&model);
        knobs[0] = f32::from(u8::from(b.get("on").and_then(Value::as_bool).unwrap_or(true)));
        for (at, spec) in knobs[1..].iter_mut().zip(model.knobs) {
            if let Some(v) = b.get("knobs").and_then(|k| k.get(spec.key)).and_then(|v| knob_from_json(spec, v)) {
                *at = v;
            }
        }
    }
    let cables = v.get("cables").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    for (to, c) in board.rig.cables.iter_mut().zip(cables).take(CABLES) {
        let end = |key: &str| c.get(key).and_then(end_from_json);
        let gain = c.get("gain").and_then(Value::as_f64).unwrap_or(1.0) as f32;
        *to = end("from").zip(end("to")).map(|(from, to)| Cable { from, to, gain });
    }
    for (hand, name) in HAND.iter().enumerate() {
        let Some(h) = v.get(*name) else { continue };
        let index = |key: &str| h.get(key).and_then(Value::as_u64).and_then(|i| u8::try_from(i).ok());
        let knob = |place: u8| board.rig.device(place.into())?.knob(h.get("knob")?.as_str()?);
        let on = match (index("cable"), index("box")) {
            (Some(i), _) => Some(Handle::Cable(i)),
            (_, Some(place)) => knob(place).map(|k| Handle::Knob { place, knob: k as u8 }),
            _ => None,
        };
        let to = h.get("to").and_then(Value::as_f64).unwrap_or(1.0) as f32;
        board.rig.hands[hand] = on.map(|on| Grip { on, to });
    }
    Some(board.sanitized())
}

impl Board {
    /// A file of its own.
    pub fn to_json(&self) -> String {
        let mut all = Map::new();
        all.insert("format".into(), json!(FORMAT));
        all.insert("version".into(), json!(VERSION));
        all.extend(to_fields(self));
        serde_json::to_string_pretty(&Value::Object(all)).unwrap_or_default()
    }

    /// Reads a rig out of a file of its own, or out of a patch of any instrument.
    pub fn from_json(bytes: &[u8]) -> Result<Self, PatchError> {
        let value: Value = serde_json::from_slice(bytes).map_err(|e| PatchError::Json(e.to_string()))?;
        let rig = match value.get("format").and_then(Value::as_str) {
            Some(FORMAT) => Some(&value),
            Some(crate::file::FORMAT) => value.get("rig"),
            _ => None,
        };
        rig.and_then(from_fields).ok_or(PatchError::Format)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kind::Kind;
    use crate::patch::Patch;

    fn some() -> Board {
        let mut board = crate::rig::words::start(Kind::Offbeat, 0);
        board.rig.name = Name::new("Tïn Yard");
        let wah = board.put("wah", (3.5, -2.0), &[("heel", 333.3), ("model", 2.0)]).unwrap();
        board.knobs[usize::from(wah)][0] = 0.0;
        board.rig.connect(End::Input(1), End::Box(wah), 0.3);
        board.rig.connect(End::Box(wah), End::Box(wah), 0.1);
        board.rig.hands[1] = Some(Grip { on: Handle::Knob { place: wah, knob: 1 }, to: 0.8 });
        board
    }

    #[test]
    fn a_rig_survives_the_trip() {
        let board = some();
        let json = board.to_json();
        assert_eq!(Board::from_json(json.as_bytes()), Ok(board));
        assert!(json.contains("\"Velvet\"") && json.contains("\"Tïn Yard\""), "{json}");
    }

    #[test]
    fn knobs_come_back_where_they_were() {
        for model in shelf::models() {
            for spec in model.knobs {
                for i in 0..=1000 {
                    let at = spec.to_normalized(spec.from_normalized(i as f32 / 1000.0));
                    let back = knob_from_json(spec, &knob_to_json(spec, at)).unwrap();
                    assert!((back - at).abs() < 3e-7, "{} {} {at}: {back}", model.key, spec.key);
                }
            }
        }
    }

    #[test]
    fn broken_rigs_give_what_can_be_had() {
        let text = r#"{"format":"dsds.rig","boxes":[{"place":1,"device":"wah","knobs":{"heel":1e9,"toe":"x","model":"Nobody"}},
            {"place":99,"device":"wah"},{"place":2,"device":"flux capacitor"},{"device":"wah"},7],
            "cables":[{"from":"in","to":1,"gain":-3},null,{"from":2,"to":"out"},{"from":1,"to":"out"},{"from":"in 9","to":1}],
            "wheel":{"box":1,"knob":"nonsense"},"pressure":{"cable":77}}"#;
        let board = Board::from_json(text.as_bytes()).unwrap();
        assert_eq!(board.rig.boxes.iter().filter(|b| b.is_some()).count(), 1);
        assert_eq!((board.get(1, "heel"), board.get(1, "model")), (Some(1200.0), Some(0.0)));
        assert!((board.get(1, "toe").unwrap() - 2200.0).abs() < 0.1);
        let cables: Vec<Option<f32>> = board.rig.cables.iter().take(5).map(|c| c.map(|c| c.gain)).collect();
        assert_eq!(cables, [Some(0.0), None, None, Some(1.0), None]);
        assert_eq!(board.rig.hands, [None; 2]);
        assert_eq!(Board::from_json(b"{}"), Err(PatchError::Format));
        assert!(matches!(Board::from_json(b"\x00"), Err(PatchError::Json(_))));
    }

    #[test]
    fn a_rig_can_be_taken_out_of_a_sound() {
        let patch = Patch::init(Kind::Wacka).on(&["fuzz"]);
        assert_eq!(Board::from_json(patch.to_json().as_bytes()), Ok(patch.board()));
    }
}
