//! The texts of patterns, written and read.

use super::grid::{show, View};
use super::pattern::{lines, write, Mode, Written};
use super::samples::rich;
use super::value::tests::{song as worded, Words};
use super::value::Silent;
use hum_song::{Column, Note, NoteCell, ParamCell, ParamTarget, PatternId, Song, TextForm};

/// Drums, Bass and Room, and an empty pattern of 16 rows.
fn song() -> (Song, PatternId) {
    let mut b = hum_song::Builder::new("Test", 120.0);
    let drums = b.synth("Drums", &["Tone"]);
    let bass = b.synth("Bass", &["Cutoff", "Offset"]);
    b.effect("Room", &["Mix"]);
    b.instrument(drums);
    b.instrument(bass);
    let pattern = b.pattern("Beat", 16, &[], "");
    (b.song, pattern)
}

fn put(song: &mut Song, id: PatternId, text: &str, mode: Mode) -> Result<Written, String> {
    write(song, &mut Silent, id, &lines(text), mode)
}

fn text(song: &Song, id: PatternId) -> String {
    show(song, &mut Silent, song.pattern(id).unwrap(), &View::default())
}

fn notes(song: &Song, id: PatternId, track: usize, column: usize) -> Vec<(usize, NoteCell)> {
    match &song.pattern(id).unwrap().tracks[track].columns[column] {
        Column::Notes(notes) => notes.cells.iter().copied().enumerate().filter(|(_, cell)| !cell.is_empty()).collect(),
        Column::Param(_) => panic!("no notes"),
    }
}

fn values(song: &Song, id: PatternId, track: usize, column: usize) -> Vec<(usize, ParamCell)> {
    match &song.pattern(id).unwrap().tracks[track].columns[column] {
        Column::Param(param) => param.cells.iter().copied().enumerate().filter(|(_, cell)| *cell != ParamCell::default()).collect(),
        Column::Notes(_) => panic!("no values"),
    }
}

/// Rows of the notes in a column, as `row:note:volume`.
fn hits(song: &Song, id: PatternId, track: usize, column: usize) -> String {
    let word = |(row, cell): (usize, NoteCell)| format!("{row:02X}:{}:{}", cell.note, cell.volume.map_or("..".into(), |v| format!("{v:02X}")));
    notes(song, id, track, column).into_iter().map(word).collect::<Vec<_>>().join(" ")
}

#[test]
fn a_grid_makes_the_tracks_and_columns_that_its_head_names() {
    let (mut song, id) = song();
    let written = put(&mut song, id, "row: Drums | Drums:2 | Bass | Bass.Cutoff\n00: C-3 .. 7F | ... | D-3 | 0.5~\n04: ... | D-3 v40 O20 | === | FF", Mode::Merge).unwrap();
    assert_eq!(written.cells, 6);
    let wanted = "\
row: Drums (01) | Drums:2             | Bass (02) | Bass.Cutoff
00:  C-3 .. 7F  | ...                 | D-3       | 0.5~
04:  ...        | D-3 .. 40 .. .. O20 | ===       | =1";
    assert_eq!(text(&song, id), wanted);
}

#[test]
fn notes_are_heard_whether_they_come_before_or_after_the_values_of_their_machine() {
    for text in ["line Bass.Cutoff once 0.5\nrow: Bass\n00: D-3", "row: Bass.Cutoff | Bass\n00: 0.5 | D-3"] {
        let (mut song, id) = song();
        put(&mut song, id, text, Mode::Merge).unwrap();
        let track = &song.pattern(id).unwrap().tracks[0];
        assert_eq!((track.name.as_str(), track.instrument), ("Bass", 2), "{text}");
    }
}

#[test]
fn what_is_read_can_be_written_back_and_changes_nothing() {
    let song = rich();
    for pattern in &song.patterns {
        for full in [false, true] {
            let view = View { full, ..View::default() };
            let text = show(&song, &mut Silent, pattern, &view);
            for mode in [Mode::Merge, Mode::Replace] {
                let mut copy = song.clone();
                put(&mut copy, pattern.id, &text, mode).unwrap_or_else(|why| panic!("{why}\n{text}"));
                assert_eq!(copy.pattern(pattern.id), Some(&**pattern), "{mode:?}\n{text}");
            }
        }
    }
}

#[test]
fn a_pattern_made_anew_from_its_text_is_the_same() {
    let song = rich();
    for pattern in &song.patterns {
        let text = show(&song, &mut Silent, pattern, &View { all: true, ..View::default() });
        let mut copy = song.clone();
        let new = copy.add_pattern(&pattern.name, pattern.rows, &[]).unwrap();
        copy.pattern_mut(new).unwrap().lpb = pattern.lpb;
        put(&mut copy, new, &text, Mode::Replace).unwrap_or_else(|why| panic!("{why}\n{text}"));
        let mut made = copy.pattern(new).unwrap().clone();
        made.id = pattern.id;
        assert_eq!(made, **pattern, "{text}");
    }
}

#[test]
fn cells_that_are_left_empty_stay_when_merging_and_go_when_replacing() {
    let (mut song, id) = song();
    put(&mut song, id, "row: Drums | Bass\n00: C-3 | D-3\n08: C-3 v50 O20 | F-3", Mode::Merge).unwrap();
    put(&mut song, id, "row: Drums\n04: E-3\n08: ... v30", Mode::Merge).unwrap();
    assert_eq!(hits(&song, id, 0, 0), "00:C-3:.. 04:E-3:.. 08:C-3:30", "a cell without a note changes only its parts");
    assert_eq!(notes(&song, id, 0, 0)[2].1.fx[0].command, b'O');
    put(&mut song, id, "row: Drums\n08: ---\n00: D-3", Mode::Merge).unwrap();
    assert_eq!(hits(&song, id, 0, 0), "00:D-3:.. 04:E-3:..");
    put(&mut song, id, "row: Drums\n02: G-3", Mode::Replace).unwrap();
    assert_eq!(hits(&song, id, 0, 0), "02:G-3:..");
    assert_eq!(hits(&song, id, 1, 0), "00:D-3:.. 08:F-3:..", "columns that are not named are not touched");
}

#[test]
fn a_new_note_replaces_the_whole_cell() {
    let (mut song, id) = song();
    put(&mut song, id, "row: Drums\n00: C-3 v50 O20", Mode::Merge).unwrap();
    put(&mut song, id, "row: Drums\n00: D-3", Mode::Merge).unwrap();
    assert_eq!(notes(&song, id, 0, 0)[0].1, NoteCell { note: Note::Key(38), ..NoteCell::default() });
}

#[test]
fn rows_can_be_repeated_and_bars_that_come_again_are_shown_so() {
    let (mut song, id) = song();
    song.pattern_mut(id).unwrap().resize(64).unwrap();
    put(&mut song, id, "row: Drums\n10-1F = 00-0F\n20-3F = 00-1F\n00: C-3\n04: D-3", Mode::Merge).unwrap();
    assert_eq!(hits(&song, id, 0, 0).matches("D-3").count(), 4, "repeats come after the rows, whatever their order in the text");
    let text = text(&song, id);
    assert!(text.ends_with("04:  D-3\n10-3F = 00-0F"), "{text}");
    put(&mut song, id, "row: Drums\n34: E-3", Mode::Merge).unwrap();
    let text = self::text(&song, id);
    assert!(text.ends_with("10-2F = 00-0F\n30:  C-3\n34:  E-3"), "{text}");
}

#[test]
fn a_row_of_its_own_wins_over_the_repeat_it_stands_in() {
    let (mut song, id) = song();
    let written = put(&mut song, id, "row: Drums | Bass\n00: C-3 v60 | D-3\n04-0F = 00-03\n08: v20\n0C: E-3 | ---", Mode::Merge).unwrap();
    assert_eq!(hits(&song, id, 0, 0), "00:C-3:60 04:C-3:60 08:C-3:20 0C:E-3:..");
    assert_eq!(hits(&song, id, 1, 0), "00:D-3:.. 04:D-3:.. 08:D-3:..");
    assert_eq!(written.cells, 5 + 2 * 12);
    // A later repeat takes the differing row along.
    put(&mut song, id, "row: Drums\n00: C-3\n04-07 = 00-03\n08-0F = 00-07\n04: D-3", Mode::Replace).unwrap();
    assert_eq!(hits(&song, id, 0, 0), "00:C-3:.. 04:D-3:.. 08:C-3:.. 0C:D-3:..");
}

#[test]
fn hits_put_a_mark_on_every_step_and_start_again_until_the_end() {
    let (mut song, id) = song();
    put(&mut song, id, "hits Drums C-3 X.o.", Mode::Merge).unwrap();
    assert_eq!(hits(&song, id, 0, 0), "00:C-3:7F 02:C-3:27 04:C-3:7F 06:C-3:27 08:C-3:7F 0A:C-3:27 0C:C-3:7F 0E:C-3:27");
    put(&mut song, id, "lane Drums 2  D-3 01  step=2  .. x. | .5 .-", Mode::Merge).unwrap();
    assert_eq!(hits(&song, id, 0, 1), "04:D-3:5F 0A:D-3:40 0E:===:..");
    put(&mut song, id, "hits Drums:3 at=08 to=0C once F#3 vol=40 XX", Mode::Merge).unwrap();
    assert_eq!(hits(&song, id, 0, 2), "08:F#3:40 09:F#3:40");
}

#[test]
fn a_letter_can_be_given_a_meaning_for_the_marks() {
    let (mut song, id) = song();
    put(&mut song, id, "hits Drums K=C-3 S=D-3/60 R=D-3/50/Q82  K..S K..R", Mode::Merge).unwrap();
    assert_eq!(hits(&song, id, 0, 0), "00:C-3:7F 03:D-3:60 04:C-3:7F 07:D-3:50 08:C-3:7F 0B:D-3:60 0C:C-3:7F 0F:D-3:50");
    assert_eq!(notes(&song, id, 0, 0)[3].1.fx[0].to_string(), "Q82");
}

#[test]
fn a_line_says_all_of_its_rows_and_several_for_one_column_add_up() {
    let (mut song, id) = song();
    put(&mut song, id, "hits Drums C-3 X.......", Mode::Merge).unwrap();
    put(&mut song, id, "hits Drums C-3 ....X...\nhits Drums D-3 step=8 .X", Mode::Merge).unwrap();
    assert_eq!(hits(&song, id, 0, 0), "04:C-3:7F 08:D-3:7F 0C:C-3:7F");
}

#[test]
fn steps_between_rows_become_delays() {
    let (mut song, id) = song();
    put(&mut song, id, "hits Drums C-3 step=4/3 once XXX", Mode::Merge).unwrap();
    let cells = notes(&song, id, 0, 0);
    assert_eq!(cells.iter().map(|(row, cell)| (*row, cell.delay)).collect::<Vec<_>>(), [(0, 0), (1, 85), (2, 171)]);
    let error = put(&mut song, id, "hits Drums C-3 step=0.5 XX", Mode::Merge).unwrap_err();
    assert!(error.contains("same row"), "{error}");
}

#[test]
fn a_line_is_a_melody_with_lengths_volumes_and_note_offs() {
    let (mut song, id) = song();
    put(&mut song, id, "line Bass step=2 vol=60  D-3*3 F-3/40/G20 | === . A-3 .", Mode::Merge).unwrap();
    assert_eq!(hits(&song, id, 0, 0), "00:D-3:60 06:F-3:40 08:===:.. 0C:A-3:60");
    assert_eq!(notes(&song, id, 0, 0)[1].1.fx[0].to_string(), "G20");
    put(&mut song, id, "line Bass step=8 gate=2 D-3 E-3", Mode::Merge).unwrap();
    assert_eq!(hits(&song, id, 0, 0), "00:D-3:.. 02:===:.. 08:E-3:.. 0A:===:..");
}

#[test]
fn rests_before_the_first_note_of_a_line_are_not_part_of_the_name() {
    let (mut song, id) = song();
    put(&mut song, id, "line Bass . . G-3 . D-3 once", Mode::Merge).unwrap();
    let rows: Vec<_> = notes(&song, id, 0, 0).into_iter().map(|(row, _)| row).collect();
    assert_eq!(rows, [2, 4]);
}

#[test]
fn a_gate_releases_a_note_before_a_rest_and_never_the_note_that_follows() {
    let (mut song, id) = song();
    put(&mut song, id, "line Bass gate=1 once  D-3 . . . E-3 F-3 . .", Mode::Merge).unwrap();
    assert_eq!(hits(&song, id, 0, 0), "00:D-3:.. 01:===:.. 04:E-3:.. 05:F-3:.. 06:===:..");
    put(&mut song, id, "line Bass gate=2.5 once  D-3 E-3 . . . G-3 . === .", Mode::Replace).unwrap();
    assert_eq!(hits(&song, id, 0, 0), "00:D-3:.. 01:E-3:.. 03:===:.. 05:G-3:.. 07:===:..");
    assert_eq!(notes(&song, id, 0, 0)[2].1.delay, 128);
}

#[test]
fn a_word_is_repeated_by_a_number_behind_it() {
    let (mut song, id) = song();
    put(&mut song, id, "line Bass step=2 once  D-3 x3 | F-3*2 X2", Mode::Merge).unwrap();
    assert_eq!(hits(&song, id, 0, 0), "00:D-3:.. 02:D-3:.. 04:D-3:.. 06:F-3:.. 0A:F-3:..");
    assert!(put(&mut song, id, "line Bass x2 D-3", Mode::Merge).unwrap_err().contains("there is none"));
    assert!(put(&mut song, id, "line Bass D-3 x99999999999999999999", Mode::Merge).unwrap_err().contains("too many"));
}

#[test]
fn chords_take_columns_side_by_side_and_leave_no_voice_hanging() {
    let (mut song, id) = song();
    put(&mut song, id, "line Bass step=4  C-5+D#5+G-5/50 C-5+F-5 A-4 ===", Mode::Merge).unwrap();
    assert_eq!(hits(&song, id, 0, 0), "00:C-5:50 04:C-5:.. 08:A-4:.. 0C:===:..");
    assert_eq!(hits(&song, id, 0, 1), "00:D#5:50 04:F-5:.. 08:===:..");
    assert_eq!(hits(&song, id, 0, 2), "00:G-5:50 04:===:..");
}

/// Rows in which each column of a track has a note-off.
fn offs(song: &Song, id: PatternId, track: usize) -> Vec<Vec<usize>> {
    let columns = song.pattern(id).unwrap().tracks[track].columns.len();
    let of = |column| notes(song, id, track, column).into_iter().filter(|(_, cell)| cell.note == Note::Off).map(|(row, _)| row).collect();
    (0..columns).map(of).collect()
}

#[test]
fn a_plus_behind_a_note_off_releases_a_chord_that_an_earlier_line_began() {
    let (mut song, id) = song();
    let written = put(&mut song, id, "line Bass to=4 once C-5+E-5+G-5\nline Bass at=4 to=8 once ===+ . D-5 .", Mode::Merge).unwrap();
    assert_eq!(offs(&song, id, 0), [vec![4], vec![4], vec![4]]);
    assert_eq!(written.warnings, Vec::<String>::new());
    // Without it a line speaks for its own column.
    put(&mut song, id, "line Bass to=4 once C-5+E-5+G-5\nline Bass at=4 to=8 once === . D-5 .", Mode::Replace).unwrap();
    assert_eq!(offs(&song, id, 0)[0], [4]);
}

#[test]
fn a_plus_behind_a_note_off_reaches_columns_that_come_later_in_the_text() {
    let (mut song, id) = song();
    // The chord to be released is in the pattern before; here its columns are made by the second line.
    put(&mut song, id, "line Bass to=8 once . . ===+\nline Bass at=8 once C-5+E-5+G-5 . . ===", Mode::Merge).unwrap();
    assert_eq!(offs(&song, id, 0), [vec![2, 11], vec![2, 11], vec![2, 11]]);
    // What the text says itself in such a column stays.
    let (mut song, id) = self::song();
    put(&mut song, id, "line Bass to=8 once ===+\nline Bass:2 once F-5", Mode::Merge).unwrap();
    assert_eq!(hits(&song, id, 0, 1), "00:F-5:..");
}

#[test]
fn a_plus_works_behind_every_sign_that_ends_a_note_and_with_a_length() {
    let (mut song, id) = song();
    put(&mut song, id, "line Bass once C-5+E-5 . ^^^+*2 C-5+E-5 ~~~+ -+", Mode::Merge).unwrap();
    for column in 0..2 {
        let ends: Vec<_> = notes(&song, id, 0, column).into_iter().filter(|(_, cell)| !matches!(cell.note, Note::Key(_))).collect();
        assert_eq!(ends.iter().map(|(row, cell)| (*row, cell.note)).collect::<Vec<_>>(), [(2, Note::Cut), (5, Note::Fade), (6, Note::Off)]);
    }
}

#[test]
fn a_note_off_comes_later_than_its_row_when_lengths_are_parts_of_a_step() {
    let (mut song, id) = song();
    put(&mut song, id, "line Bass once C-5+E-5*1.5 ===*2.5 D-5 .*.25 ===", Mode::Merge).unwrap();
    let ends = |column| notes(&song, id, 0, column).into_iter().filter(|(_, cell)| cell.note == Note::Off).map(|(row, cell)| (row, cell.delay)).collect::<Vec<_>>();
    assert_eq!((ends(0), ends(1)), (vec![(1, 128), (5, 64)], vec![(1, 128)]));
}

#[test]
fn what_stands_behind_the_slash_of_a_note_off_is_told_to_be_left_out() {
    let (mut song, id) = song();
    let warnings = put(&mut song, id, "line Bass once C-5/60 ===/80 D-5 ===/80", Mode::Merge).unwrap().warnings;
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("\"===/80\" in line Bass") && warnings[0].contains("D-3*1.5 ===*.5"), "{warnings:?}");
    assert_eq!(put(&mut song, id, "line Bass once C-5/60*1.5 ===*.5", Mode::Merge).unwrap().warnings, Vec::<String>::new());
}

#[test]
fn a_line_that_begins_with_a_note_off_and_leaves_notes_of_the_chord_sounding_is_told_so() {
    let warnings = |text: &str| {
        let (mut song, id) = song();
        put(&mut song, id, text, Mode::Merge).unwrap().warnings
    };
    let told = warnings("line Bass once . . C-5+E-5+G-5 .\nline Bass at=4 to=8 once ===\nline Bass at=8 once F-5+A-5");
    assert_eq!(told.len(), 1, "{told:?}");
    for wanted in ["line Bass", "row 04", "Bass:2 E-5 to row 08", "Bass:3 G-5 to the end of the pattern", "===+"] {
        assert!(told[0].contains(wanted), "{wanted}: {told:?}");
    }
    for silent in [
        // All are released, by the line itself or by others.
        "line Bass once C-5+E-5+G-5 . . === ",
        "line Bass to=4 once C-5+E-5\nline Bass at=4 once ===+",
        "line Bass to=4 once C-5+E-5\nline Bass at=4 once ===\nline Bass:2 at=4 once ===",
        // A new chord takes the place of the old one.
        "line Bass to=4 once C-5+E-5\nline Bass at=4 once D-5+F-5 . ===",
        // Two voices with a line for each: the second is held on purpose.
        "line Bass to=4 once C-5 . . .\nline Bass:2 once E-5 . . . . . . . ===\nline Bass at=4 once === . D-5",
        // A long note in the second column that began before the first one did.
        "row: Bass | Bass:2\n00: | C-3\n02: E-5\nline Bass at=4 once ===",
        // Each cell of a grid speaks for one column.
        "row: Bass | Bass:2\n00: C-5 | E-5\n04: ===",
    ] {
        assert_eq!(warnings(silent), Vec::<String>::new(), "{silent}");
    }
}

#[test]
fn a_line_that_begins_with_fewer_notes_than_the_chord_before_it_is_told_so() {
    let warnings = |text: &str| {
        let (mut song, id) = song();
        put(&mut song, id, text, Mode::Merge).unwrap().warnings
    };
    let told = warnings("line Bass to=4 once C-5+E-5+G-5\nline Bass at=4 once D-5 . ===");
    assert_eq!(told.len(), 1, "{told:?}");
    for wanted in ["row 04 with fewer notes", "Bass:2 E-5 to the end", "Bass:3 G-5", "Put a ===+ before it"] {
        assert!(told[0].contains(wanted), "{wanted}: {told:?}");
    }
    for silent in ["line Bass to=4 once C-5+E-5 . ===\nline Bass at=4 once D-5", "line Bass to=4 once C-5\nline Bass at=4 once D-5+F-5"] {
        assert_eq!(warnings(silent), Vec::<String>::new(), "{silent}");
    }
}

#[test]
fn a_note_off_at_the_beginning_is_told_of_a_chord_that_another_pattern_leaves_open() {
    let (mut song, id) = song();
    put(&mut song, id, "line Bass once C-5+E-5+G-5", Mode::Merge).unwrap();
    let next = song.add_pattern("Next", 16, &[]).unwrap();
    let text = "line Bass to=8 once ===\nline Bass at=8 once C-5+E-5+G-5 . ===";
    let told = put(&mut song, next, text, Mode::Merge).unwrap().warnings;
    assert_eq!(told.len(), 1, "{told:?}");
    for wanted in ["row 00", "Beat", "Bass:2 and Bass:3", "===+"] {
        assert!(told[0].contains(wanted), "{wanted}: {told:?}");
    }
    assert_eq!(put(&mut song, next, &text.replacen("===", "===+", 1), Mode::Replace).unwrap().warnings, Vec::<String>::new());
    // In a pattern without those columns the sequencer ends the notes with their clip.
    let alone = song.add_pattern("Alone", 16, &[]).unwrap();
    assert_eq!(put(&mut song, alone, "line Bass once ===", Mode::Merge).unwrap().warnings, Vec::<String>::new());
    // Where every chord is ended there is nothing to say.
    put(&mut song, id, "line Bass once C-5+E-5+G-5 . ===", Mode::Merge).unwrap();
    assert_eq!(put(&mut song, next, text, Mode::Replace).unwrap().warnings, Vec::<String>::new());
}

#[test]
fn a_line_can_hold_values_and_a_value_is_hex_or_words() {
    let mut song = worded();
    let id = song.add_pattern("P", 16, &[]).unwrap();
    let write = |song: &mut Song, text: &str| write(song, &mut Words, id, &lines(text), Mode::Merge);
    write(&mut song, "line Synth.Mix step=4 20%~ 80~ . =50\nline Synth.Mode step=8 \"High Pass\" Band").unwrap();
    let mix = values(&song, id, 0, 0);
    assert_eq!(mix[0], (0, ParamCell { value: Some(13107), glide: true }));
    assert_eq!(mix[1], (4, ParamCell { value: Some(0x8080), glide: true }));
    assert_eq!(mix[2], (12, ParamCell { value: Some(32768), glide: false }));
    let text = show(&song, &mut Words, song.pattern(id).unwrap(), &View::default());
    assert!(text.contains("00:  20%~ ") && text.contains("04:  8080~") && text.contains("| High Pass"), "{text}");
    assert!(text.contains("; Synth.Mix: 00 = 0 %, 40 = 25 %, 80 = 50 %"), "a legend for the values in hex: {text}");
    let before = song.pattern(id).cloned();
    write(&mut song, &text).unwrap();
    assert_eq!(song.pattern(id).cloned(), before);
    let error = write(&mut song, "row: Synth.Cutoff\n00: 99 kHz").unwrap_err();
    assert!(error.contains("Line 2") && error.contains("20 Hz to 20.0 kHz"), "{error}");
}

#[test]
fn a_volume_in_the_place_of_the_instrument_is_caught() {
    let (mut song, id) = song();
    let error = put(&mut song, id, "row: Drums\n00: C-3 7F", Mode::Merge).unwrap_err();
    assert!(error.contains("instrument 7F") && error.contains("C-5 v7F") && error.contains("01 Drums"), "{error}");
}

#[test]
fn row_numbers_that_look_decimal_bring_a_warning() {
    let (mut song, id) = song();
    song.pattern_mut(id).unwrap().resize(64).unwrap();
    let warned = |song: &mut Song, rows: &[&str]| {
        let rows: Vec<_> = rows.iter().map(|row| format!("{row}: C-3")).collect();
        !put(song, id, &format!("row: Drums\n{}", rows.join("\n")), Mode::Replace).unwrap().warnings.is_empty()
    };
    assert!(warned(&mut song, &["00", "04", "08", "12", "16"]));
    assert!(warned(&mut song, &["08", "09", "10", "11"]));
    assert!(!warned(&mut song, &["00", "04", "08", "10", "14"]));
    assert!(!warned(&mut song, &["00", "04", "08", "0C", "10"]));
}

#[test]
fn a_command_that_does_nothing_and_a_track_that_nobody_plays_bring_warnings() {
    let (mut song, id) = song();
    let warnings = put(&mut song, id, "row: Drums | Perc (00)\n00: C-3 A06 | C-3\n01: C-3 O20", Mode::Merge).unwrap().warnings;
    assert!(warnings.iter().any(|w| w.contains("A06") && w.contains("Txx")), "{warnings:?}");
    assert!(warnings.iter().any(|w| w.contains("O20")), "{warnings:?}");
    assert!(warnings.iter().any(|w| w.contains("Perc") && w.contains("silent")), "{warnings:?}");
}

#[test]
fn mistakes_are_answered_with_the_line_and_what_to_do() {
    for (text, wanted) in [
        ("00: C-3", "no head yet"),
        ("row: Drms\n00: C-3", "Did you mean Drums"),
        ("row: Room\n00: C-3", "takes no notes"),
        ("row: Bass.Cut\n00: 80", "Did you mean Cutoff"),
        ("row: Drums\n10: C-3", "00 to 0F"),
        ("row: Drums\n00: C-3 | D-3", "head names 1 column"),
        ("row: Drums | Drums:1\n", "named twice"),
        ("row: Drums\n00: H-3", "Line 2: row 00"),
        ("row: Drums\n00: C-3 v99", "00 to 7F"),
        ("play Drums", "hits, line, slices, curve"),
        ("hits Drums X...", "no note"),
        ("hits Drums C-3 X..z", "\"z\" is not a mark"),
        ("hits Drums C-3 sped=2 X...", "step=2"),
        ("hits Drums C-3", "no marks"),
        ("line Bass", "no notes"),
        ("line Bass D-3*x", "D-3*4"),
        ("line Bass D-3+F-3 ===+===", "one === releases the whole chord"),
        ("row: Drums\n08-0F = 00-0F", "overlap"),
        ("slices", "slices Break step=2"),
        ("slices Bass 1 2 3", "is no sampler"),
        ("track Hats", "track Hats (03)"),
        ("curve Bass.Cutoff 20=1", "no row 20"),
    ] {
        let (mut song, id) = song();
        let error = put(&mut song, id, text, Mode::Merge).unwrap_err();
        assert!(error.contains(wanted) && error.starts_with("Line "), "{text}: {error}");
    }
}

#[test]
fn a_table_drawn_with_other_bars_is_read_too() {
    let (mut song, id) = song();
    put(&mut song, id, "```\n| row | Drums | Bass |\n| 00 | C-3 | ... |\n| 04 | | D-3 |\n```", Mode::Merge).unwrap();
    assert_eq!((hits(&song, id, 0, 0), hits(&song, id, 1, 0)), ("00:C-3:..".into(), "04:D-3:..".into()));
}

#[test]
fn random_text_never_panics() {
    let pieces = ["row", ":", "|", "Drums", "Bass.Cutoff", "00", "0F", "-", "=", "C-5", "7F", "hits", "line", "slices", "step=", "2", "X.x.", "*", "/", "+", "~", "\"", ";", "\n",
        " ", "track", "(01)", "curve", "show", "ins", "#1", ">", "at=", "once", "é", "gate=1", "[", "]", "10-1F", "K=C-3", "::", "...", "1C+0.5=80%", "smooth", "@", "lane", "%"];
    let mut seed = 7u32;
    let mut next = |most: usize| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 16) as usize % most
    };
    let (song, id) = song();
    for _ in 0..6000 {
        let text: String = (0..next(14) + 1).map(|_| pieces[next(pieces.len())].to_owned() + [" ", ""][next(2)]).collect();
        let mut copy = song.clone();
        if put(&mut copy, id, &text, Mode::Merge).is_ok() {
            assert_eq!(copy.validate(), [], "{text}");
        }
    }
}

#[test]
fn a_song_with_problems_can_still_be_read() {
    let mut song = rich();
    song.patterns.iter_mut().for_each(|pattern| {
        let pattern = std::sync::Arc::make_mut(pattern);
        pattern.rows += 3;
        for column in pattern.tracks.iter_mut().flat_map(|track| &mut track.columns) {
            if let Column::Param(param) = column {
                param.target = ParamTarget { machine: hum_song::MachineId(9999), param: 1 };
            }
        }
    });
    for pattern in &song.patterns {
        let text = show(&song, &mut Silent, pattern, &View { all: true, ..View::default() });
        assert!(pattern.tracks.is_empty() || text.contains("row"), "{}", pattern.to_text(TextForm::Sparse));
    }
}
