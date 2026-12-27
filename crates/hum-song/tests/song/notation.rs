use crate::common::{place, small};
use hum_song::*;

fn cell(text: &str) -> NoteCell {
    text.parse().unwrap_or_else(|error| panic!("{text}: {error}"))
}

fn key(key: u8) -> NoteCell {
    NoteCell { note: Note::Key(key), ..NoteCell::default() }
}

#[test]
fn every_note_reads_back_as_itself_and_c_5_is_middle_c() {
    assert_eq!(Note::Key(60).to_string(), "C-5");
    assert_eq!(Note::Key(61).to_string(), "C#5");
    assert_eq!(Note::Key(0).to_string(), "C-0");
    assert_eq!(Note::Key(TOP_KEY).to_string(), "B-9");
    let others = [Note::Empty, Note::Off, Note::Cut, Note::Fade];
    for note in (0..=TOP_KEY).map(Note::Key).chain(others) {
        assert_eq!(note.to_string().parse(), Ok(note));
    }
    assert_eq!(others.map(|note| note.to_string()), ["...", "===", "^^^", "~~~"]);
}

#[test]
fn notes_written_by_hand_may_be_sloppy() {
    let same = [("c-5", 60), ("C5", 60), ("Db5", 61), ("db5", 61), ("E#4", 53), ("Cb5", 59), ("b-4", 59), ("bb4", 58)];
    for (text, key) in same {
        assert_eq!(text.parse(), Ok(Note::Key(key)), "{text}");
    }
    for (text, note) in [("==", Note::Off), ("off", Note::Off), ("^", Note::Cut), ("Fade", Note::Fade), (".", Note::Empty)] {
        assert_eq!(text.parse(), Ok(note), "{text}");
    }
}

#[test]
fn what_is_no_note_is_refused_with_a_hint() {
    for text in ["H-5", "C", "C-", "5", "C-5x", "=-=", "é-5", "", "-5", "C-+5"] {
        let error = text.parse::<Note>().unwrap_err();
        assert!(error.contains("write one like C-5"), "{text}: {error}");
    }
    for text in ["C10", "B#9", "Cb0", "C99999999999"] {
        let error = text.parse::<Note>().unwrap_err();
        assert!(error.contains("C-0 to B-9"), "{text}: {error}");
    }
}

#[test]
fn a_full_cell_is_written_as_the_tracker_shows_it() {
    let full = NoteCell {
        note: Note::Key(60),
        instrument: 1,
        volume: Some(0x7F),
        pan: None,
        delay: 0,
        fx: [Fx { command: b'O', value: 0x40 }, Fx::default()],
    };
    assert_eq!(full.to_string(), "C-5 01 7F .. .. O40 ...");
    assert_eq!(full.short_text(), "C-5 01 7F .. .. O40");
    assert_eq!(NoteCell::default().to_string(), "... .. .. .. .. ... ...");
    assert_eq!(NoteCell::default().short_text(), "...");
}

#[test]
fn every_cell_reads_back_as_itself_from_both_forms() {
    let notes = [Note::Empty, Note::Key(0), Note::Key(59), Note::Off, Note::Cut, Note::Fade];
    let effects = [(0, 0), (b'A', 0xBC), (b'0', 0x37), (b'Z', 0)].map(|(command, value)| Fx { command, value });
    let mut count = 0;
    for note in notes {
        for instrument in [0, 1, 0xFF] {
            for volume in [None, Some(0), Some(0x7F)] {
                for pan in [None, Some(0), Some(0x80)] {
                    for delay in [0, 1, 0xFF] {
                        for first in effects {
                            for second in effects {
                                let whole = NoteCell { note, instrument, volume, pan, delay, fx: [first, second] };
                                assert_eq!(cell(&whole.to_string()), whole);
                                assert_eq!(cell(&whole.short_text()), whole, "{}", whole.short_text());
                                count += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    assert_eq!(count, 6 * 81 * 16);
}

#[test]
fn a_cell_written_by_hand_may_stop_early_or_go_straight_to_the_effects() {
    assert_eq!(cell("C-5 01"), NoteCell { instrument: 1, ..key(60) });
    assert_eq!(cell("=== "), NoteCell { note: Note::Off, ..NoteCell::default() });
    assert_eq!(cell("... .. 40"), NoteCell { volume: Some(0x40), ..NoteCell::default() });
    let offset = Fx { command: b'O', value: 0x40 };
    assert_eq!(cell("C-5 01 o40"), NoteCell { instrument: 1, fx: [offset, Fx::default()], ..key(60) });
    assert_eq!(cell("C-5 ... O40"), NoteCell { fx: [Fx::default(), offset], ..key(60) });
    assert_eq!(cell("C-5 1"), NoteCell { instrument: 1, ..key(60) });
}

#[test]
fn errors_in_a_cell_say_where_and_what_is_allowed() {
    let wrong = |text: &str| text.parse::<NoteCell>().unwrap_err();
    let cases = [
        ("C-5 01 80", 8, "volume goes from 00 to 7F"),
        ("C-5 01 7F 81", 11, "pan goes from 00 to 80"),
        ("C-5 G1", 5, "not the instrument"),
        ("C-5 +1", 5, "not the instrument"),
        ("C-5 01 7F .. .. 40", 17, "a letter and two hex digits"),
        ("C-5 OXY", 5, "a letter and two hex digits"),
        ("C-5 .. .. .. .. ... ... 12", 25, "too much"),
        ("X", 1, "not a note"),
    ];
    for (text, column, hint) in cases {
        let error = wrong(text);
        assert_eq!((error.line, error.column), (1, column), "{text}: {error}");
        assert!(error.message.contains(hint), "{text}: {error}");
    }
}

#[test]
fn values_have_two_or_four_digits_and_a_sign_for_gliding() {
    let read = |text: &str| text.parse::<ParamCell>();
    let value = |value, glide| Ok(ParamCell { value, glide });
    assert_eq!(read("80"), value(Some(0x8080), false));
    assert_eq!(read("8000"), value(Some(0x8000), false));
    assert_eq!(read("80~"), value(Some(0x8080), true));
    assert_eq!(read("f"), value(Some(0x0F0F), false));
    assert_eq!(read(".."), value(None, false));
    assert_eq!(read("....~"), value(None, true));
    for text in ["800", "80000", "xy", "+8", "80~~"] {
        assert!(read(text).is_err(), "{text}");
    }
}

#[test]
fn every_value_reads_back_as_itself_even_from_a_column_of_two_digits() {
    for digits in [2, 4] {
        for glide in [false, true] {
            for value in (0..=0xFFFF).map(Some).chain([None]) {
                let cell = ParamCell { value, glide };
                assert_eq!(cell.text(digits).parse(), Ok(cell));
            }
        }
    }
    assert_eq!(ParamCell { value: Some(0x8080), glide: false }.text(2), "80");
    assert_eq!(ParamCell { value: Some(0x8081), glide: false }.text(2), "8081");
    assert_eq!(ParamCell { value: Some(0x8080), glide: false }.text(4), "8080");
}

#[test]
fn a_pattern_as_text_has_a_line_for_each_row_and_bars_between_tracks() {
    let song = small();
    let pattern = song.song.pattern(song.pattern).unwrap();
    let text = pattern.to_text(TextForm::Full);
    let lines: Vec<_> = text.lines().collect();
    assert_eq!(lines.len(), 16);
    assert_eq!(lines[0], "00: C-3 01 7F .. .. ... ...  E-3 .. .. .. .. ... ...  40~ | 8000");
    assert_eq!(lines[1], "01: ... .. .. .. .. ... ...  ... .. .. .. .. ... ...  ..  | ....");
    assert_eq!(lines[15], "0F: ... .. .. .. .. ... ...  ... .. .. .. .. ... ...  ..  | FFFF");
}

#[test]
fn the_sparse_form_lists_only_what_is_there() {
    let song = small();
    let text = song.song.pattern(song.pattern).unwrap().to_text(TextForm::Sparse);
    let expected = "00: C-3 01 7F  E-3  40~ | 8000\n04: G-3 .. .. .. .. O40\n08: ===  ===  80\n0F: ... | FFFF\n";
    assert_eq!(text, expected);
}

/// A pattern with every kind of track, filled by a simple random generator.
fn random_pattern(seed: u32, rows: u32) -> Pattern {
    let mut state = seed;
    let mut next = move |below: u32| {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (state >> 8) % below
    };
    let target = ParamTarget { machine: MachineId(0), param: 0 };
    let mut b = Builder::new("", 120.0);
    let tracks = [
        TrackSpec::notes("three", 1, 3),
        TrackSpec::values("none"),
        TrackSpec::values("values").value(target.machine, 0).fine_value(target.machine, 1),
        TrackSpec::notes("both", 1, 1).value(target.machine, 1),
        TrackSpec::notes("one", 0, 1),
    ];
    let id = b.pattern("", rows, &tracks, "");
    let mut pattern = b.song.pattern(id).unwrap().clone();
    for column in pattern.tracks.iter_mut().flat_map(|track| &mut track.columns) {
        for row in (0..rows as usize).step_by(1 + next(3) as usize) {
            match column {
                Column::Notes(notes) => {
                    let mut cell = NoteCell::default();
                    cell.note = [Note::Empty, Note::Off, Note::Key(next(120) as u8)][next(3) as usize];
                    cell.instrument = [0, next(256) as u8][next(2) as usize];
                    cell.volume = Some(next(128) as u8).filter(|_| next(3) == 0);
                    cell.pan = Some(next(129) as u8).filter(|_| next(3) == 0);
                    cell.delay = [0, next(256) as u8][next(2) as usize];
                    let command = b'A' + next(26) as u8;
                    cell.fx[next(2) as usize] = Fx { command, value: next(256) as u8 };
                    notes.cells[row] = cell;
                }
                Column::Param(param) => {
                    let value = Some(next(65_536) as u16).filter(|_| next(4) != 0);
                    param.cells[row] = ParamCell { value, glide: next(2) == 0 };
                }
            }
        }
    }
    pattern
}

#[test]
fn a_pattern_reads_back_as_itself_from_both_forms() {
    for (seed, rows) in [(1, 1), (2, 16), (3, 64), (4, 257), (5, 5_000)] {
        let pattern = random_pattern(seed, rows);
        assert!(rows < 16 || pattern.to_text(TextForm::Sparse).lines().count() > rows as usize / 4);
        for form in [TextForm::Full, TextForm::Sparse] {
            // Cells from before must not shine through.
            let mut other = random_pattern(seed + 10, rows);
            other.set_text(&pattern.to_text(form)).unwrap();
            assert!(other == pattern, "{form:?} with {rows} rows");
        }
    }
}

#[test]
fn a_text_written_by_hand_may_leave_out_numbers_and_what_is_empty() {
    let mut song = small().song;
    let tracks = [TrackSpec::notes("a", 1, 1), TrackSpec::notes("b", 1, 3)];
    let id = song.add_pattern("", 8, &tracks).unwrap();
    let mut pattern = song.pattern(id).unwrap().clone();
    pattern.set_text("# a comment\nC-5    01 | C-4 E-4 G-4\n\n  D-5\n 5 : | ...  o40\nF-5 ||").unwrap_err();
    pattern.set_text("# a comment\nC-5    01 | C-4 E-4 G-4\n\n  D-5\n 5 : | ...  A-4 o40\nF-5 | \t").unwrap();
    let note = |track, column, row| pattern.note(place(track, column, row)).unwrap();
    assert_eq!(note(0, 0, 0), NoteCell { instrument: 1, ..key(60) });
    assert_eq!([note(1, 0, 0), note(1, 1, 0), note(1, 2, 0)], [key(48), key(52), key(55)]);
    assert_eq!(note(0, 0, 1), key(62));
    assert_eq!(note(1, 1, 5), NoteCell { fx: [Fx { command: b'O', value: 0x40 }, Fx::default()], ..key(57) });
    assert_eq!(note(0, 0, 6), key(65), "a line without a number follows the one before it");
    assert_eq!(pattern.note_count(), 7);
}

#[test]
fn setting_text_replaces_the_pattern_and_writing_text_only_its_rows_and_tracks() {
    let song = small();
    let mut pattern = song.song.pattern(song.pattern).unwrap().clone();
    pattern.write_text("00: | 1234\n04: ...").unwrap();
    assert_eq!(pattern.to_text(TextForm::Sparse), "00: C-3 01 7F  E-3  40~ | 1234\n08: ===  ===  80\n0F: ... | FFFF\n");
    pattern.set_text("01: C-3").unwrap();
    assert_eq!(pattern.to_text(TextForm::Sparse), "01: C-3\n");
}

#[test]
fn errors_in_a_pattern_name_line_and_column_and_change_nothing() {
    let song = small();
    let mut pattern = song.song.pattern(song.pattern).unwrap().clone();
    let before = pattern.clone();
    let cases = [
        ("00: C-3\n01: H-3", 2, 5, "not a note"),
        ("00: C-3 | 8000 | 12", 1, 18, "track 3, but the pattern has 2"),
        ("00: C-3  C-3  40 41", 1, 18, "track 1 \"Bass\" has only columns for notes, notes, values"),
        ("00: C-3 | 80 00", 1, 14, "too much"),
        ("10: C-3", 1, 1, "16 rows, 00 to 0F"),
        ("00: C-3\n\n 00: C-4", 3, 2, "twice"),
        ("0F: C-3\nC-4", 2, 1, "no row 10"),
        ("00: ... é", 1, 9, "not the instrument"),
        ("00: C-3 01 | 8000~x", 1, 14, "not a value"),
    ];
    for (text, line, column, hint) in cases {
        for error in [pattern.set_text(text).unwrap_err(), pattern.write_text(text).unwrap_err()] {
            assert_eq!((error.line, error.column), (line, column), "{text:?}: {error}");
            assert!(error.message.contains(hint), "{text:?}: {error}");
        }
    }
    assert_eq!(pattern, before);
}

#[test]
fn a_damaged_pattern_can_still_be_written_out() {
    let small = small();
    let mut pattern = small.song.pattern(small.pattern).unwrap().clone();
    let Column::Notes(notes) = &mut pattern.tracks[0].columns[0] else { panic!() };
    notes.cells.truncate(2);
    assert_eq!(pattern.to_text(TextForm::Sparse), "00: C-3 01 7F  E-3  40~ | 8000\n08: ...  ===  80\n0F: ... | FFFF\n");
    assert_eq!(pattern.row_text(99, TextForm::Sparse), "63:");
}
