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
fn a_line_says_what_it_emptied_behind_its_marks_and_how_to_keep_it() {
    let mut bench = Bench::small();
    let whole = "line Bass step=1  D-3 F-3 A-3 C-4";
    let (answer, _) = bench.change("pattern_write", json!({"pattern": "Long", "rows": 32, "text": whole}));
    assert!(!answer.contains("Emptied"), "a new pattern had nothing: {answer}");
    let once = |to: &str| json!({"pattern": "Copy", "from": "Long", "text": format!("line Bass step=1 at=04 {to} once  E-3 E-3")});
    let (answer, song) = bench.change("pattern_write", once(""));
    assert_eq!(song.patterns.last().unwrap().note_count(), 6, "documented: up to the pattern's end");
    assert!(answer.contains(" Emptied 26 cells: Bass 06-1F. A line says all of its column from at= on"), "{answer}");
    let (answer, song) = bench.change("pattern_write", once("to=06"));
    assert!(!answer.contains("Emptied"), "{answer}");
    assert_eq!(song.patterns.last().unwrap().note_count(), 32);
    // Rows of a grid touch nothing else.
    let (answer, song) = bench.change("pattern_write", json!({"pattern": "Copy", "text": "row: Bass\n0E: D-3"}));
    assert!(!answer.contains("Emptied") && song.patterns.last().unwrap().note_count() == 32, "{answer}");
    // A line from the top is a new line, and says only what went.
    let (answer, _) = bench.change("pattern_write", json!({"pattern": "Copy", "text": "line Bass step=4  D-3"}));
    assert!(answer.contains(" Emptied 24 cells: Bass 01-1F.") && !answer.contains("A line says"), "{answer}");
}

#[test]
fn replacing_empties_the_named_columns_only() {
    let mut bench = Bench::small();
    let (_, song) = bench.change("pattern_write", json!({"pattern": "Beat", "mode": "replace", "text": "row: Drums\n02: C-3"}));
    let old = 2 + 4;
    assert_eq!(song.patterns[0].note_count(), 1 + old, "the snare and the bass stay");
}

#[test]
fn a_pattern_can_begin_as_a_copy_and_the_head_of_a_text_counts() {
    let mut bench = Bench::small();
    let (answer, song) = bench.change("pattern_write", json!({"pattern": "Beat 2", "from": "beat", "text": "row: Drums:2\n0E: D-3"}));
    assert_eq!((song.patterns[2].rows, song.patterns[2].note_count()), (16, song.patterns[0].note_count() + 1));
    assert!(answer.contains("Made pattern \"Beat 2\" from Beat: 1 cell in Drums:2."), "{answer}");
    let (_, song) = bench.change("pattern_write", json!({"pattern": "Half", "text": "pattern Half rows=8 lpb=2 ; as it was read\nhits Drums C-3 X...\nend"}));
    assert_eq!((song.patterns[3].rows, song.patterns[3].lpb, song.patterns[3].note_count()), (8, 2, 2));
    assert!(bench.refused("pattern_write", json!({"pattern": "X", "from": "Baet", "text": "row: Bass"})).contains("Did you mean Beat"));
    assert!(bench.refused("pattern_write", json!({"pattern": "X", "text": "pattern X rows=many\nrow: Bass"})).starts_with("Line 1:"));
}

#[test]
fn a_frame_of_bars_around_the_cells_does_no_harm() {
    let mut bench = Bench::small();
    let text = "| row | Drums | Bass |\n| 00 | C-3 | |\n04: | D-3\n08 | | F-3 |\n0C: | E-3 | G-3 |";
    let (_, song) = bench.change("pattern_write", json!({"pattern": "P", "rows": 16, "text": text}));
    let column = |track: usize| {
        let Column::Notes(notes) = &song.patterns[2].tracks[track].columns[0] else { panic!("notes") };
        notes.cells.iter().enumerate().filter(|(_, cell)| !cell.is_empty()).map(|(row, cell)| format!("{row:X}:{}", cell.note)).collect::<Vec<_>>().join(" ")
    };
    assert_eq!((column(0), column(1)), ("0:C-3 C:E-3".to_owned(), "4:D-3 8:F-3 C:G-3".to_owned()));
}
