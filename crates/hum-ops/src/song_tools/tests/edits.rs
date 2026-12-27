//! pattern_edit and pattern_manage.

use super::Bench;
use hum_song::{Column, NoteCell, Pattern};
use serde_json::json;

/// The notes of a column as `row:note:volume:delay`.
fn notes(pattern: &Pattern, track: usize, column: usize) -> String {
    let Column::Notes(notes) = &pattern.tracks[track].columns[column] else { panic!("notes") };
    let word = |(row, cell): (usize, &NoteCell)| {
        let volume = cell.volume.map_or(String::new(), |volume| format!("{volume:02X}"));
        let delay = if cell.delay == 0 { String::new() } else { format!("+{:02X}", cell.delay) };
        format!("{row:02X}:{}{volume}{delay}", cell.note)
    };
    notes.cells.iter().enumerate().filter(|(_, cell)| !cell.is_empty()).map(word).collect::<Vec<_>>().join(" ")
}

/// A pattern with two notes and a value, and what an edit makes of it.
fn edited(arguments: serde_json::Value) -> (String, String) {
    let mut bench = Bench::small();
    bench.call("pattern_write", json!({"pattern": "P", "rows": 16, "text": "row: Bass | Bass:2 | Bass.Tone\n00: D-3 .. 40 | G-3 | 20\n01: | | 40\n04: F-3 | |\n05: === | |"}));
    let mut all = json!({"pattern": "P"});
    all.as_object_mut().unwrap().extend(arguments.as_object().unwrap().clone());
    let (answer, song) = bench.change("pattern_edit", all);
    let pattern = song.patterns.last().unwrap();
    assert!(answer.contains("\npattern P rows="), "{answer}");
    (notes(pattern, 0, 0), notes(pattern, 0, 1))
}

#[test]
fn notes_are_transposed_and_volumes_scaled() {
    assert_eq!(edited(json!({"op": "transpose", "amount": "+12"})), ("00:D-440 04:F-4 05:===".into(), "00:G-4".into()));
    assert_eq!(edited(json!({"op": "transpose", "amount": -2, "columns": ["Bass:2"]})), ("00:D-340 04:F-3 05:===".into(), "00:F-3".into()));
    assert_eq!(edited(json!({"op": "volume", "amount": "50%"})).0, "00:D-320 04:F-340 05:===");
    assert_eq!(edited(json!({"op": "ramp", "amount": "20-7F", "rows": "00-04"})).0, "00:D-320 04:F-37F 05:===");
}

#[test]
fn rows_are_moved_turned_stretched_and_repeated() {
    assert_eq!(edited(json!({"op": "shift", "amount": 2})).0, "02:D-340 06:F-3 07:===");
    assert_eq!(edited(json!({"op": "shift", "amount": -1})).0, "03:F-3 04:=== 0F:D-340");
    assert_eq!(edited(json!({"op": "reverse"})).0, "0A:=== 0B:F-3 0F:D-340");
    assert_eq!(edited(json!({"op": "stretch", "amount": 2})).0, "00:D-340 08:F-3 0A:===");
    assert_eq!(edited(json!({"op": "stretch", "amount": 0.5})).0, "00:D-340 02:F-3");
    assert_eq!(edited(json!({"op": "repeat", "rows": "00-07"})).0, "00:D-340 04:F-3 05:=== 08:D-340 0C:F-3 0D:===");
    assert_eq!(edited(json!({"op": "clear", "rows": "04-0F"})).0, "00:D-340");
}

#[test]
fn stretching_a_whole_pattern_changes_its_length_with_it() {
    let mut bench = Bench::small();
    let (_, song) = bench.change("pattern_edit", json!({"pattern": "Beat", "op": "stretch", "amount": 2}));
    assert_eq!((song.patterns[0].rows, song.patterns[0].note_count()), (32, 10));
    let (_, song) = bench.change("pattern_edit", json!({"pattern": "Beat", "op": "stretch", "amount": 0.5}));
    assert_eq!((song.patterns[0].rows, song.patterns[0].note_count()), (16, 10));
}

#[test]
fn chance_is_the_same_for_the_same_seed_and_stays_within_its_bounds() {
    let one = edited(json!({"op": "humanize", "amount": 20, "delay": 30}));
    assert_eq!(one, edited(json!({"op": "humanize", "amount": 20, "delay": 30})));
    assert_ne!(one, edited(json!({"op": "humanize", "amount": 20, "delay": 30, "seed": 2})));
    let mut bench = Bench::small();
    let (_, song) = bench.change("pattern_edit", json!({"pattern": "Beat", "op": "humanize", "amount": 20, "delay": 30}));
    let Column::Notes(notes) = &song.patterns[0].tracks[0].columns[0] else { panic!("notes") };
    for cell in notes.cells.iter().filter(|cell| !cell.is_empty()) {
        assert!((0x65..=0x7F).contains(&cell.volume.unwrap()) && cell.delay <= 30, "{cell:?}");
    }
}

#[test]
fn swing_makes_the_off_beat_steps_late() {
    let mut bench = Bench::small();
    bench.call("pattern_write", json!({"pattern": "P", "rows": 8, "text": "hits Drums C-3 XX"}));
    let (_, song) = bench.change("pattern_edit", json!({"pattern": "P", "op": "swing", "amount": "60%"}));
    assert_eq!(notes(song.patterns.last().unwrap(), 0, 0).split(' ').take(4).collect::<Vec<_>>(), ["00:C-37F", "01:C-37F+33", "02:C-37F", "03:C-37F+33"]);
    let (_, song) = bench.change("pattern_edit", json!({"pattern": "P", "op": "swing", "amount": 60, "step": 2}));
    assert!(notes(song.patterns.last().unwrap(), 0, 0).contains("02:C-37F+66"));
    assert!(bench.refused("pattern_edit", json!({"pattern": "P", "op": "swing", "amount": 80, "step": 2})).contains("more than a row"));
}

#[test]
fn rows_are_copied_into_the_columns_of_the_same_names() {
    let mut bench = Bench::small();
    let (answer, song) = bench.change("pattern_edit", json!({"pattern": "Beat", "op": "copy", "columns": ["Bass"], "rows": "04-07", "to_pattern": "Fill", "to_row": "0C"}));
    let fill = &song.patterns[1];
    assert_eq!((fill.tracks.len(), notes(fill, 1, 0)), (2, "0C:F-3".into()), "{answer}");
    let (_, song) = bench.change("pattern_edit", json!({"pattern": "Beat", "op": "copy", "columns": "Drums:2", "rows": "00-07", "to_row": "01"}));
    assert_eq!(notes(&song.patterns[0], 0, 1), "05:D-37F 0C:D-37F");
    assert!(bench.refused("pattern_edit", json!({"pattern": "Beat", "op": "copy"})).contains("to_pattern or to_row"));
}

#[test]
fn an_instrument_can_take_the_place_of_another() {
    let mut bench = Bench::small();
    let (_, song) = bench.change("pattern_edit", json!({"pattern": "Beat", "op": "swap_instrument", "from": "01", "to": "02"}));
    assert_eq!(song.patterns[0].tracks[0].instrument, 2);
    let (_, song) = bench.change("pattern_edit", json!({"pattern": "Beat", "op": "swap_instrument", "from": "02", "to": "01", "rows": "00-03"}));
    let Column::Notes(notes) = &song.patterns[0].tracks[0].columns[0] else { panic!("notes") };
    assert_eq!((notes.cells[0].instrument, notes.cells[4].instrument), (1, 0), "only in the rows that were named");
}

#[test]
fn an_edit_that_cannot_be_is_refused_and_leaves_the_pattern() {
    let mut bench = Bench::small();
    for (arguments, wanted) in [
        (json!({"op": "transpose"}), "needs an amount"),
        (json!({"op": "transpose", "amount": 90}), "leave the keyboard"),
        (json!({"op": "volume", "amount": "loud"}), "from 0 to 1000"),
        (json!({"op": "ramp", "amount": "0"}), "20-7F"),
        (json!({"op": "sing"}), "one of: transpose"),
        (json!({"op": "clear", "columns": ["Hats"]}), "Hats"),
        (json!({"op": "clear", "rows": "00-20"}), "00 to 0F"),
        (json!({"op": "swap_instrument"}), "from is missing"),
    ] {
        let mut all = json!({"pattern": "Beat"});
        all.as_object_mut().unwrap().extend(arguments.as_object().unwrap().clone());
        let error = bench.refused("pattern_edit", all);
        assert!(error.contains(wanted), "{arguments}: {error}");
    }
}

#[test]
fn patterns_are_copied_renamed_resized_and_removed() {
    let mut bench = Bench::small();
    let (answer, song) = bench.change("pattern_manage", json!({"action": "copy", "pattern": "Beat", "new_name": "Beat 2"}));
    assert_eq!((song.patterns[1].name.as_str(), &song.patterns[1].tracks), ("Beat 2", &song.patterns[0].tracks));
    assert!(answer.contains("Copied Beat to \"Beat 2\".") && answer.contains("Warning: pattern \"Beat 2\" is not in the sequence"), "{answer}");
    let keys = |song: &hum_song::Song, name: &str| -> Vec<u8> {
        let pattern = song.patterns.iter().find(|pattern| pattern.name == name).unwrap();
        let cells = pattern.tracks.iter().flat_map(|track| &track.columns).filter_map(|column| if let Column::Notes(notes) = column { Some(&notes.cells) } else { None });
        cells.flatten().filter_map(|cell| if let hum_song::Note::Key(key) = cell.note { Some(key) } else { None }).collect()
    };
    let (answer, higher) = bench.change("pattern_manage", json!({"action": "copy", "pattern": "Beat", "new_name": "Up", "transpose": "+2"}));
    assert!(answer.contains("Copied Beat to Up, +2 semitones."), "{answer}");
    assert_eq!(keys(&higher, "Up"), keys(&higher, "Beat").iter().map(|key| key + 2).collect::<Vec<_>>());
    bench.ws.undo();
    let (_, higher) = bench.change("pattern_manage", json!({"action": "copy", "pattern": "Beat", "new_name": "Up", "transpose": 2, "columns": ["Bass"]}));
    let moved = keys(&higher, "Up").iter().zip(keys(&higher, "Beat")).filter(|(up, old)| **up == old + 2).count();
    assert!(moved > 0 && moved < keys(&higher, "Beat").len(), "the drums stay");
    bench.ws.undo();
    assert!(bench.refused("pattern_manage", json!({"action": "copy", "pattern": "Beat", "transpose": 120})).contains("leave the range"));
    assert!(bench.refused("pattern_manage", json!({"action": "rename", "pattern": "Beat", "new_name": "B", "transpose": 2})).contains("pattern_edit"));
    let (_, song) = bench.change("pattern_manage", json!({"action": "rename", "pattern": "beat 2", "new_name": "Other"}));
    assert_eq!(song.patterns[1].name, "Other");
    let (answer, song) = bench.change("pattern_manage", json!({"action": "resize", "pattern": "Fill", "rows": 32, "repeat": true}));
    assert_eq!((song.patterns[2].rows, song.patterns[2].note_count()), (32, 16));
    assert!(answer.contains("Warning: 1 clip in the sequence still last 4 beats"), "{answer}");
    let (answer, song) = bench.change("pattern_manage", json!({"action": "remove", "pattern": "Fill"}));
    assert_eq!((song.patterns.len(), song.lanes[0].clips.len()), (2, 1));
    assert!(answer.contains("Removed Fill and 1 clip that played it."), "{answer}");
    assert!(bench.refused("pattern_manage", json!({"action": "rename", "pattern": "Other", "new_name": "beat"})).contains("already"));
    assert!(bench.refused("pattern_manage", json!({"action": "resize", "pattern": "Other"})).contains("rows=128"));
}

#[test]
fn columns_are_removed_and_tracks_muted() {
    let mut bench = Bench::small();
    let (_, song) = bench.change("pattern_manage", json!({"action": "remove_columns", "pattern": "Beat", "columns": ["Drums:2", "Bass"]}));
    assert_eq!((song.patterns[0].tracks.len(), song.patterns[0].tracks[0].columns.len()), (1, 1));
    let (answer, song) = bench.change("pattern_manage", json!({"action": "mute", "pattern": "Beat", "columns": "Drums"}));
    assert!(song.patterns[0].tracks[0].muted && answer.contains("Muted Drums in Beat."), "{answer}");
    let (_, song) = bench.change("pattern_manage", json!({"action": "unmute", "pattern": "Beat", "columns": "Drums"}));
    assert!(!song.patterns[0].tracks[0].muted);
    assert!(bench.refused("pattern_manage", json!({"action": "mute", "pattern": "Beat"})).contains("needs columns"));
}
