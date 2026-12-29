//! How an instance is saved: JSON, every parameter by its key.

use plugin_kit::Params;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const FORMAT: &str = "dsds.space";
const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct StateFile {
    format: String,
    version: u32,
    /// The preset it was made from, for the window.
    #[serde(default)]
    preset: String,
    #[serde(default)]
    params: BTreeMap<String, f64>,
}

#[derive(Debug, PartialEq)]
pub enum StateError {
    /// Not a state written by this plugin.
    Foreign,
    /// Written by a newer version than this build understands.
    TooNew(u32),
    Corrupt(String),
}

impl std::fmt::Display for StateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Foreign => write!(f, "state does not belong to this plugin"),
            Self::TooNew(v) => write!(f, "state was saved by a newer version (format {v})"),
            Self::Corrupt(e) => write!(f, "state is damaged: {e}"),
        }
    }
}

impl std::error::Error for StateError {}

pub fn save(params: &Params, preset: &str) -> Vec<u8> {
    let file = StateFile {
        format: FORMAT.to_owned(),
        version: VERSION,
        preset: preset.to_owned(),
        params: params.defs().iter().enumerate().map(|(i, d)| (d.key.to_owned(), params.get(i))).collect(),
    };
    serde_json::to_vec(&file).expect("state is plain data and always serializes")
}

/// The parameters by key and the name of the preset. Parameters it does not have keep their defaults.
pub fn load(bytes: &[u8]) -> Result<(BTreeMap<String, f64>, String), StateError> {
    let file: StateFile = serde_json::from_slice(bytes).map_err(|e| StateError::Corrupt(e.to_string()))?;
    if file.format != FORMAT {
        return Err(StateError::Foreign);
    }
    if file.version > VERSION {
        return Err(StateError::TooNew(file.version));
    }
    Ok((file.params, file.preset))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_saved_comes_back_and_nothing_else_is_taken() {
        let params = crate::params::new();
        for i in 0..params.len() {
            params.set_normalized(i, 0.31);
        }
        let (values, preset) = load(&save(&params, "Clean Hall (Send)")).unwrap();
        let other = crate::params::new();
        other.load(&values);
        assert_eq!(preset, "Clean Hall (Send)");
        assert!((0..params.len()).all(|i| params.get(i) == other.get(i)));

        assert_eq!(load(br#"{"format":"dsds.other","version":1}"#).unwrap_err(), StateError::Foreign);
        assert_eq!(load(br#"{"format":"dsds.space","version":9}"#).unwrap_err(), StateError::TooNew(9));
        assert!(matches!(load(b"{"), Err(StateError::Corrupt(_))));
        assert!(load(br#"{"format":"dsds.space","version":1,"params":{"width":0.5}}"#).unwrap().0.contains_key("width"));
    }
}
