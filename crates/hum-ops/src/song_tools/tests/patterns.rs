//! pattern_read and pattern_write.

use super::Bench;
use hum_song::Column;
use serde_json::json;

#[test]
fn writing_makes_the_pattern_and_answers_with_what_is_in_it() {
    let mut bench = Bench::small();
    let text = "hits Drums C-3 X...\nrow: Bass | Bass.Tone\n00: D-3 | 0.2~\n08: F-3 | 0.8";
    let (answer, song) = bench.change("pattern_write", json!({"pattern": "New one", "rows": 32, "text": text}));
    let pattern = song.patterns.last().unwrap();
    assert_eq!((pattern.name.as_str(), pattern.rows, pattern.tracks.len(), pattern.note_count()), ("New one", 32, 2, 10));
    assert!(answer.contains("Made pattern \"New one\": 12 cells in Drums, Bass and Bass.Tone."), "{answer}");
    assert!(answer.contains("Warning: pattern \"New one\" is not in the sequence"), "{answer}");
    assert!(answer.contains("\npattern \"New one\" rows=32 ; 8 beats, not in the sequence\nrow: Drums"), "{answer}");
}

#[test]
fn what_is_read_can_be_written_back_as_it_is() {
    let mut bench = Bench::full();
    let before = bench.ws.song().clone();
    for name in ["Beat", "rest", "Beat#2", "Nothing yet"] {
        let text = bench.call("pattern_read", json!({"pattern": name}));
        for mode in ["merge", "replace"] {
            let answer = bench.call("pattern_write", json!({"pattern": name, "text": text, "mode": mode}));
            assert_eq!(*bench.ws.song(), before, "{text}\n{answer}");
            assert!(answer.contains("Nothing changed"), "{answer}");
        }
    }
}

#[test]
fn a_part_of_a_pattern_can_be_read() {
    let mut bench = Bench::small();
    let text = bench.call("pattern_read", json!({"pattern": "beat", "rows": "04-07", "columns": ["Drums:2", "Bass"]}));
    assert!(text.contains("row: Drums:2") && text.contains("04:  D-3 .. 7F | F-3") && !text.contains("00:") && !text.contains("08:"), "{text}");
    let text = bench.call("pattern_read", json!({"pattern": "Beat", "columns": "Bass", "every_row": true}));
    assert_eq!(text.lines().count(), 2 + 16, "{text}");
    let error = bench.refused("pattern_read", json!({"pattern": "Beat", "columns": ["Bas"]}));
    assert!(error.contains("Did you mean Bass"), "{error}");
    assert!(bench.refused("pattern_read", json!({"pattern": "Baet"})).contains("Did you mean Beat"));
}

#[test]
fn an_existing_pattern_can_get_another_length_and_other_rows_in_a_beat() {
    let mut bench = Bench::small();
    let (_, song) = bench.change("pattern_write", json!({"pattern": "Beat", "rows": 24, "lpb": 8, "text": "row: Drums\n17: E-3"}));
    let pattern = &song.patterns[0];
    assert_eq!((pattern.rows, pattern.lpb), (24, 8));
    let Column::Notes(notes) = &pattern.tracks[0].columns[0] else { panic!("notes") };
    assert!(!notes.cells[0].is_empty() && !notes.cells[0x17].is_empty());
    let error = bench.refused("pattern_write", json!({"pattern": "Beat", "text": "row: Drums\n20: E-3"}));
    assert!(error.contains("Line 2") && error.contains("24 rows, 00 to 17"), "{error}");
}

#[test]
fn replacing_empties_the_named_columns_only() {
    let mut bench = Bench::small();
    let (_, song) = bench.change("pattern_write", json!({"pattern": "Beat", "mode": "replace", "text": "row: Drums\n02: C-3"}));
    let old = 2 + 4;
    assert_eq!(song.patterns[0].note_count(), 1 + old, "the snare and the bass stay");
}
