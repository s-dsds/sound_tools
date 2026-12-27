//! A complete sound, and sounds as JSON (files end in `.bubble`).
//!
//! `{"format": "dsds.bubble", "version": 1, "name": ..., "category": ..., "values": {"bar_16": 8, ...}}`.
//! Reading is lenient: a value that is missing or broken takes its default, unknown fields are
//! ignored. Only what is no Bubble sound at all is an error.

use crate::params::{self, Values, TABLE};
use serde_json::{json, Map, Value};

pub const FORMAT: &str = "dsds.bubble";
pub const VERSION: u32 = 1;
/// Extension of files with one sound.
pub const EXTENSION: &str = "bubble";
/// Most characters of a name or a category.
const NAME_LEN: usize = 48;

#[derive(Clone, Debug, PartialEq)]
pub struct Patch {
    pub name: String,
    pub category: String,
    pub values: Values,
}

/// Why something could not be read as a sound.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PatchError {
    /// Not JSON; the parser's words.
    Json(String),
    /// JSON, but something else.
    Format,
}

impl std::fmt::Display for PatchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Json(e) => write!(f, "not a sound file: {e}"),
            Self::Format => f.write_str("not a Bubble sound"),
        }
    }
}

impl std::error::Error for PatchError {}

impl Default for Patch {
    fn default() -> Self {
        Self { name: "Init".into(), category: "User".into(), values: params::defaults() }
    }
}

/// `name` without control characters and not too long.
pub fn clean_name(name: &str) -> String {
    name.trim().chars().filter(|c| !c.is_control()).take(NAME_LEN).collect()
}

impl Patch {
    /// The nine drawbars, "888000000".
    pub fn bars(mut self, bars: &str) -> Self {
        for (v, c) in self.values[params::BAR_16..].iter_mut().zip(bars.chars().filter(char::is_ascii_digit)).take(params::BARS) {
            *v = c.to_digit(10).unwrap_or(0) as f32;
        }
        self
    }

    /// Sets a parameter by its place; out of range is brought in.
    pub fn with(mut self, index: usize, value: f32) -> Self {
        self.values[index] = TABLE[index].spec.sanitize(value);
        self
    }

    pub fn to_json(&self) -> String {
        let values: Map<String, Value> = self.values.iter().zip(&TABLE).map(|(v, p)| (p.spec.key.to_owned(), json!(v))).collect();
        let value = json!({ "format": FORMAT, "version": VERSION, "name": self.name, "category": self.category, "values": values });
        serde_json::to_string_pretty(&value).expect("a JSON value can always be written")
    }

    pub fn from_json(bytes: &[u8]) -> Result<Self, PatchError> {
        let value: Value = serde_json::from_slice(bytes).map_err(|e| PatchError::Json(e.to_string()))?;
        if value.get("format").and_then(Value::as_str) != Some(FORMAT) {
            return Err(PatchError::Format);
        }
        let mut patch = Self::default();
        for (field, to) in [("name", &mut patch.name), ("category", &mut patch.category)] {
            if let Some(text) = value.get(field).and_then(Value::as_str).map(clean_name).filter(|t| !t.is_empty()) {
                *to = text;
            }
        }
        if let Some(values) = value.get("values").and_then(Value::as_object) {
            for (v, p) in patch.values.iter_mut().zip(&TABLE) {
                if let Some(x) = values.get(p.spec.key).and_then(Value::as_f64) {
                    *v = p.spec.sanitize(x as f32);
                }
            }
        }
        Ok(patch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sound_survives_the_trip_through_json_with_every_value() {
        let mut patch = Patch { name: "Dub \"One\"".into(), category: "Dub".into(), ..Patch::default() };
        for (i, v) in patch.values.iter_mut().enumerate() {
            *v = TABLE[i].spec.from_normalized((i * 37 % 100) as f32 / 99.0);
        }
        assert_eq!(Patch::from_json(patch.to_json().as_bytes()), Ok(patch));
    }

    #[test]
    fn a_broken_state_gives_defaults_and_something_else_is_refused() {
        let text = r#"{"format":"dsds.bubble","values":{"bar_16":99,"bar_8":"x","swell":0.5,"new":1}}"#;
        let patch = Patch::from_json(text.as_bytes()).unwrap();
        assert_eq!(patch.values[params::BAR_16], 8.0);
        assert_eq!(patch.values[params::BAR_8], TABLE[params::BAR_8].spec.default);
        assert_eq!(patch.values[params::SWELL], 0.5);
        assert_eq!(patch.name, "Init");
        assert_eq!(Patch::from_json(br#"{"format":"dsds.growl"}"#), Err(PatchError::Format));
        assert_eq!(Patch::from_json(b"[1]"), Err(PatchError::Format));
        assert!(matches!(Patch::from_json(b"bubble"), Err(PatchError::Json(_))));
    }
}
