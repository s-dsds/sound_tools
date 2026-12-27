//! Patches as JSON files (extension `.keys`).
//!
//! `{"format": "dsds.keys", "version": 1, "name": ..., "category": ..., "values": {"tine_gap": 0.5, ...}}`.
//! Reading is lenient: whatever is missing or broken takes its default, unknown fields are ignored.
//! Only something that is not a patch of this instrument at all is an error.

use crate::params;
use crate::patch::Patch;
use serde_json::{json, Map, Value};

pub const FORMAT: &str = "dsds.keys";
pub const VERSION: u32 = 1;

/// Why something could not be read as a patch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PatchError {
    /// Not JSON; the parser's words.
    Json(String),
    /// JSON, but not one of these patches.
    Format,
}

impl std::fmt::Display for PatchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PatchError::Json(e) => write!(f, "not a patch file: {e}"),
            PatchError::Format => write!(f, "not a patch of this instrument"),
        }
    }
}

impl std::error::Error for PatchError {}

impl Patch {
    pub fn to_json(&self) -> String {
        let values: Map<String, Value> =
            params::table().iter().zip(self.values).map(|(p, v)| (p.key.clone(), json!(p.spec.sanitize(v)))).collect();
        let whole = json!({
            "format": FORMAT, "version": VERSION, "name": self.name, "category": self.category, "values": values,
        });
        serde_json::to_string_pretty(&whole).expect("a JSON value can always be written")
    }

    pub fn from_json(bytes: &[u8]) -> Result<Patch, PatchError> {
        let value: Value = serde_json::from_slice(bytes).map_err(|e| PatchError::Json(e.to_string()))?;
        if value.get("format").and_then(Value::as_str) != Some(FORMAT) {
            return Err(PatchError::Format);
        }
        let text = |key: &str| value.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
        let mut patch = Patch { name: text("name"), category: text("category"), values: params::defaults() };
        for (v, p) in patch.values.iter_mut().zip(params::table()) {
            if let Some(x) = value.get("values").and_then(|v| v.get(&p.key)).and_then(Value::as_f64) {
                *v = x as f32;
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
    fn a_patch_survives_saving_and_loading_exactly() {
        for patch in crate::factory_patches() {
            assert_eq!(Patch::from_json(patch.to_json().as_bytes()).as_ref(), Ok(patch));
        }
        let odd = Patch::named("Ünïcödé \"quoted\"", "Mine").with("tine_gap", 0.123_456_79).with("trem_rate", 3.33);
        assert_eq!(Patch::from_json(odd.to_json().as_bytes()), Ok(odd));
    }

    #[test]
    fn a_damaged_file_gives_what_can_be_read_and_a_foreign_one_is_refused() {
        let text = br#"{"format": "dsds.keys", "values": {"tine_gap": 7, "reed_gap": "wide", "keys_model": 1.0, "gone": 3}, "more": []}"#;
        let patch = Patch::from_json(text).unwrap();
        assert_eq!((patch.get("tine_gap"), patch.get("reed_gap"), patch.get("keys_model")), (1.0, 0.4, 1.0));
        assert_eq!(Patch::from_json(b"{\"format\": \"dsds.growl\"}"), Err(PatchError::Format));
        assert_eq!(Patch::from_json(b"[]"), Err(PatchError::Format));
        assert!(matches!(Patch::from_json(b"\x00\x01"), Err(PatchError::Json(_))));
    }
}
