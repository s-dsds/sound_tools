use super::*;
use hum_song::ParamTarget;

const SMALL: &str = "00: C-4 01 40  10 | C-5\n01: D-4 01 50\n02: E-4 01 60  30 | D-5  E-5";

/// Runs keys on the block, looks at the text, and takes it back.
fn after(h: &mut Stage, command: &str) -> String {
    let before = text(h);
    keys(h, command);
    let result = text(h);
    h.ws.undo();
    assert_eq!(text(h), before, "one undo takes back {command}");
    result
}

#[test]
fn shift_and_arrows_mark_while_moving_and_the_corner_that_began_stays() {
    let mut h = stage(SMALL);
    put(&mut h, 0, 0, Stop::Volume(1), 1);
    down(&mut h, Mods::SHIFT, Key::Down, 2);
    down(&mut h, Mods::SHIFT, Key::Right, 2);
    let mark = h.view.mark.unwrap();
    assert_eq!((mark.first.track, mark.first.column, mark.first.row), (0, 0, 1));
    assert_eq!((mark.last.track, mark.last.column, mark.last.row), (1, 0, 3));
    assert!(h.shows("Block 3 rows by 3 columns"));
    // Moving without Shift leaves the block alone; the next Shift begins another one.
    h.press(Key::Down);
    h.press(Key::Down);
    assert!(h.view.mark.is_some());
    h.press_with(Mods::SHIFT, Key::Down);
    assert_eq!(h.view.mark.unwrap().first.row, 5);
    keys(&mut h, "Alt+U");
    assert_eq!(h.view.mark, None);
}

#[test]
fn the_step_does_not_matter_while_marking() {
    let mut h = stage(SMALL);
    h.session.step = 4;
    h.press_with(Mods::SHIFT, Key::Down);
    assert_eq!(at(&h).3, 1);
}

#[test]
fn begin_and_end_keys_mark_and_the_same_key_again_marks_more() {
    let mut h = stage(SMALL);
    mark(&mut h, (0, 0, 1), (1, 0, 2));
    assert_eq!(after(&mut h, "Ctrl+Delete"), "00: C-4 01 40  10 | C-5\n02: ... | ...  E-5");
    put(&mut h, 1, 0, Stop::Note, 5);
    keys(&mut h, "Alt+U Alt+L");
    assert_eq!(after(&mut h, "Ctrl+Delete"), "00: C-4 01 40  10\n01: D-4 01 50\n02: E-4 01 60  30 | ...  E-5");
    keys(&mut h, "Alt+L");
    assert_eq!(after(&mut h, "Ctrl+Delete"), "00: C-4 01 40  10\n01: D-4 01 50\n02: E-4 01 60  30");
    keys(&mut h, "Alt+L");
    assert_eq!(after(&mut h, "Ctrl+Delete"), "");
    // A bar of this song is sixteen rows; from row 5 on the pattern has eleven.
    keys(&mut h, "Alt+U Alt+D");
    let mark = h.view.mark.unwrap();
    assert_eq!((mark.first.row, mark.last.row), (5, 15));
}

#[test]
fn alt_d_takes_twice_as_many_rows_each_time() {
    let mut h = stage_of(128, |_| vec![TrackSpec::notes("Bass", BASS, 1)], "");
    let mut rows = Vec::new();
    for _ in 0..4 {
        keys(&mut h, "Alt+D");
        rows.push(h.view.mark.unwrap().last.row + 1);
    }
    assert_eq!(rows, [16, 32, 64, 128]);
}

#[test]
fn a_block_is_transposed_by_semitones_and_octaves_and_all_or_nothing() {
    let mut h = stage("00: C-4 | C-5\n01: ===  40\n02: B-9 | D-5");
    mark(&mut h, (0, 0, 0), (1, 0, 1));
    assert_eq!(after(&mut h, "Alt+Q"), "00: C#4 | C#5\n01: ===  40\n02: B-9 | D-5");
    assert_eq!(after(&mut h, "Alt+A"), "00: B-3 | B-4\n01: ===  40\n02: B-9 | D-5");
    assert_eq!(after(&mut h, "Alt+Shift+Q"), "00: C-5 | C-6\n01: ===  40\n02: B-9 | D-5");
    assert_eq!(after(&mut h, "Alt+Shift+A"), "00: C-3 | C-4\n01: ===  40\n02: B-9 | D-5");
    let before = text(&h);
    keys(&mut h, "Ctrl+A Alt+Q");
    assert_eq!(text(&h), before, "B-9 cannot go up, so nothing does");
    assert!(h.said().last().unwrap().contains("range"));
}

#[test]
fn without_a_block_a_command_works_on_the_cell_under_the_cursor() {
    let mut h = stage(SMALL);
    put(&mut h, 0, 0, Stop::Note, 1);
    assert_eq!(after(&mut h, "Alt+Shift+Q"), SMALL.replace("D-4", "D-5"));
}

#[test]
fn the_instrument_and_the_last_volume_go_onto_the_notes_of_a_block() {
    let mut h = stage("00: C-4 01 40\n01: ... .. 20\n02: E-4 | ===");
    h.session.instrument = LEAD;
    keys(&mut h, "Ctrl+A");
    assert_eq!(after(&mut h, "Alt+S"), "00: C-4 02 40\n01: ... .. 20\n02: E-4 02 | ===");
    h.view.last.volume = Some(0x33);
    assert_eq!(after(&mut h, "Alt+V"), "00: C-4 01 33\n01: ... .. 33\n02: E-4 .. 33 | ===");
}

#[test]
fn a_ramp_joins_the_first_and_the_last_value() {
    let mut h = stage("00: C-4 01 00 80 .. D00  00\n01: D-4 01\n02: E-4 01\n04: F-4 01 40 40 .. D40  80");
    show(&mut h, 0, 0, ALL);
    mark(&mut h, (0, 0, 0), (0, 0, 4));
    let line = "00: C-4 01 00 80 .. D00  00\n01: D-4 01 10\n02: E-4 01 20\n03: ... .. 30\n04: F-4 01 40 40 .. D40  80";
    assert_eq!(after(&mut h, "Alt+K"), line);
    h.view.cursor.stop = Stop::Pan(0);
    let line = "00: C-4 01 00 80 .. D00  00\n01: D-4 01 .. 70\n02: E-4 01 .. 60\n03: ... .. .. 50\n04: F-4 01 40 40 .. D40  80";
    assert_eq!(after(&mut h, "Alt+K"), line);
    let line = "00: C-4 01 00 80 .. D00  00\n01: D-4 01 .. .. .. D10\n02: E-4 01 .. .. .. D20\n03: ... .. .. .. .. D30\n04: F-4 01 40 40 .. D40  80";
    assert_eq!(after(&mut h, "Alt+X"), line);
    mark(&mut h, (0, 1, 0), (0, 1, 4));
    let line = "00: C-4 01 00 80 .. D00  00\n01: D-4 01  20\n02: E-4 01  40\n03: ...  60\n04: F-4 01 40 40 .. D40  80";
    assert_eq!(after(&mut h, "Alt+K"), line);
}

#[test]
fn notes_without_a_volume_are_full_ones_at_the_ends_of_a_ramp() {
    let mut h = stage("00: C-4 01 01\n02: E-4 01");
    mark(&mut h, (0, 0, 0), (0, 0, 2));
    assert_eq!(after(&mut h, "Alt+K"), "00: C-4 01 01\n01: ... .. 40\n02: E-4 01 7F");
    mark(&mut h, (0, 0, 0), (0, 0, 1));
    let before = text(&h);
    keys(&mut h, "Alt+K");
    assert_eq!(text(&h), before);
    assert_eq!(h.said().last(), Some(&"a ramp needs a value in two rows of the block"));
}

#[test]
fn volumes_are_scaled_by_one_number_and_faded_by_two() {
    let mut h = stage("00: C-4 01 40\n01: D-4 01\n02: E-4 01 40");
    mark(&mut h, (0, 0, 0), (0, 0, 2));
    keys(&mut h, "Alt+J");
    h.type_text("50");
    h.press(Key::Enter);
    assert_eq!(text(&h), "00: C-4 01 20\n01: D-4 01 40\n02: E-4 01 20");
    h.ws.undo();
    keys(&mut h, "Alt+J");
    h.type_text("100 0");
    h.press(Key::Enter);
    assert_eq!(text(&h), "00: C-4 01 40\n01: D-4 01 40\n02: E-4 01 00");
}

#[test]
fn a_block_gets_twice_as_long_and_half_as_long_and_the_mark_goes_along() {
    let mut h = stage("00: C-4  10\n01: D-4  20\n02: E-4  30\n03: F-4");
    mark(&mut h, (0, 0, 0), (0, 0, 1));
    keys(&mut h, "Alt+F");
    assert_eq!(text(&h), "00: C-4  10\n01: ...  20\n02: D-4  30");
    assert_eq!(h.view.mark.unwrap().last.row, 3);
    keys(&mut h, "Alt+G");
    assert_eq!(text(&h), "00: C-4  10\n01: D-4  20\n02: ...  30");
    assert_eq!(h.view.mark.unwrap().last.row, 1);
}

#[test]
fn copy_and_the_three_ways_to_paste() {
    let mut h = stage("00: C-4 01 40\n01: D-4\n04: E-4\n05: ... .. 11\n06: F-4");
    mark(&mut h, (0, 0, 0), (0, 0, 1));
    keys(&mut h, "Ctrl+C");
    put(&mut h, 0, 0, Stop::Note, 4);
    assert_eq!(after(&mut h, "Ctrl+V"), "00: C-4 01 40\n01: D-4\n04: C-4 01 40\n05: D-4\n06: F-4");
    let pushed = "00: C-4 01 40\n01: D-4\n04: C-4 01 40\n05: D-4\n06: E-4\n07: ... .. 11\n08: F-4";
    assert_eq!(after(&mut h, "Alt+P"), pushed);
    let mixed = "00: C-4 01 40\n01: D-4\n04: E-4 01 40\n05: D-4 .. 11\n06: F-4";
    assert_eq!(after(&mut h, "Alt+M"), mixed);
    assert_eq!(at(&h), (0, 0, Stop::Note, 4));
}

#[test]
fn cut_takes_the_cells_away_and_the_dos_trackers_keys_do_the_same() {
    for (cut, paste) in [("Ctrl+X", "Ctrl+V"), ("Alt+Z", "Alt+O")] {
        let mut h = stage(SMALL);
        mark(&mut h, (0, 0, 0), (0, 1, 1));
        keys(&mut h, cut);
        assert_eq!(text(&h), "00: ... | C-5\n02: E-4 01 60  30 | D-5  E-5");
        put(&mut h, 0, 0, Stop::Note, 8);
        keys(&mut h, paste);
        assert_eq!(text(&h), "00: ... | C-5\n02: E-4 01 60  30 | D-5  E-5\n08: C-4 01 40  10\n09: D-4 01 50");
    }
}

#[test]
fn a_block_pastes_into_another_pattern_and_what_hangs_over_its_end_is_left_out() {
    let mut h = stage(SMALL);
    keys(&mut h, "Ctrl+A Ctrl+C");
    let other = add_pattern(&mut h, "Two", 8, &[TrackSpec::notes("Bass", BASS, 1), TrackSpec::notes("Lead", LEAD, 1)], "");
    h.session.pattern = Some(other);
    put(&mut h, 0, 0, Stop::Note, 6);
    keys(&mut h, "Ctrl+V");
    assert_eq!(text(&h), "06: C-4 01 40 | C-5\n07: D-4 01 50");
    assert_eq!(h.said().last(), Some(&"2 columns of the block found no place here"));
}

#[test]
fn between_tracks_of_other_shapes_notes_go_to_notes_and_values_to_their_own_parameter() {
    // From: notes, cutoff, fold. To: a track with the fold first, then notes twice, then the cutoff.
    let tracks = |m: &Machines| {
        let target = |param| ParamTarget { machine: m.bass, param };
        vec![
            TrackSpec::notes("From", BASS, 1).value(target(0).machine, 0).value(m.bass, 1),
            TrackSpec { columns: vec![
                hum_song::ColumnSpec::Param { target: target(1), digits: 2 },
                hum_song::ColumnSpec::Notes,
                hum_song::ColumnSpec::Notes,
                hum_song::ColumnSpec::Param { target: target(0), digits: 2 },
            ], ..TrackSpec::notes("To", BASS, 0) },
        ]
    };
    let mut h = stage_of(8, tracks, "00: C-4  11  22\n01: D-4  33  44");
    mark(&mut h, (0, 0, 0), (0, 2, 1));
    keys(&mut h, "Ctrl+C");
    put(&mut h, 1, 1, Stop::Note, 2);
    keys(&mut h, "Ctrl+V");
    assert_eq!(text(&h), "00: C-4  11  22\n01: D-4  33  44\n02: ... | 22  C-4  ...  11\n03: ... | 44  D-4  ...  33");
}

#[test]
fn a_block_of_values_pastes_into_the_column_of_another_parameter_under_the_cursor() {
    let mut h = stage_of(8, |m| vec![TrackSpec::values("A").value(m.bass, 0).value(m.lead, 0)], "00: 10\n01: 20");
    mark(&mut h, (0, 0, 0), (0, 0, 1));
    keys(&mut h, "Ctrl+C");
    put(&mut h, 0, 1, Stop::Value(0), 4);
    keys(&mut h, "Ctrl+V");
    assert_eq!(text(&h), "00: 10\n01: 20\n04: ..  10\n05: ..  20");
}

#[test]
fn commands_that_need_something_say_what() {
    let mut h = stage("");
    keys(&mut h, "Ctrl+V Alt+F Alt+V");
    assert_eq!(h.said(), ["Nothing was copied yet", "Mark a block first", "No volume was typed yet"]);
    assert_eq!(h.ws.undo_label(), None);
}
