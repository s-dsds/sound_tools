//! Patches as JSON files (extension `.growl`).
//!
//! `{"format": "dsds.growl", "version": 1, "name": ..., "values": {"osc1_pos": 0.5, ...}, ...}`.
//! Reading is lenient: whatever is missing or broken takes its default, unknown fields are
//! ignored. Only something that is not a Growl patch at all is an error.

use crate::params;
use crate::patch::*;
use serde::de::DeserializeOwned;
use serde_json::{json, Map, Value};
use std::sync::Arc;
use wavetable::{FRAME, MAX_FRAMES};

pub const FORMAT: &str = "dsds.growl";
pub const VERSION: u32 = 1;

/// Why something could not be read as a patch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PatchError {
    /// Not JSON; the parser's words.
    Json(String),
    /// JSON, but not a Growl patch.
    Format,
}

impl std::fmt::Display for PatchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PatchError::Json(e) => write!(f, "not a patch file: {e}"),
            PatchError::Format => write!(f, "not a Growl patch"),
        }
    }
}

impl std::error::Error for PatchError {}

impl Patch {
    pub fn to_json(&self) -> String {
        let tables: Vec<Value> = self
            .tables
            .iter()
            .map(|t| match t {
                TableRef::Factory(key) => json!({ "factory": key }),
                TableRef::User(u) => json!({ "user": u.name, "samples": encode_samples(&u.samples) }),
            })
            .collect();
        let value = json!({
            "format": FORMAT,
            "version": VERSION,
            "name": self.name,
            "category": self.category,
            "values": values_by_key(&self.values),
            "tables": tables,
            "lfos": self.lfos,
            "wobble": self.wobble,
            "steps": self.steps,
            "slots": self.slots,
            "macro_names": self.macro_names,
            "fx_order": self.fx_order,
        });
        serde_json::to_string_pretty(&value).expect("a JSON value can always be written")
    }

    pub fn from_json(bytes: &[u8]) -> Result<Patch, PatchError> {
        let value: Value = serde_json::from_slice(bytes).map_err(|e| PatchError::Json(e.to_string()))?;
        let map = value.as_object().ok_or(PatchError::Format)?;
        if map.get("format").and_then(Value::as_str) != Some(FORMAT) {
            return Err(PatchError::Format);
        }
        let mut patch = Patch::init();
        // A file is a whole sound: what it does not mention has the default of the parameter
        // table, not whatever the init patch happens to use.
        patch.values = params::defaults();
        if let Some(name) = text(map, "name") {
            patch.name = name;
        }
        if let Some(category) = text(map, "category") {
            patch.category = category;
        }
        if let Some(values) = map.get("values").and_then(Value::as_object) {
            for (v, p) in patch.values.iter_mut().zip(params::table()) {
                if let Some(x) = values.get(&p.key).and_then(Value::as_f64) {
                    *v = x as f32;
                }
            }
        }
        for (slot, v) in patch.tables.iter_mut().zip(list(map, "tables")) {
            if let Some(t) = read_table(v) {
                *slot = t;
            }
        }
        for (slot, v) in patch.lfos.iter_mut().zip(list(map, "lfos")) {
            if let Some(points) = v.as_array() {
                let points: Vec<Point> = points.iter().filter_map(read).collect();
                if points.len() >= 2 {
                    *slot = Curve(points);
                }
            }
        }
        let wobble: Vec<WobbleStep> = list(map, "wobble").iter().filter_map(read).collect();
        if !wobble.is_empty() {
            patch.wobble = Wobble(wobble);
        }
        let steps: Vec<f32> = list(map, "steps").iter().map(|v| v.as_f64().unwrap_or(0.0) as f32).collect();
        if !steps.is_empty() {
            patch.steps = Steps(steps);
        }
        patch.slots = list(map, "slots").iter().filter_map(read).collect();
        for (slot, v) in patch.macro_names.iter_mut().zip(list(map, "macro_names")) {
            if let Some(name) = v.as_str() {
                *slot = name.to_string();
            }
        }
        // Effects the file leaves out go to the end; see `sanitize` for doubles.
        let mut order: Vec<Fx> = list(map, "fx_order").iter().filter_map(read).collect();
        order.extend(Fx::ALL);
        let mut seen = Vec::new();
        order.retain(|f| !seen.contains(f) && { seen.push(*f); true });
        patch.fx_order.copy_from_slice(&order);
        patch.sanitize();
        Ok(patch)
    }
}

fn text(map: &Map<String, Value>, key: &str) -> Option<String> {
    map.get(key).and_then(Value::as_str).map(str::to_string)
}

fn list<'a>(map: &'a Map<String, Value>, key: &str) -> &'a [Value] {
    map.get(key).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn read<T: DeserializeOwned>(value: &Value) -> Option<T> {
    T::deserialize(value).ok()
}

fn read_table(value: &Value) -> Option<TableRef> {
    if let Some(key) = value.get("factory").and_then(Value::as_str) {
        return Some(TableRef::Factory(key.to_string()));
    }
    let name = value.get("user")?.as_str()?.to_string();
    let samples = decode_samples(value.get("samples")?.as_str()?)?;
    (!samples.is_empty()).then(|| TableRef::User(Arc::new(UserTable { name, samples })))
}

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// What a sample becomes when it is stored: 16 bits.
fn quantize(x: f32) -> i16 {
    // NaN becomes 0.
    (x.clamp(-1.0, 1.0) * 32767.0).round() as i16
}

/// Rounds a sample to what a file can hold, so a patch is the same before and after saving.
pub(crate) fn storable(x: f32) -> f32 {
    f32::from(quantize(x)) / 32767.0
}

fn encode_samples(samples: &[f32]) -> String {
    let bytes: Vec<u8> = samples.iter().flat_map(|&x| quantize(x).to_le_bytes()).collect();
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let word = chunk.iter().enumerate().fold(0u32, |w, (i, &b)| w | u32::from(b) << (16 - 8 * i));
        for i in 0..4 {
            out.push(if i <= chunk.len() { char::from(ALPHABET[(word >> (18 - 6 * i)) as usize & 63]) } else { '=' });
        }
    }
    out
}

fn decode_samples(text: &str) -> Option<Vec<f32>> {
    let mut bytes = Vec::with_capacity(text.len() / 4 * 3);
    let (mut word, mut bits) = (0u32, 0);
    for c in text.bytes().filter(|c| !c.is_ascii_whitespace() && *c != b'=') {
        let digit = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        word = word << 6 | u32::from(digit);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((word >> bits) as u8);
            word &= (1 << bits) - 1;
        }
    }
    let samples = bytes.chunks_exact(2).take(FRAME * MAX_FRAMES);
    Some(samples.map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32767.0).collect())
}
