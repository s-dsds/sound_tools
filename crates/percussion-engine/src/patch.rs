//! A complete set-up, and its JSON form (extension `.percussion`).
//!
//! `{"format": "dsds.percussion", "version": 1, "name": ..., "group": ..., "values": {"skins_tune": 2, ...}}`.
//! Reading is lenient: what is missing or broken takes its default and unknown fields are ignored.
//! Only something that is not a Percussion sound at all, or a newer kind of one, is an error.

use crate::params::{self, Values, TABLE};
use serde_json::{json, Value};

pub const FORMAT: &str = "dsds.percussion";
pub const VERSION: u64 = 1;
/// Longest name kept, in characters.
pub const NAME_LEN: usize = 40;

#[derive(Clone, Debug, PartialEq)]
pub struct Patch {
    pub name: String,
    pub group: String,
    pub values: Values,
}

/// Why something could not be read as a patch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PatchError {
    /// Not JSON; the parser's words.
    Json(String),
    /// JSON, but not a Percussion sound.
    Foreign,
    /// Written by a newer version than this one.
    TooNew(u64),
}

impl std::fmt::Display for PatchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Json(e) => write!(f, "not a sound file: {e}"),
            Self::Foreign => write!(f, "not a Percussion sound"),
            Self::TooNew(v) => write!(f, "saved by a newer version (format {v})"),
        }
    }
}

impl std::error::Error for PatchError {}

impl Patch {
    /// The set-up with everything at its default.
    pub fn init() -> Self {
        Self { name: "Init".to_owned(), group: String::new(), values: params::defaults() }
    }

    /// The same with one value changed. An unknown key is a mistake in the program.
    pub fn with(mut self, key: &str, value: f32) -> Self {
        let i = params::index_of(key).unwrap_or_else(|| panic!("no parameter {key}"));
        self.values[i] = TABLE[i].spec.sanitize(value);
        self
    }

    /// The same with a value given as it is shown ("Ladder 24", "-1 oct").
    pub fn pick(self, key: &str, text: &str) -> Self {
        let i = params::index_of(key).unwrap_or_else(|| panic!("no parameter {key}"));
        let value = TABLE[i].spec.parse(text).unwrap_or_else(|| panic!("{key} cannot be {text}"));
        self.with(key, value)
    }

    /// Brings every value into its range.
    pub fn sanitize(&mut self) {
        for (v, p) in self.values.iter_mut().zip(&TABLE) {
            *v = p.spec.sanitize(*v);
        }
        for text in [&mut self.name, &mut self.group] {
            *text = text.chars().filter(|c| !c.is_control()).take(NAME_LEN).collect::<String>().trim().to_owned();
        }
        if self.name.is_empty() {
            self.name = "Unnamed".to_owned();
        }
    }

    pub fn to_json(&self) -> String {
        let values: serde_json::Map<String, Value> =
            TABLE.iter().zip(&self.values).map(|(p, v)| (p.spec.key.to_owned(), json!(v))).collect();
        json!({ "format": FORMAT, "version": VERSION, "name": self.name, "group": self.group, "values": values }).to_string()
    }

    pub fn from_json(bytes: &[u8]) -> Result<Self, PatchError> {
        let file: Value = serde_json::from_slice(bytes).map_err(|e| PatchError::Json(e.to_string()))?;
        if file.get("format").and_then(Value::as_str) != Some(FORMAT) {
            return Err(PatchError::Foreign);
        }
        match file.get("version").and_then(Value::as_u64) {
            Some(v) if v > VERSION => return Err(PatchError::TooNew(v)),
            _ => {}
        }
        let mut patch = Self::init();
        let text = |key: &str| file.get(key).and_then(Value::as_str).map(str::to_owned).unwrap_or_default();
        patch.name = text("name");
        patch.group = text("group");
        for (v, p) in patch.values.iter_mut().zip(&TABLE) {
            if let Some(saved) = file.get("values").and_then(|values| values.get(p.spec.key)).and_then(Value::as_f64) {
                *v = saved as f32;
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
    fn a_sound_survives_its_file_exactly() {
        let mut patch = Patch::init().with("skins_ring", 1.2345);
        for (i, v) in patch.values.iter_mut().enumerate() {
            *v = TABLE[i].spec.from_normalized((i as f32 * 0.317).fract());
        }
        patch.name = "Dry \"one\"".to_owned();
        patch.group = "Played".to_owned();
        assert_eq!(Patch::from_json(patch.to_json().as_bytes()), Ok(patch));
    }

    #[test]
    fn broken_values_are_repaired_and_foreign_files_refused() {
        let read = |s: &str| Patch::from_json(s.as_bytes());
        assert!(matches!(read("not json"), Err(PatchError::Json(_))));
        assert_eq!(read(r#"{"format":"dsds.growl","version":1}"#), Err(PatchError::Foreign));
        assert_eq!(read(r#"{"format":"dsds.percussion","version":9}"#), Err(PatchError::TooNew(9)));
        let p = read(r#"{"format":"dsds.percussion","version":1,"name":"\n","values":{"skins_tune":1e9,"seed":2.6,"vary":"x","gone":1}}"#).unwrap();
        let of = |key: &str| p.values[params::index_of(key).unwrap()];
        assert_eq!((of("skins_tune"), of("seed"), of("vary")), (8.0, 3.0, params::defaults()[params::VARY]));
        assert_eq!(p.name, "Unnamed");
    }
}
