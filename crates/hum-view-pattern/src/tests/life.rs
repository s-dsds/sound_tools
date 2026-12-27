//! What may happen to the song behind the view, and the menu.

use super::*;
use crate::commands::{Command, GROUPS, TABLE};
use hum_ui::View;

#[test]
fn the_view_survives_its_pattern_being_deleted_behind_its_back() {
    let mut h = stage("00: C-4");
    let other = add_pattern(&mut h, "Two", 4, &[TrackSpec::notes("Bass", BASS, 1)], "");
    let id = h.session.pattern.unwrap();
    mark(&mut h, (1, 1, 3), (0, 0, 12));
    put(&mut h, 1, 1, Stop::Volume(1), 12);
    keys(&mut h, "Alt+H");
    h.ws.edit("Gone", |song| song.remove_pattern(id).map_err(|why| why.to_string())).unwrap();
    h.press(Key::Space);
    h.press(Key::Esc);
    h.draw();
    assert_eq!(h.session.pattern, Some(other));
    assert_eq!((at(&h).0, at(&h).1, at(&h).3), (0, 0, 3));
    assert_eq!(h.view.mark, None);
    h.ws.edit("Gone", |song| song.remove_pattern(other).map_err(|why| why.to_string())).unwrap();
    h.tap(C);
    keys(&mut h, "Ctrl+V Alt+Q");
    assert!(h.shows("This song has no pattern"));
    h.ws.undo();
    h.ws.undo();
    h.draw();
}

#[test]
fn a_track_that_goes_away_under_the_cursor_leaves_it_on_what_is_there() {
    let mut h = stage("00: C-4");
    put(&mut h, 1, 1, Stop::Effect(0, 2), 15);
    h.draw();
    let id = h.session.pattern.unwrap();
    let less = |pattern: &mut Pattern| {
        pattern.remove_track(1)?;
        pattern.resize(4)
    };
    h.ws.edit("Less", |song| song.edit_pattern(id, less).map_err(|why| why.to_string())).unwrap();
    h.type_text("1");
    assert_eq!((at(&h).0, at(&h).3), (0, 3));
    h.ws.undo();
    h.ws.undo();
    assert_eq!(text(&h), "00: C-4");
}

/// Every command, in every kind of place, in a menu's order: none may panic, and undo brings the song back.
#[test]
fn every_command_can_be_run_anywhere_without_harm() {
    let start = "00: C-4 01 40  10 | C-5\n01: D-4 01 50\n02: E-4 01 60  30 | D-5  E-5";
    let places = [(0, 0, Stop::Note, 0), (0, 0, Stop::Effect(0, 1), 15), (0, 1, Stop::Value(0), 2), (1, 1, Stop::Volume(0), 7)];
    let commands: Vec<Command> = TABLE.iter().map(|line| line.command).collect();
    let small = (640, 400);
    for place in places {
        for has_mark in [false, true] {
            for command in &commands {
                let mut h = stage(start);
                h.screen.resize(small.0, small.1);
                if has_mark {
                    keys(&mut h, "Ctrl+A");
                }
                put(&mut h, place.0, place.1, place.2, place.3);
                h.with(|view, ctx| view.run(ctx, *command));
                h.draw();
                h.press(Key::Enter);
                h.draw();
                while h.ws.undo().is_some() {}
                h.draw();
                assert_eq!(text(&h), start, "{command:?} at {place:?}");
            }
        }
    }
    // And with nothing at all to work on.
    for command in commands {
        let mut h = Harness::new(PatternView::new());
        h.with(|view, ctx| view.run(ctx, command));
        h.draw();
        h.press(Key::Enter);
        h.draw();
    }
}

#[test]
fn escape_opens_the_menu_with_every_command_and_its_key_and_enter_runs_one() {
    let mut h = stage("00: C-4");
    for (index, group) in GROUPS.into_iter().enumerate() {
        h.press(Key::Esc);
        assert!(h.view.captures_keys());
        for _ in 0..index {
            h.press(Key::Down);
        }
        h.press(Key::Right);
        let screen = h.text();
        for line in TABLE.iter().filter(|line| line.group == group) {
            assert!(screen.contains(line.label), "{} is in the menu under {group}", line.label);
        }
        h.press(Key::Esc);
        h.press(Key::Esc);
        assert!(!h.view.captures_keys());
    }
    h.press(Key::Esc);
    for _ in 0..3 {
        h.press(Key::Down);
    }
    h.press(Key::Enter);
    for _ in 0..TABLE.iter().filter(|line| line.group == "Block").position(|line| line.command == Command::Transpose(1)).unwrap() {
        h.press(Key::Down);
    }
    h.press(Key::Enter);
    assert_eq!(text(&h), "00: C#4");
}

#[test]
fn go_to_a_row_by_its_number_in_hex() {
    let mut h = stage("");
    keys(&mut h, "Ctrl+G");
    h.type_text("0f");
    h.press(Key::Enter);
    assert_eq!(at(&h).3, 15);
    keys(&mut h, "Ctrl+G");
    h.type_text("40");
    h.press(Key::Enter);
    assert_eq!(at(&h).3, 15);
    assert_eq!(h.said().last(), Some(&"There is no row \"40\": they go from 00 to 0F"));
}

#[test]
fn tab_pages_home_and_end_move_as_on_the_dos_tracker() {
    let mut h = stage_of(64, |m| vec![TrackSpec::notes("Bass", BASS, 1).value(m.bass, 0), TrackSpec::notes("Lead", LEAD, 1)], "");
    let mut go = |key: &str| {
        keys(&mut h, key);
        at(&h)
    };
    assert_eq!(go("PageDown"), (0, 0, Stop::Note, 16));
    assert_eq!(go("PageUp"), (0, 0, Stop::Note, 0));
    assert_eq!(go("Tab"), (1, 0, Stop::Note, 0));
    assert_eq!(go("Right"), (1, 0, Stop::Octave, 0));
    assert_eq!(go("Shift+Tab"), (1, 0, Stop::Note, 0));
    assert_eq!(go("Shift+Tab"), (0, 0, Stop::Note, 0));
    assert_eq!(go("End"), (0, 0, Stop::Effect(0, 2), 0));
    assert_eq!(go("End"), (0, 1, Stop::Value(1), 0));
    assert_eq!(go("End"), (1, 0, Stop::Effect(0, 2), 0));
    assert_eq!(go("End"), (1, 0, Stop::Effect(0, 2), 63));
    assert_eq!(go("Home"), (1, 0, Stop::Note, 63));
    assert_eq!(go("Ctrl+PageUp"), (1, 0, Stop::Note, 0));
    assert_eq!(go("Ctrl+PageDown"), (1, 0, Stop::Note, 63));
}

#[test]
fn a_key_of_the_program_closes_what_is_open_to_choose_from_but_no_text() {
    let mut h = stage("00: C-4");
    for open in ["Esc", "Esc Right", "Ctrl+P", "Alt+I", "Alt+H"] {
        keys(&mut h, open);
        assert!(h.view.captures_keys(), "{open} opens nothing");
        assert!(h.view.close_menu(), "{open} stays open");
        assert!(!h.view.captures_keys() && !h.view.close_menu());
    }
    // A question with two buttons is given up, and nothing is deleted.
    let id = h.session.pattern.unwrap();
    h.view.ask_delete(&h.ws.song().clone(), id, 1);
    assert!(h.view.close_menu() && !h.view.captures_keys());
    keys(&mut h, "Ctrl+L");
    h.type_text("32");
    assert!(!h.view.close_menu(), "a number that is being typed is thrown away");
    h.press(Key::Enter);
    assert_eq!(pattern(&h).rows, 32);
}
