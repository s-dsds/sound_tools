use super::*;
use hum_screen::input::KeyEvent;

#[test]
fn piano_keys_write_notes_by_their_place_with_the_instrument_and_go_down_by_the_step() {
    let mut h = stage("");
    h.session.step = 2;
    h.tap(Physical::KeyZ);
    h.tap(Physical::KeyS);
    h.tap(Physical::KeyQ);
    h.tap(Physical::Digit2);
    h.tap(Physical::KeyP);
    assert_eq!(text(&h), "00: C-4 01\n02: C#4 01\n04: C-5 01\n06: C#5 01\n08: E-6 01");
    assert_eq!(at(&h), (0, 0, Stop::Note, 10));
}

#[test]
fn on_a_french_keyboard_the_same_places_play_the_same_notes() {
    let mut h = stage("");
    // The key left of X types w there, and the one above it q.
    h.key(KeyEvent::typed('w').at(Physical::KeyZ));
    h.key(KeyEvent::typed('a').at(Physical::KeyQ));
    // The key of the digit 2 types a letter with an accent.
    h.key(KeyEvent::typed('é').at(Physical::Digit2));
    assert_eq!(text(&h), "00: C-4 01\n01: C-5 01\n02: C#5 01");
    // Commands and digits of the top row work without shift.
    h.key(KeyEvent::typed('&').at(Physical::Digit1));
    put(&mut h, 0, 0, Stop::Volume(0), 0);
    h.key(KeyEvent::typed('(').at(Physical::Digit5));
    h.key(KeyEvent::typed('f').at(Physical::KeyF));
    assert_eq!(text(&h), "00: C-4 01 5F\n01: C-5 01\n02: C#5 01\n03: ^^^");
}

#[test]
fn a_typed_note_is_heard_from_key_down_to_key_up() {
    let mut h = stage("");
    h.fake().calls.clear();
    h.hold(C);
    assert!(h.fake().called("note_on 1 48"));
    assert!(!h.fake().called("note_off 1 48"));
    // The system repeats held keys: that is no new note.
    h.key(KeyEvent { repeat: true, ..KeyEvent::typed('z').at(C) });
    assert_eq!(text(&h), "00: C-4 01");
    h.release(C);
    assert!(h.fake().called("note_off 1 48"));
}

#[test]
fn the_cursor_stays_where_the_step_would_leave_the_pattern() {
    let mut h = stage("");
    h.session.step = 4;
    put(&mut h, 0, 0, Stop::Note, 14);
    h.tap(C);
    assert_eq!(at(&h), (0, 0, Stop::Note, 14));
    h.session.step = 0;
    put(&mut h, 0, 0, Stop::Note, 3);
    h.tap(D);
    assert_eq!(at(&h), (0, 0, Stop::Note, 3));
    assert_eq!(text(&h), "03: D-4 01\n0E: C-4 01");
}

#[test]
fn a_note_of_the_tracks_own_instrument_names_none_where_the_numbers_are_hidden() {
    let mut h = stage("");
    show(&mut h, 0, 0, NOTES_ONLY);
    h.tap(C);
    h.session.instrument = LEAD;
    h.tap(D);
    assert_eq!(text(&h), "00: C-4\n01: D-4 02", "another instrument has to be named");
}

#[test]
fn off_cut_and_fade_have_keys_and_take_instrument_and_volume_with_them() {
    let mut h = stage("00: C-4 01 40\n01: C-4 01 40\n02: C-4 01 40 .. .. D01");
    keys(&mut h, "` 1 Shift+`");
    assert_eq!(text(&h), "00: ===\n01: ^^^\n02: ~~~ .. .. .. .. D01");
    assert_eq!(at(&h), (0, 0, Stop::Note, 3));
}

#[test]
fn the_octave_has_keys_with_and_without_a_number_pad() {
    let mut h = stage("");
    keys(&mut h, "Alt+Up [NumpadMultiply]");
    assert_eq!(h.session.octave, 6);
    keys(&mut h, "Alt+Down [NumpadDivide] Alt+Down");
    assert_eq!(h.session.octave, 3);
    h.tap(C);
    assert_eq!(text(&h), "00: C-3 01");
    h.session.octave = 9;
    keys(&mut h, "Alt+Up");
    assert_eq!(h.session.octave, 9);
    h.tap(Physical::KeyQ);
    assert_eq!(text(&h), "00: C-3 01", "a key beyond B-9 writes nothing");
    assert_eq!(at(&h).3, 1);
}

#[test]
fn hex_digits_go_through_the_field_and_then_down() {
    let mut h = stage("");
    show(&mut h, 0, 0, ALL);
    let mut write = |stop: Stop, digits: &str, inside: Stop| {
        put(&mut h, 0, 0, stop, 0);
        h.type_text(&digits[..1]);
        assert_eq!(at(&h), (0, 0, inside, 0));
        h.type_text(&digits[1..]);
        assert_eq!(at(&h), (0, 0, stop, 1));
        text(&h)
    };
    assert_eq!(write(Stop::Instrument(0), "02", Stop::Instrument(1)), "00: ... 02");
    assert_eq!(write(Stop::Volume(0), "6a", Stop::Volume(1)), "00: ... 02 6A");
    assert_eq!(write(Stop::Volume(0), "ff", Stop::Volume(1)), "00: ... 02 7F", "7F is the loudest");
    assert_eq!(write(Stop::Pan(0), "40", Stop::Pan(1)), "00: ... 02 7F 40");
    assert_eq!(write(Stop::Delay(0), "c0", Stop::Delay(1)), "00: ... 02 7F 40 C0");
    assert_eq!(h.session.instrument, LEAD, "a typed instrument is the one that goes on being typed");
}

#[test]
fn a_volume_of_nothing_silences_its_own_row_and_not_the_notes_typed_after_it() {
    let mut h = stage("");
    show(&mut h, 0, 0, ALL);
    put(&mut h, 0, 0, Stop::Volume(0), 0);
    h.type_text("40");
    put(&mut h, 0, 0, Stop::Note, 1);
    h.tap(C);
    put(&mut h, 0, 0, Stop::Volume(0), 2);
    h.type_text("00");
    put(&mut h, 0, 0, Stop::Note, 3);
    h.tap(C);
    put(&mut h, 0, 0, Stop::Volume(0), 4);
    keys(&mut h, "Space");
    assert_eq!(text(&h), "00: ... .. 40\n01: C-4 01 40\n02: ... .. 00\n03: C-4 01\n04: ... .. 00", "Space writes it again");
}

#[test]
fn a_digit_replaces_only_its_own_place() {
    let mut h = stage("00: C-4 01 5F");
    put(&mut h, 0, 0, Stop::Volume(1), 0);
    h.type_text("3");
    assert_eq!(text(&h), "00: C-4 01 53");
    assert_eq!(at(&h), (0, 0, Stop::Volume(0), 1), "from the last digit down to the first one");
}

#[test]
fn an_effect_is_a_letter_and_two_digits() {
    let mut h = stage("");
    put(&mut h, 0, 0, Stop::Effect(0, 0), 0);
    h.type_text("d");
    assert_eq!((text(&h), at(&h)), ("00: ... .. .. .. .. D00".to_owned(), (0, 0, Stop::Effect(0, 1), 0)));
    h.type_text("0");
    assert_eq!(at(&h), (0, 0, Stop::Effect(0, 2), 0));
    h.type_text("4");
    assert_eq!((text(&h), at(&h)), ("00: ... .. .. .. .. D04".to_owned(), (0, 0, Stop::Effect(0, 0), 1)));
}

#[test]
fn a_digit_in_an_effect_without_a_letter_takes_the_last_letter_or_asks_for_one() {
    let mut h = stage("");
    put(&mut h, 0, 0, Stop::Effect(0, 1), 0);
    h.type_text("3");
    assert_eq!(text(&h), "");
    assert_eq!(h.said(), ["First the letter of an effect, then its value"]);
    put(&mut h, 0, 0, Stop::Effect(0, 0), 0);
    h.type_text("o40");
    put(&mut h, 0, 0, Stop::Effect(0, 1), 1);
    h.type_text("8");
    assert_eq!(text(&h), "00: ... .. .. .. .. O40\n01: ... .. .. .. .. O80");
}

#[test]
fn a_digit_on_the_octave_changes_the_octave_alone() {
    let mut h = stage("00: C#4 01 7F\n01: D-4");
    put(&mut h, 0, 0, Stop::Octave, 0);
    h.type_text("62");
    assert_eq!(text(&h), "00: C#6 01 7F\n01: D-2");
    assert_eq!(at(&h), (0, 0, Stop::Octave, 2), "octaves are typed one below the other");
}

#[test]
fn a_value_takes_two_digits_or_four() {
    let mut h = stage_of(8, |m| vec![TrackSpec::values("Control").value(m.bass, 0).fine_value(m.bass, 1)], "");
    put(&mut h, 0, 0, Stop::Value(0), 0);
    h.type_text("8f");
    assert_eq!(at(&h), (0, 0, Stop::Value(0), 1));
    put(&mut h, 0, 1, Stop::Value(0), 0);
    h.type_text("12c4");
    assert_eq!(at(&h), (0, 1, Stop::Value(0), 1));
    assert_eq!(text(&h), "00: 8F  12C4");
    assert_eq!(pattern(&h).value(hum_song::Place { track: 0, column: 0, row: 0 }).unwrap().value, Some(0x8F8F));
}

#[test]
fn g_on_a_value_lets_it_glide_to_the_next_one_and_again_lets_it_jump() {
    let mut h = stage("00: ...  40\n04: ...  80");
    put(&mut h, 0, 1, Stop::Value(0), 0);
    keys(&mut h, "G");
    assert_eq!(text(&h), "00: ...  40~\n04: ...  80");
    keys(&mut h, "G");
    assert_eq!(text(&h), "00: ...  40\n04: ...  80");
    put(&mut h, 0, 1, Stop::Value(0), 1);
    keys(&mut h, "G");
    assert_eq!(h.said().last(), Some(&"a glide begins at a value: type one first"));
}

#[test]
fn a_point_clears_the_field_under_the_cursor_and_goes_down() {
    let full = "00: C-4 01 40 20 10 D04 O80";
    let mut h = stage(full);
    show(&mut h, 0, 0, ALL);
    let mut cleared = |stop: Stop| {
        put(&mut h, 0, 0, stop, 0);
        keys(&mut h, ".");
        assert_eq!(at(&h).3, 1);
        let after = text(&h);
        h.ws.undo();
        assert_eq!(text(&h), full);
        after
    };
    assert_eq!(cleared(Stop::Instrument(1)), "00: C-4 .. 40 20 10 D04 O80");
    assert_eq!(cleared(Stop::Volume(0)), "00: C-4 01 .. 20 10 D04 O80");
    assert_eq!(cleared(Stop::Pan(0)), "00: C-4 01 40 .. 10 D04 O80");
    assert_eq!(cleared(Stop::Delay(0)), "00: C-4 01 40 20 .. D04 O80");
    assert_eq!(cleared(Stop::Effect(1, 0)), "00: C-4 01 40 20 10 D04");
    assert_eq!(cleared(Stop::Effect(0, 2)), "00: C-4 01 40 20 10 D00 O80", "on the value only the value");
    assert_eq!(cleared(Stop::Note), "00: ... .. .. 20 .. D04 O80", "with a note goes what was typed with it");
}

#[test]
fn space_writes_the_last_note_and_the_last_value_again() {
    let mut h = stage("");
    h.tap(E);
    keys(&mut h, "Space Space");
    assert_eq!(text(&h), "00: E-4 01\n01: E-4 01\n02: E-4 01");
    put(&mut h, 0, 0, Stop::Volume(0), 0);
    h.type_text("30");
    keys(&mut h, "Space");
    put(&mut h, 0, 1, Stop::Value(0), 0);
    h.type_text("77");
    keys(&mut h, "Space");
    assert_eq!(text(&h), "00: E-4 01 30  77\n01: E-4 01 30  77\n02: E-4 01");
}

#[test]
fn a_comma_says_what_is_written_along_with_a_note() {
    let mut h = stage("");
    put(&mut h, 0, 0, Stop::Volume(0), 0);
    h.type_text("50");
    put(&mut h, 0, 0, Stop::Note, 0);
    h.tap(C);
    put(&mut h, 0, 0, Stop::Volume(0), 1);
    keys(&mut h, ",");
    assert_eq!(h.said().last(), Some(&"New notes leave out the last volume"));
    put(&mut h, 0, 0, Stop::Note, 1);
    h.tap(D);
    put(&mut h, 0, 0, Stop::Effect(0, 0), 8);
    h.type_text("o20");
    put(&mut h, 0, 0, Stop::Effect(0, 0), 2);
    keys(&mut h, ",");
    put(&mut h, 0, 0, Stop::Note, 2);
    h.tap(E);
    assert_eq!(text(&h), "00: C-4 01 50\n01: D-4 01\n02: E-4 01 .. .. .. O20\n08: ... .. .. .. .. O20");
}

#[test]
fn enter_picks_up_what_is_under_the_cursor() {
    let mut h = stage("00: G-5 02 33");
    keys(&mut h, "Enter");
    assert_eq!(h.session.instrument, LEAD);
    put(&mut h, 0, 0, Stop::Note, 4);
    h.session.octave = 2;
    keys(&mut h, "Space");
    assert_eq!(text(&h), "00: G-5 02 33\n04: G-5 02 33");
}

#[test]
fn backspace_goes_back_by_one_step() {
    let mut h = stage("");
    h.session.step = 3;
    h.tap(C);
    h.tap(D);
    keys(&mut h, "Backspace");
    assert_eq!(at(&h).3, 3);
    h.tap(E);
    assert_eq!(text(&h), "00: C-4 01\n03: E-4 01");
}

#[test]
fn rows_go_out_and_come_in_for_the_column_the_track_or_the_whole_pattern() {
    let before = "00: C-4  10 | C-5  E-5\n01: D-4  20 | D-5  F-5\n02: E-4  30 | E-5  G-5";
    let mut h = stage(before);
    let mut after = |key: &str| {
        put(&mut h, 1, 0, Stop::Note, 1);
        keys(&mut h, key);
        assert_eq!(at(&h).3, 1);
        let after = text(&h);
        h.ws.undo();
        assert_eq!(text(&h), before);
        after
    };
    assert_eq!(after("Delete"), "00: C-4  10 | C-5  E-5\n01: D-4  20 | E-5  F-5\n02: E-4  30 | ...  G-5");
    assert_eq!(after("Shift+Delete"), "00: C-4  10 | C-5  E-5\n01: D-4  20 | E-5  G-5\n02: E-4  30");
    assert_eq!(after("Alt+Delete"), "00: C-4  10 | C-5  E-5\n01: E-4  30 | E-5  G-5");
    assert_eq!(after("Insert"), "00: C-4  10 | C-5  E-5\n01: D-4  20 | ...  F-5\n02: E-4  30 | D-5  G-5\n03: ... | E-5");
    let track = "00: C-4  10 | C-5  E-5\n01: D-4  20\n02: E-4  30 | D-5  F-5\n03: ... | E-5  G-5";
    assert_eq!(after("Shift+Insert"), track);
    let all = "00: C-4  10 | C-5  E-5\n02: D-4  20 | D-5  F-5\n03: E-4  30 | E-5  G-5";
    assert_eq!(after("Alt+Insert"), all);
}

#[test]
fn notes_with_shift_make_a_chord_across_the_columns_and_new_ones_if_there_are_too_few() {
    let mut h = stage("");
    put(&mut h, 1, 0, Stop::Note, 4);
    h.session.instrument = LEAD;
    for key in [C, E, Physical::KeyB] {
        h.key(KeyEvent::typed('?').at(key).with(Mods::SHIFT));
        h.key(KeyEvent { down: false, ..KeyEvent::typed('?').at(key).with(Mods::SHIFT) });
    }
    assert_eq!(text(&h), "04: ... | C-4 02  E-4 02  G-4 02");
    let shift = KeyEvent::press(Key::Shift).at(Physical::ShiftLeft);
    h.key(KeyEvent { down: false, ..shift });
    assert_eq!(at(&h), (1, 0, Stop::Note, 5), "with Shift up the cursor goes on from where the chord began");
}

#[test]
fn alt_and_a_digit_set_the_step() {
    let mut h = stage("");
    keys(&mut h, "Alt+6");
    assert_eq!(h.session.step, 6);
    keys(&mut h, "Alt+N");
    h.type_text("16");
    h.press(Key::Enter);
    assert_eq!(h.session.step, 16);
}

#[test]
fn entering_a_track_brings_its_instrument_unless_that_is_switched_off() {
    let mut h = stage("");
    keys(&mut h, "Tab");
    assert_eq!(h.session.instrument, LEAD);
    assert!(h.fake().called("follow 2"), "a MIDI keyboard plays it too");
    keys(&mut h, "Shift+Tab");
    assert_eq!(h.session.instrument, BASS);
    keys(&mut h, "Ctrl+K Tab");
    assert_eq!(h.session.instrument, BASS);
    keys(&mut h, "Ctrl+Down");
    assert_eq!(h.session.instrument, LEAD);
    keys(&mut h, "Ctrl+Down Ctrl+Up");
    assert_eq!(h.session.instrument, BASS, "there is none beyond the last");
}

#[test]
fn the_digits_of_one_field_are_one_step_of_undo_and_every_note_is_its_own() {
    let mut h = stage("");
    h.tap(C);
    h.tap(D);
    put(&mut h, 0, 0, Stop::Volume(0), 0);
    h.type_text("4567");
    assert_eq!(text(&h), "00: C-4 01 45\n01: D-4 01 67");
    assert_eq!(h.ws.undo().as_deref(), Some("Volume"));
    assert_eq!(text(&h), "00: C-4 01 45\n01: D-4 01");
    h.ws.undo();
    assert_eq!(text(&h), "00: C-4 01\n01: D-4 01");
    assert_eq!(h.ws.undo().as_deref(), Some("Note"));
    assert_eq!(text(&h), "00: C-4 01");
    h.ws.undo();
    assert_eq!(text(&h), "");
}
