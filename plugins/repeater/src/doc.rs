//! Everything the user edits that is not an automatable parameter (which keys do what), and how
//! it is saved.

use plugin_kit::Params;
use repeater_engine::{Layout, Role, DIVISIONS, MODIFIERS};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// [`Layout::tone_base`] value that leaves no key to the tones.
pub const NO_TONES: u8 = 128;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Document {
    pub layout: Layout,
}

impl Document {
    /// Repairs anything out of range. Call after loading and after edits.
    pub fn sanitize(&mut self) {
        let l = &mut self.layout;
        l.mod_base = l.mod_base.min(127);
        l.rate_base = l.rate_base.min(127);
        l.tone_base = l.tone_base.min(NO_TONES);
        for rate in &mut l.rates {
            *rate = (*rate).min(DIVISIONS.len() as u8 - 1);
        }
    }

    /// What each key does, for hosts that label their piano roll: `(key, name)` in key order.
    /// Tone keys are left unnamed: they play the note they are. Where zones overlap the name is
    /// that of the role the key plays.
    pub fn key_names(&self) -> Vec<(u8, String)> {
        (0..=127u8)
            .filter_map(|key| match self.layout.role(key)? {
                Role::Modifier(i) => Some((key, MODIFIERS[i].to_owned())),
                Role::Rate(d) => Some((key, DIVISIONS[d].0.to_owned())),
                Role::Tone => None,
            })
            .collect()
    }
}

/// The saved form of [`Document`].
#[derive(Serialize, Deserialize)]
#[serde(default)]
struct SavedDoc {
    mod_base: u8,
    rate_base: u8,
    /// Length of each rate key by its label in [`DIVISIONS`] ("1/8"), so the table can change
    /// order without breaking saved projects.
    rates: Vec<String>,
    tone_base: u8,
}

impl Default for SavedDoc {
    fn default() -> Self {
        Self::from(&Document::default())
    }
}

impl From<&Document> for SavedDoc {
    fn from(doc: &Document) -> Self {
        let l = &doc.layout;
        Self {
            mod_base: l.mod_base,
            rate_base: l.rate_base,
            rates: l.rates.iter().map(|&d| DIVISIONS[usize::from(d).min(DIVISIONS.len() - 1)].0.to_owned()).collect(),
            tone_base: l.tone_base,
        }
    }
}

impl From<SavedDoc> for Document {
    /// Unknown or missing rate lengths keep their defaults.
    fn from(saved: SavedDoc) -> Self {
        let mut rates = Layout::default().rates;
        for (slot, label) in rates.iter_mut().zip(&saved.rates) {
            if let Some(d) = DIVISIONS.iter().position(|(l, _)| l == label) {
                *slot = d as u8;
            }
        }
        let mut doc =
            Document { layout: Layout { mod_base: saved.mod_base, rate_base: saved.rate_base, rates, tone_base: saved.tone_base } };
        doc.sanitize();
        doc
    }
}

const FORMAT: &str = "dsds.repeater";
const VERSION: u32 = 1;

/// The saved form of a plugin instance.
#[derive(Serialize, Deserialize)]
struct StateFile {
    format: String,
    version: u32,
    /// Parameter values by key, so parameters can be added or reordered later.
    params: BTreeMap<String, f64>,
    doc: SavedDoc,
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

pub fn save_state(params: &Params, doc: &Document) -> Vec<u8> {
    let file = StateFile {
        format: FORMAT.to_owned(),
        version: VERSION,
        params: params.defs().iter().enumerate().map(|(i, d)| (d.key.to_owned(), params.get(i))).collect(),
        doc: SavedDoc::from(doc),
    };
    serde_json::to_vec(&file).expect("state is plain data and always serializes")
}

/// Parses a saved state. Parameters missing from it keep their defaults.
pub fn load_state(bytes: &[u8]) -> Result<(BTreeMap<String, f64>, Document), StateError> {
    let file: StateFile = serde_json::from_slice(bytes).map_err(|e| StateError::Corrupt(e.to_string()))?;
    if file.format != FORMAT {
        return Err(StateError::Foreign);
    }
    if file.version > VERSION {
        return Err(StateError::TooNew(file.version));
    }
    Ok((file.params, Document::from(file.doc)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::{DEFS, SPEED};
    use repeater_engine::RATE_KEYS;

    #[test]
    fn state_round_trips() {
        let params = Params::new(&DEFS);
        params.set(SPEED, 2.0);
        let mut doc = Document::default();
        doc.layout.mod_base = 12;
        doc.layout.rates[3] = 0;
        doc.layout.tone_base = NO_TONES;
        let bytes = save_state(&params, &doc);
        let (values, loaded) = load_state(&bytes).unwrap();
        assert_eq!(loaded, doc);
        assert_eq!(values["speed"], 2.0);
        assert_eq!(values.len(), DEFS.len());
        let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(json["doc"]["rates"][3], "2/1", "lengths are saved by name");
    }

    #[test]
    fn rejects_foreign_and_newer_states_and_repairs_bad_ones() {
        assert!(matches!(load_state(b"not json"), Err(StateError::Corrupt(_))));
        assert!(matches!(load_state(br#"{"format":"other","version":1,"params":{},"doc":{}}"#), Err(StateError::Foreign)));
        assert!(matches!(load_state(br#"{"format":"dsds.scratch","version":1,"params":{},"doc":{}}"#), Err(StateError::Foreign)));
        assert!(matches!(
            load_state(br#"{"format":"dsds.repeater","version":99,"params":{},"doc":{}}"#),
            Err(StateError::TooNew(99))
        ));
        // Missing fields fall back to defaults; out-of-range values are repaired.
        let (_, doc) = load_state(br#"{"format":"dsds.repeater","version":1,"params":{},"doc":{}}"#).unwrap();
        assert_eq!(doc, Document::default());
        let (_, doc) = load_state(
            br#"{"format":"dsds.repeater","version":1,"params":{},"doc":{"mod_base":200,"tone_base":255,"rates":["1/4","1/7"]}}"#,
        )
        .unwrap();
        assert_eq!(doc.layout.mod_base, 127);
        assert_eq!(doc.layout.tone_base, NO_TONES);
        assert_eq!(doc.layout.rates[0], 6, "1/4");
        assert_eq!(doc.layout.rates[1..], Layout::default().rates[1..], "unknown and missing lengths keep their defaults");
    }

    #[test]
    fn key_names_follow_the_zones() {
        let mut doc = Document::default();
        let names = doc.key_names();
        assert_eq!(names.len(), MODIFIERS.len() + RATE_KEYS);
        assert_eq!(names[0], (24, "Reverse".to_owned()));
        assert_eq!(names[5], (29, "Brake".to_owned()));
        assert_eq!(names[6], (36, "1/1".to_owned()));
        assert_eq!(names[11], (41, "1/8".to_owned()));
        assert_eq!(names[17], (47, "1/64".to_owned()));
        // Overlapping zones: modifiers win over rates; keys past 127 do not exist.
        doc.layout.mod_base = 40;
        let names = doc.key_names();
        assert_eq!(names.iter().find(|(k, _)| *k == 40).unwrap().1, "Reverse");
        assert_eq!(names.iter().find(|(k, _)| *k == 46).unwrap().1, "1/32T");
        assert_eq!(names.len(), 4 + 6 + 2);
        doc.layout.rate_base = 120;
        assert_eq!(doc.key_names().iter().filter(|(k, _)| *k >= 120).count(), 8);
        assert!(doc.key_names().windows(2).all(|w| w[0].0 < w[1].0));
    }
}
