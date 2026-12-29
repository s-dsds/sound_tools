use super::*;
use hum_song::MAX_ROWS;

fn answer(h: &mut Stage, command: &str, typed: &str) {
    keys(h, command);
    h.type_text(typed);
    h.press(Key::Enter);
}

fn names(h: &Stage) -> Vec<&str> {
    h.song().patterns.iter().map(|pattern| pattern.name.as_str()).collect()
}

fn tracks(h: &Stage) -> Vec<&str> {
    pattern(h).tracks.iter().map(|track| track.name.as_str()).collect()
}

#[test]
fn patterns_are_made_copied_renamed_walked_through_and_deleted() {
    let mut h = stage("00: C-4");
    let one = h.session.pattern;
    keys(&mut h, "Ctrl+N");
    assert_eq!(names(&h), ["One", "Pattern 01"]);
    assert_eq!((text(&h), pattern(&h).rows, tracks(&h)), (String::new(), 16, vec!["Bass", "Lead"]), "the same tracks, empty");
    answer(&mut h, "Ctrl+E", "Break");
    keys(&mut h, "Ctrl+Left");
    assert_eq!(h.session.pattern, one);
    keys(&mut h, "Ctrl+D");
    assert_eq!(h.song().patterns.len(), 3);
    assert_eq!(text(&h), "00: C-4");
    assert_ne!(h.session.pattern, one);
    keys(&mut h, "Ctrl+Shift+Delete");
    assert_eq!(names(&h), ["One", "Break"]);
    assert_eq!(pattern(&h).name, "Break", "the next one takes its place");
    keys(&mut h, "Ctrl+Left Ctrl+Left");
    assert_eq!(h.session.pattern, one, "there is none before the first");
}

#[test]
fn deleting_a_pattern_that_the_arrangement_plays_asks_first() {
    let mut h = stage("");
    let id = h.session.pattern.unwrap();
    h.ws.edit("Clip", |song| {
        let lane = song.add_lane("Lane");
        song.add_pattern_clip(lane, id, 0.0).map_err(|why| why.to_string())
    })
    .unwrap();
    keys(&mut h, "Ctrl+Shift+Delete");
    assert!(h.shows("1 clip of the arrangement plays \"One\""));
    h.press(Key::Esc);
    assert_eq!(h.song().patterns.len(), 1);
    keys(&mut h, "Ctrl+Shift+Delete");
    h.press(Key::Enter);
    assert_eq!(h.song().patterns.len(), 0);
    assert!(h.shows("This song has no pattern"));
}

#[test]
fn in_a_song_without_patterns_enter_makes_the_first_one() {
    let mut h = Harness::new(PatternView::new());
    h.press(Key::Enter);
    assert_eq!((pattern(&h).rows, pattern(&h).tracks.len()), (64, 1));
    h.tap(C);
    assert_eq!(text(&h), "00: C-4 01");
}

#[test]
fn the_number_of_rows_changes_and_keeps_the_cells_that_still_fit() {
    let mut h = stage("00: C-4\n0F: D-4");
    put(&mut h, 0, 0, Stop::Note, 15);
    answer(&mut h, "Ctrl+L", "8");
    assert_eq!((pattern(&h).rows, text(&h)), (8, "00: C-4".to_owned()));
    h.draw();
    assert_eq!(at(&h).3, 7);
    answer(&mut h, "Ctrl+L", "0");
    assert_eq!(pattern(&h).rows, 8);
    assert_eq!(h.said().last(), Some(&format!("A pattern has 1 to {MAX_ROWS} rows").as_str()));
    h.ws.undo();
    assert_eq!(text(&h), "00: C-4\n0F: D-4");
    answer(&mut h, "Ctrl+B", "6");
    assert_eq!(pattern(&h).lpb, 6);
}

#[test]
fn the_resolution_doubles_with_the_cursor_and_goes_back() {
    let mut h = stage("00: C-4\n03: D-4");
    put(&mut h, 0, 0, Stop::Note, 3);
    keys(&mut h, "Alt+Shift+F");
    assert_eq!((pattern(&h).rows, text(&h), at(&h).3), (32, "00: C-4\n06: D-4".to_owned(), 6));
    keys(&mut h, "Alt+Shift+G");
    assert_eq!((pattern(&h).rows, text(&h), at(&h).3), (16, "00: C-4\n03: D-4".to_owned(), 3));
}

#[test]
fn a_track_is_added_for_an_instrument_from_a_list_moved_renamed_and_removed() {
    let mut h = stage("00: C-4 | C-5");
    keys(&mut h, "Ctrl+T");
    h.type_text("Lead");
    h.press(Key::Enter);
    assert_eq!(tracks(&h), ["Bass", "Lead", "Lead"]);
    assert_eq!(pattern(&h).tracks[1].instrument, LEAD);
    assert_eq!(at(&h), (1, 0, Stop::Note, 0));
    answer(&mut h, "Ctrl+Shift+E", "Stab");
    keys(&mut h, "Ctrl+Shift+Left");
    assert_eq!(tracks(&h), ["Stab", "Bass", "Lead"]);
    assert_eq!(text(&h), "00: ... | C-4 | C-5");
    assert_eq!(at(&h).0, 0, "the cursor goes along");
    keys(&mut h, "Ctrl+Shift+T");
    assert_eq!(tracks(&h), ["Bass", "Lead"]);
}

#[test]
fn the_instrument_of_a_track_is_chosen_from_a_list_and_can_be_none() {
    let mut h = stage("");
    keys(&mut h, "Ctrl+Shift+I");
    h.type_text("02");
    h.press(Key::Enter);
    assert_eq!(pattern(&h).tracks[0].instrument, LEAD);
    assert_eq!(h.session.instrument, LEAD);
    keys(&mut h, "Ctrl+Shift+I Home Enter");
    assert_eq!(pattern(&h).tracks[0].instrument, 0);
}

#[test]
fn tracks_are_muted_one_or_all_others() {
    let mut h = stage("");
    let muted = |h: &Stage| pattern(h).tracks.iter().map(|track| track.muted).collect::<Vec<_>>();
    keys(&mut h, "Ctrl+M");
    assert_eq!(muted(&h), [true, false]);
    assert!(h.shows("mute"));
    keys(&mut h, "Ctrl+M Ctrl+Shift+M");
    assert_eq!(muted(&h), [false, true]);
    keys(&mut h, "Ctrl+Shift+M");
    assert_eq!(muted(&h), [false, false]);
}

#[test]
fn a_parameter_column_is_found_by_typing_for_any_machine() {
    let mut h = stage("");
    keys(&mut h, "Ctrl+Shift+P");
    assert!(h.shows("A column for a parameter of"));
    h.type_text("Lead");
    h.press(Key::Enter);
    assert!(h.shows("Parameter of Lead"));
    h.press(Key::Enter);
    let Column::Param(param) = &pattern(&h).tracks[0].columns[1] else { panic!("a column of values") };
    assert_eq!(param.target.machine, h.song().instrument(LEAD).unwrap().machine, "the bass track moves the lead");
    assert_eq!((param.digits, at(&h)), (2, (0, 1, Stop::Value(0), 0)));
    h.type_text("a0");
    assert_eq!(text(&h), "00: ...  A0");
    keys(&mut h, "Ctrl+Shift+D");
    assert_eq!(text(&h), "00: ...  A0A0", "four digits for the same value");
}

#[test]
fn the_tempo_gets_four_digits() {
    let mut h = stage("");
    keys(&mut h, "Ctrl+Shift+P");
    h.type_text("Master");
    h.press(Key::Enter);
    h.type_text("Tempo");
    h.press(Key::Enter);
    let Column::Param(param) = &pattern(&h).tracks[0].columns[1] else { panic!("a column of values") };
    assert_eq!(param.digits, 4);
}

#[test]
fn columns_are_added_moved_into_the_next_track_and_removed() {
    let mut h = stage("00: C-4  40 | C-5");
    put(&mut h, 0, 0, Stop::Note, 0);
    keys(&mut h, "Ctrl+Shift+N");
    assert_eq!((text(&h), at(&h)), ("00: C-4  ...  40 | C-5".to_owned(), (0, 1, Stop::Note, 0)));
    keys(&mut h, "Ctrl+Shift+X");
    assert_eq!(text(&h), "00: C-4  40 | C-5");
    put(&mut h, 0, 1, Stop::Value(0), 0);
    keys(&mut h, "Alt+Shift+Right");
    assert_eq!((text(&h), at(&h).0, at(&h).1), ("00: C-4 | 40  C-5".to_owned(), 1, 0));
    keys(&mut h, "Alt+Shift+Left Alt+Shift+Left");
    assert_eq!(text(&h), "00: 40  C-4 | C-5");
}

#[test]
fn hiding_parts_changes_what_is_drawn_and_nothing_that_is_stored() {
    let mut h = stage("00: C-4 01 40 20 10 D04 O80 | C-5 02 33");
    let stored = text(&h);
    assert!(h.shows("C-4 01 40 D04"));
    keys(&mut h, "Ctrl+1 Ctrl+3 Ctrl+4 Ctrl+5");
    assert!(h.shows("C-4 40 20 10 D04 O80"));
    keys(&mut h, "Ctrl+2 Ctrl+3 Ctrl+4 Ctrl+5");
    assert!(h.shows("C-4  ··") && !h.shows("D04"));
    assert!(h.shows("C-5 02 33"), "the other track shows what it did");
    assert_eq!(text(&h), stored);
    assert_eq!(h.ws.undo().as_deref(), Some("Hide effects"));
}

#[test]
fn the_box_of_parts_works_on_a_column_a_track_or_the_pattern() {
    let mut h = stage("");
    let volumes = |h: &Stage| {
        let columns = pattern(h).tracks.iter().flat_map(|track| &track.columns);
        columns.filter_map(|c| if let Column::Notes(n) = c { Some(n.shown.volume) } else { None }).collect::<Vec<_>>()
    };
    put(&mut h, 1, 0, Stop::Note, 0);
    keys(&mut h, "Alt+H");
    h.type_text("2");
    assert_eq!(volumes(&h), [true, false, false]);
    h.type_text("2");
    h.press(Key::Right);
    h.type_text("2");
    assert_eq!(volumes(&h), [false, false, false]);
    h.type_text("2");
    h.press(Key::Left);
    h.press(Key::Left);
    h.press(Key::Space);
    assert_eq!(volumes(&h), [true, false, true]);
    h.press(Key::Esc);
    assert!(!h.shows("Shown parts"));
}

#[test]
fn a_folded_track_shows_where_it_has_something_and_opens_again() {
    let mut h = stage("00: C-4 01 | C-5 02");
    keys(&mut h, "Alt+T");
    assert!(!h.shows("C-4 01") && h.shows("■") && h.shows("C-5 02"));
    assert_eq!(at(&h).2, Stop::Strip);
    h.tap(C);
    assert_eq!(text(&h), "00: C-4 01 | C-5 02", "nothing is typed into what one cannot see");
    keys(&mut h, "Alt+T");
    assert!(h.shows("C-4 01"));
    keys(&mut h, "Alt+Shift+T");
    assert_eq!(pattern(&h).tracks.iter().map(|track| track.collapsed).collect::<Vec<_>>(), [false, true]);
}

#[test]
fn another_pattern_stands_beside_row_for_row_and_cannot_be_typed_into() {
    let mut h = stage("00: C-4 01");
    let id = h.session.pattern.unwrap();
    h.ws.edit("Name", |song| song.rename_pattern(id, &"One and on ".repeat(5)).map_err(|why| why.to_string())).unwrap();
    let other = add_pattern(&mut h, "Drums", 8, &[TrackSpec::notes("Kick", BASS, 1)], "00: F-7 01\n04: G-7 01");
    keys(&mut h, "Ctrl+Shift+B");
    h.press(Key::Enter);
    assert_eq!(h.view.beside, Some(other));
    let screen = h.draw();
    assert!(screen.find("Beside").is_none(), "the words of the header reach further than this pattern is wide");
    let row = |text: &str| screen.find_all(text).into_iter().map(|(_, row)| row).collect::<Vec<_>>();
    let top = screen.find("C-4 01").unwrap().1;
    assert_eq!(row("F-7 01"), [top, top + 8], "eight rows go round in sixteen");
    assert_eq!(row("G-7 01"), [top + 4, top + 12]);
    for _ in 0..12 {
        h.press(Key::Tab);
    }
    assert_eq!(at(&h).0, 1);
    keys(&mut h, "Ctrl+Shift+B Home Enter");
    assert!(!h.shows("F-7 01"));
}

#[test]
fn the_pattern_beside_is_named_in_the_header_where_there_is_room() {
    let mut h = stage_of(16, |_| vec![TrackSpec::notes("Wide", BASS, 9)], "");
    h.screen.resize(1600, 800);
    add_pattern(&mut h, "Drums", 8, &[TrackSpec::notes("Kick", BASS, 1)], "00: F-7 01");
    keys(&mut h, "Ctrl+Shift+B Enter");
    let screen = h.draw();
    let (name, note) = (screen.find("Beside Drums").unwrap(), screen.find("F-7 01").unwrap());
    assert!(name.1 < note.1 && (name.0 - note.0).abs() < 8, "{name:?} is not above {note:?}");
}

#[test]
fn a_feel_is_given_to_the_whole_pattern_or_the_marked_block_as_one_step() {
    let mut h = stage("00: C-4\n04: C-4\n08: C-4\n0C: C-4");
    let before = text(&h);
    keys(&mut h, "Alt+W");
    assert!(h.shows("In the whole pattern") && h.shows("Shuffle Light") && h.shows("Loose"));
    h.press(Key::Enter);
    let after = text(&h);
    assert_ne!(after, before);
    assert!(h.said().last().unwrap().starts_with("Gave 4 notes the feel Pocket, from "), "{:?}", h.said());
    assert!(h.ws.undo().is_some());
    assert_eq!(text(&h), before, "one step");
    // The first row alone, all of it 20 ms later and nothing else: "Straight", and four numbers typed or turned down.
    h.session.step = 0;
    keys(&mut h, "Alt+B Alt+W");
    assert!(h.shows("In the marked block"));
    h.press(Key::Left);
    for value in ["20", "0", "0", "100", "0"] {
        h.press(Key::Down);
        h.type_text(value);
    }
    h.press(Key::Enter);
    let Column::Notes(notes) = &pattern(&h).tracks[0].columns[0] else { unreachable!() };
    assert!(notes.cells[0].delay > 0 && notes.shown.delay, "{}", text(&h));
    assert_eq!([4, 8, 12].map(|row: usize| notes.cells[row].delay), [0; 3]);
    // The next time the numbers are still there, and Escape changes nothing.
    keys(&mut h, "Alt+W");
    assert!(h.shows("20 ms"));
    h.press(Key::Esc);
    assert_eq!(h.ws.undo().as_deref(), Some("Feel"));
    assert_eq!(text(&h), before);
}

#[test]
fn a_phrase_swells_and_a_box_goes_to_the_next_kind_with_tab() {
    let mut h = stage("00: C-4 .. 40\n08: C-4 .. 40\n0F: C-4 .. 40");
    keys(&mut h, "Alt+Shift+W");
    assert!(h.shows("Lowest first"));
    h.press(Key::Tab);
    assert!(h.shows("Middle"));
    h.type_text("50");
    h.press(Key::Down);
    h.type_text("150");
    h.press(Key::Enter);
    let Column::Notes(notes) = &pattern(&h).tracks[0].columns[0] else { unreachable!() };
    assert_eq!([0, 15].map(|row: usize| notes.cells[row].volume), [Some(0x20); 2]);
    assert!(notes.cells[8].volume > Some(0x58));
    assert_eq!(h.ws.undo().as_deref(), Some("Phrase"));
}
