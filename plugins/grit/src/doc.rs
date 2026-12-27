//! How an instance is saved: JSON with the parameters by key and the name of the preset last loaded.
//!
//! `{"format":"dsds.grit","version":1,"params":{"drive":4.0,...},"preset":"Break through the rack"}`

use plugin_kit::Params;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const FORMAT: &str = "dsds.grit";
const VERSION: u32 = 1;
/// Longest preset name believed.
const NAME_LEN: usize = 80;

#[derive(Serialize, Deserialize)]
struct StateFile {
    format: String,
    version: u32,
    /// Plain values by key, so parameters can be added or reordered later.
    params: BTreeMap<String, f64>,
    #[serde(default)]
    preset: Option<String>,
}

/// What a saved state holds.
pub struct Saved {
    pub params: BTreeMap<String, f64>,
    pub preset: Option<String>,
}

#[derive(Debug)]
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

pub fn save_state(params: &Params, preset: Option<&str>) -> Vec<u8> {
    let file = StateFile {
        format: FORMAT.to_owned(),
        version: VERSION,
        params: params.defs().iter().enumerate().map(|(i, d)| (d.key.to_owned(), params.get(i))).collect(),
        preset: preset.map(str::to_owned),
    };
    serde_json::to_vec(&file).expect("state is plain data and always serializes")
}

/// Parses a saved state. Parameters missing from it are to keep their defaults.
pub fn load_state(bytes: &[u8]) -> Result<Saved, StateError> {
    let file: StateFile = serde_json::from_slice(bytes).map_err(|e| StateError::Corrupt(e.to_string()))?;
    if file.format != FORMAT {
        return Err(StateError::Foreign);
    }
    if file.version > VERSION {
        return Err(StateError::TooNew(file.version));
    }
    Ok(Saved { params: file.params, preset: file.preset.filter(|name| name.len() <= NAME_LEN) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::{self, DEFS, DRIVE};

    #[test]
    fn a_state_comes_back_as_it_was_saved() {
        let p = params::new();
        p.set(DRIVE, 7.5);
        let saved = load_state(&save_state(&p, Some("Mine"))).unwrap();
        assert_eq!((saved.params["drive"], saved.params.len(), saved.preset.as_deref()), (7.5, DEFS.len(), Some("Mine")));
        assert_eq!(load_state(&save_state(&p, None)).unwrap().preset, None);
    }

    #[test]
    fn foreign_newer_and_damaged_states_are_refused() {
        assert!(matches!(load_state(b"not json"), Err(StateError::Corrupt(_))));
        assert!(matches!(load_state(br#"{"format":"dsds.glitch","version":1,"params":{}}"#), Err(StateError::Foreign)));
        assert!(matches!(load_state(br#"{"format":"dsds.grit","version":9,"params":{}}"#), Err(StateError::TooNew(9))));
        assert!(load_state(br#"{"format":"dsds.grit","version":1,"params":{}}"#).unwrap().params.is_empty());
    }
}
