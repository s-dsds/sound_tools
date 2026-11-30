//! Everything the user edits that is not an automatable parameter, and how it is saved.

use plugin_kit::Params;
use scratch_engine::{factory_moves, MoveDef, Program, MAX_CUES};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Most moves a project can hold; the move key zone is this wide.
pub const MAX_MOVES: usize = 48;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cue {
    pub seconds: f64,
    #[serde(default)]
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Lowest key of the cue zone.
    pub cue_base: u8,
    /// Lowest key of the move zone.
    pub move_base: u8,
    /// Audio covered by a full throw of the hand control, in milliseconds.
    pub hand_range_ms: f32,
    /// Audio covered by a full throw of the Position control, in milliseconds.
    pub position_range_ms: f32,
    /// MIDI CC that pushes the record, if any.
    pub hand_cc: Option<u8>,
    /// The pitch wheel pushes the record.
    pub bend_hand: bool,
    /// The motor keeps running while the host transport is stopped.
    pub motor_when_stopped: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            cue_base: 36,
            move_base: 60,
            hand_range_ms: 500.0,
            position_range_ms: 1000.0,
            hand_cc: Some(1),
            bend_hand: true,
            motor_when_stopped: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Document {
    pub sample_path: Option<PathBuf>,
    pub cues: Vec<Cue>,
    pub moves: Vec<MoveDef>,
    pub settings: Settings,
}

impl Default for Document {
    fn default() -> Self {
        Self {
            sample_path: None,
            cues: vec![Cue { seconds: 0.0, name: String::new() }],
            moves: factory_moves(),
            settings: Settings::default(),
        }
    }
}

impl Document {
    /// Repairs anything out of range. Call after loading and after edits.
    pub fn sanitize(&mut self) {
        self.cues.retain(|c| c.seconds.is_finite());
        for c in &mut self.cues {
            c.seconds = c.seconds.max(0.0);
        }
        self.cues.truncate(MAX_CUES);
        if self.cues.is_empty() {
            self.cues.push(Cue { seconds: 0.0, name: String::new() });
        }
        self.moves.truncate(MAX_MOVES);
        for m in &mut self.moves {
            m.sanitize();
        }
        let s = &mut self.settings;
        let fix = |v: f32, lo: f32, hi: f32, default: f32| if v.is_finite() { v.clamp(lo, hi) } else { default };
        s.hand_range_ms = fix(s.hand_range_ms, 10.0, 10_000.0, 500.0);
        s.position_range_ms = fix(s.position_range_ms, 10.0, 60_000.0, 1000.0);
        s.cue_base = s.cue_base.min(127);
        s.move_base = s.move_base.min(127);
        s.hand_cc = s.hand_cc.filter(|&cc| cc < 120);
    }

    /// Removes every cue at or past `seconds` (the end of a newly loaded sample, where the waveform
    /// cannot reach them) and returns where the cue at index `current` ended up: shifted down past
    /// the removed ones, or 0 if it was removed itself. Call `sanitize` afterwards; it puts back a
    /// cue at 0 if none are left.
    pub fn drop_cues_beyond(&mut self, seconds: f64, current: usize) -> usize {
        let survivors = self.cues.iter().take(current).filter(|c| c.seconds < seconds).count();
        let kept = self.cues.get(current).is_some_and(|c| c.seconds < seconds);
        self.cues.retain(|c| c.seconds < seconds);
        if kept {
            survivors
        } else {
            0
        }
    }

    /// What each key does, for hosts that label their piano roll: `(key, name)` in key order.
    /// Where the two zones overlap the move is listed, as it is the one that plays.
    pub fn key_names(&self) -> Vec<(u8, String)> {
        let key = |base: u8, i: usize| u8::try_from(usize::from(base) + i).ok().filter(|k| *k < 128);
        // A move the user left unnamed still gets a label, so the key does not look unused.
        let move_name = |i: usize, m: &MoveDef| if m.name.trim().is_empty() { format!("Move {}", i + 1) } else { m.name.clone() };
        let mut names: Vec<(u8, String)> =
            self.moves.iter().enumerate().filter_map(|(i, m)| Some((key(self.settings.move_base, i)?, move_name(i, m)))).collect();
        for (i, cue) in self.cues.iter().enumerate() {
            let Some(k) = key(self.settings.cue_base, i) else { continue };
            if names.iter().all(|(taken, _)| *taken != k) {
                let name = if cue.name.is_empty() { format!("Cue {}", i + 1) } else { format!("Cue {}: {}", i + 1, cue.name) };
                names.push((k, name));
            }
        }
        names.sort_by_key(|(k, _)| *k);
        names
    }

    /// What the audio thread plays from.
    pub fn compile(&self) -> Program {
        Program {
            cues: self.cues.iter().map(|c| c.seconds).collect(),
            moves: self.moves.iter().map(MoveDef::compile).collect(),
            cue_base: self.settings.cue_base,
            move_base: self.settings.move_base,
            hand_range: self.settings.hand_range_ms / 1000.0,
            nudge_range: self.settings.position_range_ms / 1000.0,
            hand_cc: self.settings.hand_cc,
            bend_hand: self.settings.bend_hand,
        }
    }
}

const FORMAT: &str = "dsds.scratch";
const VERSION: u32 = 1;

/// The saved form of a plugin instance.
#[derive(Serialize, Deserialize)]
struct StateFile {
    format: String,
    version: u32,
    /// Parameter values by key, so parameters can be added or reordered later.
    params: BTreeMap<String, f64>,
    doc: Document,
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
        doc: doc.clone(),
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
    let mut doc = file.doc;
    doc.sanitize();
    Ok((file.params, doc))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::{DEFS, SPEED};

    #[test]
    fn state_round_trips() {
        let params = Params::new(&DEFS);
        params.set(SPEED, 2.0);
        let mut doc = Document::default();
        doc.sample_path = Some("/music/break.flac".into());
        doc.cues.push(Cue { seconds: 12.5, name: "ahh".into() });
        doc.moves[0].stroke_ms = 321.0;
        let bytes = save_state(&params, &doc);
        let (values, loaded) = load_state(&bytes).unwrap();
        assert_eq!(loaded, doc);
        assert_eq!(values["speed"], 2.0);
        assert_eq!(values.len(), DEFS.len());
    }

    #[test]
    fn rejects_foreign_and_newer_states_and_repairs_bad_ones() {
        assert!(matches!(load_state(b"not json"), Err(StateError::Corrupt(_))));
        assert!(matches!(load_state(br#"{"format":"other","version":1,"params":{},"doc":{}}"#), Err(StateError::Foreign)));
        assert!(matches!(
            load_state(br#"{"format":"dsds.scratch","version":99,"params":{},"doc":{}}"#),
            Err(StateError::TooNew(99))
        ));
        // Missing fields fall back to defaults; out-of-range values are repaired.
        let (_, doc) = load_state(
            br#"{"format":"dsds.scratch","version":1,"params":{},"doc":{"cues":[{"seconds":-4}],"settings":{"hand_range_ms":0}}}"#,
        )
        .unwrap();
        assert_eq!(doc.cues[0].seconds, 0.0);
        assert_eq!(doc.settings.hand_range_ms, 10.0);
        assert_eq!(doc.moves.len(), factory_moves().len());
    }

    fn cues_at(times: &[f64]) -> Document {
        Document { cues: times.iter().map(|&seconds| Cue { seconds, name: String::new() }).collect(), ..Document::default() }
    }

    fn times(doc: &Document) -> Vec<f64> {
        doc.cues.iter().map(|c| c.seconds).collect()
    }

    #[test]
    fn drop_cues_beyond_keeps_the_current_cue_when_it_survives() {
        let mut doc = cues_at(&[0.0, 9.0, 1.0, 2.0, 7.0]);
        assert_eq!(doc.drop_cues_beyond(5.0, 3), 2);
        assert_eq!(times(&doc), vec![0.0, 1.0, 2.0]);
        // A cue exactly at the end is out of reach too.
        let mut doc = cues_at(&[0.0, 5.0, 1.0]);
        assert_eq!(doc.drop_cues_beyond(5.0, 2), 1);
        assert_eq!(times(&doc), vec![0.0, 1.0]);
    }

    #[test]
    fn drop_cues_beyond_resets_the_current_cue_when_it_is_removed() {
        let mut doc = cues_at(&[0.0, 1.0, 8.0]);
        assert_eq!(doc.drop_cues_beyond(5.0, 2), 0);
        assert_eq!(times(&doc), vec![0.0, 1.0]);
        let mut doc = cues_at(&[0.0, 1.0]);
        assert_eq!(doc.drop_cues_beyond(5.0, 7), 0);
    }

    #[test]
    fn dropping_every_cue_leaves_one_at_the_start() {
        let mut doc = cues_at(&[6.0, 7.0]);
        assert_eq!(doc.drop_cues_beyond(5.0, 1), 0);
        assert!(doc.cues.is_empty());
        doc.sanitize();
        assert_eq!(times(&doc), vec![0.0]);
    }

    #[test]
    fn dropping_nothing_changes_nothing() {
        let mut doc = cues_at(&[0.0, 1.0, 4.9]);
        let before = doc.clone();
        assert_eq!(doc.drop_cues_beyond(5.0, 2), 2);
        assert_eq!(doc, before);
    }

    #[test]
    fn key_names_follow_the_zones() {
        let mut doc = cues_at(&[0.0, 3.0]);
        doc.cues[1].name = "ahh".into();
        let names = doc.key_names();
        assert_eq!(names.len(), 2 + doc.moves.len());
        assert_eq!(names[0], (36, "Cue 1".to_owned()));
        assert_eq!(names[1], (37, "Cue 2: ahh".to_owned()));
        assert_eq!(names[2], (60, doc.moves[0].name.clone()));
        doc.moves[1].name = "  ".into();
        assert_eq!(doc.key_names()[3], (61, "Move 2".to_owned()));
        // Overlapping zones: the move wins, as in the engine. Keys past 127 do not exist.
        doc.settings.cue_base = 61;
        doc.settings.move_base = 60;
        assert!(doc.key_names().iter().all(|(_, n)| !n.starts_with("Cue")));
        doc.settings.move_base = 125;
        let names = doc.key_names();
        assert_eq!(names.iter().filter(|(k, _)| *k >= 125).count(), 3);
        assert!(names.windows(2).all(|w| w[0].0 < w[1].0));
    }

    #[test]
    fn compile_matches_the_document() {
        let mut doc = Document::default();
        doc.cues.push(Cue { seconds: 3.0, name: String::new() });
        doc.settings.hand_range_ms = 250.0;
        let program = doc.compile();
        assert_eq!(program.cues, vec![0.0, 3.0]);
        assert_eq!(program.moves.len(), doc.moves.len());
        assert_eq!(program.hand_range, 0.25);
    }
}
