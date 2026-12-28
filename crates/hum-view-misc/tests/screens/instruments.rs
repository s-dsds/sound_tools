use crate::common::*;
use hum_link::Point;
use hum_screen::input::{Key, Mods, Physical};
use hum_song::{MachineId, Song};
use hum_ui::{Action, Harness, View, Which};
use hum_view_misc::InstrumentsView;

fn open() -> Harness<InstrumentsView> {
    let mut h = Harness::new(InstrumentsView::new()).with_song(band());
    h.draw();
    h
}

fn numbers(song: &Song) -> Vec<(u8, &str)> {
    song.instruments.iter().map(|instrument| (instrument.number, instrument.name.as_str())).collect()
}

#[test]
fn each_row_has_number_name_machine_and_kind() {
    let mut h = open();
    let row = row_of(&mut h, "0A  Pad");
    let line = h.text().lines().nth(row as usize).unwrap().to_owned();
    assert!(line.contains("Pad") && line.contains("Strings"), "{line}");
    assert_eq!(row, row_of(&mut h, "01  Kick") + 3);
}

#[test]
fn the_row_one_is_on_is_the_instrument_for_every_screen() {
    let mut h = open();
    h.press(Key::Down);
    assert_eq!(h.session.instrument, 2);
    assert!(h.fake().called("follow 2"), "notes from MIDI devices go there too");
    h.press(Key::End);
    assert_eq!(h.session.instrument, 10);
    h.press(Key::Down);
    assert_eq!(h.session.instrument, 10, "there is none below");
    click_on(&mut h, "03  Growl");
    assert_eq!(h.session.instrument, 3);
    h.session.instrument = 2;
    let accent = h.theme.accent;
    assert_eq!(ground(&mut h, "02  Amen"), accent, "chosen in another screen");
}

#[test]
fn piano_keys_play_the_instrument_as_long_as_they_are_held() {
    let mut h = open();
    h.press(Key::Down);
    h.session.octave = 5;
    h.hold(Physical::KeyZ);
    assert!(h.fake().called("note_on 2 60") && !h.fake().called("note_off 2 60"));
    h.release(Physical::KeyZ);
    assert!(h.fake().called("note_off 2 60"));
    h.hold(Physical::KeyQ);
    h.with(|view, ctx| view.leave(ctx));
    assert!(h.fake().called("note_off 2 72"), "leaving the screen ends what is held");
}

#[test]
fn the_octave_of_the_piano_keys_goes_up_and_down_with_the_pattern_editors_keys() {
    let mut h = open();
    h.press_with(Mods::ALT, Key::Up);
    h.tap(Physical::NumpadMultiply);
    assert_eq!(h.session.octave, 6);
    h.tap(Physical::NumpadDivide);
    h.tap(Physical::KeyZ);
    assert!(h.fake().called("note_on 1 60"));
    for _ in 0..12 {
        h.press_with(Mods::ALT, Key::Down);
    }
    assert_eq!(h.session.octave, 0);
    assert!(h.with(|view, _| view.help().iter().any(|line| line.keys == "Alt+Up  Numpad *")));
}

#[test]
fn an_instrument_is_renamed_as_one_step() {
    let mut h = open();
    ctrl(&mut h, 'r');
    assert!(h.with(|view, _| view.captures_keys()));
    h.type_text("Boom");
    h.press(Key::Enter);
    assert_eq!(h.song().instruments[0].name, "Boom");
    assert_eq!(h.ws.undo().as_deref(), Some("Rename instrument"));
    assert!(h.shows("01  Kick"));
}

#[test]
fn renumbering_takes_the_notes_along_when_asked_to() {
    let mut h = open();
    ctrl(&mut h, 'n');
    h.type_text("1F");
    h.press(Key::Enter);
    assert!(h.shows("Notes in the patterns name instrument 01."));
    h.press(Key::Enter);
    assert_eq!(numbers(h.song()), [(2, "Amen"), (3, "Growl"), (10, "Pad"), (31, "Kick")]);
    assert_eq!(named(h.song()), [31, 2, 31, 10]);
    assert_eq!(h.session.instrument, 31, "one stays on it");
    h.ws.undo();
    assert_eq!(named(h.song()), [1, 2, 1, 10], "in one step");
}

#[test]
fn renumbering_can_leave_the_notes_alone() {
    let mut h = open();
    ctrl(&mut h, 'n');
    h.type_text("1F");
    h.press(Key::Enter);
    h.press(Key::Right);
    h.press(Key::Enter);
    assert_eq!(numbers(h.song())[3], (31, "Kick"));
    assert_eq!(named(h.song()), [1, 2, 1, 10]);
}

#[test]
fn a_number_that_is_taken_is_swapped_and_the_song_sounds_the_same() {
    let mut h = open();
    ctrl(&mut h, 'n');
    h.type_text("0A");
    h.press(Key::Enter);
    assert!(h.shows("Pad becomes 01"), "{}", h.text());
    h.press(Key::Enter);
    assert_eq!(numbers(h.song()), [(1, "Pad"), (2, "Amen"), (3, "Growl"), (10, "Kick")]);
    assert_eq!(named(h.song()), [10, 2, 10, 1]);
}

#[test]
fn what_is_no_number_is_refused_with_a_reason() {
    let mut h = open();
    for wrong in ["00", "100", "zz"] {
        ctrl(&mut h, 'n');
        h.type_text(wrong);
        h.press(Key::Enter);
        assert_eq!(h.said().last(), Some(&format!("\"{wrong}\" is no number from 01 to FF").as_str()));
    }
    assert!(!h.ws.is_dirty());
}

#[test]
fn moving_a_row_keeps_the_numbers_in_order_and_the_notes_with_their_instruments() {
    let mut h = open();
    h.press_with(Mods::CTRL, Key::Down);
    assert_eq!(numbers(h.song()), [(1, "Amen"), (2, "Kick"), (3, "Growl"), (10, "Pad")]);
    assert_eq!(named(h.song()), [2, 1, 2, 10]);
    assert_eq!(h.session.instrument, 2);
    h.press_with(Mods::CTRL, Key::Up);
    assert_eq!(numbers(h.song())[0], (1, "Kick"));
    h.press_with(Mods::CTRL, Key::Up);
    assert_eq!(numbers(h.song())[0], (1, "Kick"), "it is the first already");
}

#[test]
fn a_row_is_dragged_to_its_place() {
    let mut h = open();
    let (from, to) = (row_of(&mut h, "01  Kick"), row_of(&mut h, "0A  Pad"));
    h.drag((6, from), (6, to));
    assert_eq!(numbers(h.song()), [(1, "Amen"), (2, "Growl"), (3, "Pad"), (10, "Kick")]);
    assert_eq!(named(h.song()), [10, 1, 10, 3]);
    assert_eq!(h.ws.undo().as_deref(), Some("Move instrument"));
}

#[test]
fn an_instrument_is_added_for_a_machine_that_has_none() {
    let mut h = open();
    h.press(Key::Insert);
    assert!(h.shows("An instrument for which machine?") && h.shows("has 0A"));
    h.press(Key::Enter);
    let added = h.song().instrument(4).expect("the first free number");
    assert_eq!((added.name.as_str(), added.machine), ("Spare", MachineId(5)));
    assert_eq!(h.session.instrument, 4);
}

#[test]
fn without_a_machine_that_plays_notes_one_is_told_where_to_go() {
    let mut h = Harness::new(InstrumentsView::new());
    assert!(h.shows("None yet. Insert adds one"));
    h.press(Key::Insert);
    assert_eq!(h.said(), ["No machine of the song plays notes. F4 shows the machines, to add one"]);
    h.press(Key::Delete);
    h.press(Key::Down);
    h.tap(Physical::KeyZ);
    assert!(!h.fake().calls.iter().any(|call| call.starts_with("note_on")));
}

#[test]
fn removing_says_that_notes_fall_silent_and_goes_on_to_the_next() {
    let mut h = open();
    h.press(Key::Delete);
    assert_eq!(numbers(h.song()), [(2, "Amen"), (3, "Growl"), (10, "Pad")]);
    assert_eq!(h.said(), ["Removed 01 Kick; notes that name it are silent"]);
    assert_eq!(h.session.instrument, 2);
    assert_eq!(h.ws.undo().as_deref(), Some("Remove instrument 01"));
}

#[test]
fn enter_or_a_double_click_opens_the_machines_window() {
    let mut h = open();
    h.press(Key::Enter);
    assert!(h.fake().called("open_editor 1"));
    double_click_on(&mut h, "03  Growl");
    assert!(h.fake().called("open_editor 3"));
}

#[test]
fn the_machine_view_is_shown_with_the_machine_selected() {
    let mut h = open();
    h.press(Key::Down);
    ctrl(&mut h, 'g');
    assert_eq!(h.session.machine, Some(MachineId(2)));
    assert!(matches!(h.take_actions()[..], [Action::Show(Which::Machines)]));
}

#[test]
fn an_instrument_plays_higher_or_lower() {
    let mut h = open();
    for _ in 0..3 {
        h.press_with(Mods::CTRL, Key::Left);
    }
    h.press_with(Mods::CTRL, Key::Right);
    assert_eq!(h.song().instruments[0].transpose, -2);
    assert!(h.shows("-2 semitones"));
    h.ws.undo();
    assert_eq!(h.song().instruments[0].transpose, 0, "one step for all");
}

#[test]
fn a_level_mark_moves_while_the_machine_sounds_and_comes_to_rest() {
    let mut h = open();
    assert!(!h.with(|view, ctx| view.lively(ctx)));
    h.fake().levels.insert(Point::Machine { machine: MachineId(3), port: 0 }, (0.5, 0.2));
    h.now += 0.1;
    let row = row_of(&mut h, "03  Growl");
    let area = h.screen.rect_of(hum_screen::Cells::new(120, row, 40, 1));
    let audio = h.theme.audio;
    let lit = |h: &Harness<InstrumentsView>| (area.x - 200..area.right()).any(|x| h.screen.get(x, area.y + area.h / 2) == Some(audio));
    assert!(lit(&h), "{}", h.text());
    assert!(h.with(|view, ctx| view.lively(ctx)));
    h.fake().levels.clear();
    settle(&mut h);
    assert!(!lit(&h));
}

#[test]
fn a_machine_that_a_solo_cuts_off_shows_no_level() {
    let mut h = open();
    let wire = |song: &mut Song| {
        let master = song.master_id();
        [2, 3].into_iter().for_each(|id| drop(song.connect_audio(MachineId(id), master).unwrap()));
        Ok(())
    };
    h.ws.edit("Wire", wire).unwrap();
    let sounds = |h: &mut Harness<InstrumentsView>| {
        h.fake().levels.insert(Point::Machine { machine: MachineId(3), port: 0 }, (0.5, 0.2));
        for _ in 0..40 {
            h.now += 0.5;
            h.draw();
        }
        h.with(|view, ctx| view.lively(ctx))
    };
    let solo = |h: &mut Harness<InstrumentsView>, id, on| {
        h.ws.edit("Solo", |song| Ok(song.machine_mut(id).unwrap().solo = on)).unwrap();
    };
    assert!(sounds(&mut h));
    solo(&mut h, MachineId(2), true);
    assert!(h.song().silenced_by_solo().contains(&MachineId(3)));
    assert!(!sounds(&mut h), "another one is solo");
    solo(&mut h, MachineId(3), true);
    assert!(sounds(&mut h), "both are");
    solo(&mut h, MachineId(2), false);
    solo(&mut h, MachineId(3), false);
    assert!(sounds(&mut h), "none is");
}

#[test]
fn an_instrument_removed_behind_the_view_is_let_go() {
    let mut h = open();
    ctrl(&mut h, 'r');
    h.ws.edit("Clear", |song| Ok(song.instruments.clear())).unwrap();
    h.type_text("x");
    h.press(Key::Enter);
    assert_eq!(h.said().len(), 1, "it says that there is no such instrument");
    assert!(h.shows("None yet"));
}

#[test]
fn the_menu_opens_by_key_and_by_the_right_button_and_runs_what_is_chosen() {
    let mut h = open();
    h.press(Key::Esc);
    assert!(h.shows("Give it another number") && h.shows("Ctrl+N"));
    h.press(Key::Esc);
    assert!(!h.shows("Give it another number"));
    let (col, row) = h.draw().find("0A  Pad").unwrap();
    h.right_click(col, row);
    assert_eq!(h.session.instrument, 10);
    click_on(&mut h, "Remove from the list");
    assert!(h.song().instrument(10).is_none());
}

#[test]
fn a_key_of_the_program_closes_what_is_open_to_choose_from_but_no_text() {
    let mut h = open();
    let close = |h: &mut Harness<InstrumentsView>| h.with(|view, _| view.captures_keys() && view.close_menu() && !view.captures_keys());
    for open in [Key::Esc, Key::Insert] {
        h.press(open);
        assert!(close(&mut h), "{open:?}");
    }
    ctrl(&mut h, 'n');
    h.type_text("1F");
    assert!(!close(&mut h) && h.with(|view, _| view.captures_keys()), "a number that is being typed");
    h.press(Key::Enter);
    assert!(close(&mut h), "the question about the notes");
    assert_eq!(numbers(h.song())[0], (1, "Kick"));
}
