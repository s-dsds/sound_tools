//! A complete sound: a name and a value for every parameter; saved as JSON (extension `.horns`).
//!
//! `{"format": "dsds.horns", "version": 1, "name": ..., "category": ..., "values": {"voicing": 1, ...}}`.
//! Reading is lenient: a value that is missing or broken takes its default, unknown ones are
//! ignored. Only something that is not a patch at all is an error.

use crate::params::{self, index_of, table, Values};
use dsp_kit::spec::Shape;
use serde_json::{json, Map, Value};

pub const FORMAT: &str = "dsds.horns";
pub const VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq)]
pub struct Patch {
    pub name: String,
    pub category: String,
    pub values: Values,
}

/// Why something could not be read as a patch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PatchError {
    /// Not JSON; the parser's words.
    Json(String),
    /// JSON, but not a patch of this instrument.
    Format,
}

impl std::fmt::Display for PatchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PatchError::Json(e) => write!(f, "not a patch file: {e}"),
            PatchError::Format => write!(f, "not a patch for this instrument"),
        }
    }
}

impl std::error::Error for PatchError {}

impl Patch {
    /// All three players at their defaults.
    pub fn init() -> Self {
        Self::named("Init", "Init")
    }

    pub fn named(name: &str, category: &str) -> Self {
        Self { name: name.to_owned(), category: category.to_owned(), values: params::defaults() }
    }

    /// The same with one value changed. Panics on an unknown key: for presets, tests and tools.
    pub fn with(mut self, key: &str, value: f32) -> Self {
        let i = index_of(key).unwrap_or_else(|| panic!("no parameter {key}"));
        self.values[i] = table()[i].spec.sanitize(value);
        self
    }

    /// The same with a list set by the label of its choice.
    pub fn pick(self, key: &str, label: &str) -> Self {
        let i = index_of(key).unwrap_or_else(|| panic!("no parameter {key}"));
        let Shape::Choice(labels) = table()[i].spec.shape else { panic!("{key} is not a list") };
        let at = labels.iter().position(|l| *l == label).unwrap_or_else(|| panic!("{key} has no {label}"));
        self.with(key, at as f32)
    }

    pub fn get(&self, key: &str) -> Option<f32> {
        index_of(key).map(|i| self.values[i])
    }

    /// Brings every value into its range.
    pub fn sanitize(&mut self) {
        for (v, p) in self.values.iter_mut().zip(table()) {
            *v = p.spec.sanitize(*v);
        }
    }

    pub fn to_json(&self) -> String {
        let values: Map<String, Value> = table().iter().zip(&self.values).map(|(p, v)| (p.key.clone(), json!(v))).collect();
        let value = json!({
            "format": FORMAT,
            "version": VERSION,
            "name": self.name,
            "category": self.category,
            "values": values,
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
        let text = |key: &str| map.get(key).and_then(Value::as_str).map(|s| s.chars().take(120).collect::<String>());
        patch.name = text("name").unwrap_or(patch.name);
        patch.category = text("category").unwrap_or(patch.category);
        if let Some(values) = map.get("values").and_then(Value::as_object) {
            for (v, p) in patch.values.iter_mut().zip(table()) {
                if let Some(x) = values.get(&p.key).and_then(Value::as_f64) {
                    *v = x as f32;
                }
            }
        }
        patch.sanitize();
        Ok(patch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_patch_survives_the_trip_to_json_and_back() {
        let mut patch = Patch::named("Some \"thing\"", "Ska");
        for (i, (v, p)) in patch.values.iter_mut().zip(table()).enumerate() {
            *v = p.spec.from_normalized((i * 37 % 100) as f32 / 99.0);
        }
        assert_eq!(Patch::from_json(patch.to_json().as_bytes()), Ok(patch));
    }

    #[test]
    fn broken_files_are_refused_and_broken_values_repaired() {
        assert!(matches!(Patch::from_json(b"{"), Err(PatchError::Json(_))));
        assert_eq!(Patch::from_json(b"[1]"), Err(PatchError::Format));
        assert_eq!(Patch::from_json(br#"{"format": "something.else"}"#), Err(PatchError::Format));
        let odd = br#"{"format": "dsds.horns", "values": {"voicing": 1e9, "trumpet_fall": "deep", "nonsense": 1, "hand": 0.5}}"#;
        let patch = Patch::from_json(odd).unwrap();
        assert_eq!(patch.get("voicing"), Some((crate::params::sect::VOICINGS.len() - 1) as f32), "clamped");
        assert_eq!(patch, Patch { values: patch.values, ..Patch::init() });
        assert_eq!((patch.get("hand"), patch.get("trumpet_fall")), (Some(0.5), Patch::init().get("trumpet_fall")));
    }
}
