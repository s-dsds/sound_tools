//! Help, messages, and the first and last line.

use crate::common::*;
use hum_link::Status;
use hum_screen::input::{Key, MouseEvent};
use hum_screen::{Cells, Screen, Theme};
use hum_ui::{Action, Harness, HelpLine, Session, View};
use hum_view_misc::{status_line, top_line, HelpView, MessagesView, Top, TopSpot};

fn help() -> Harness<HelpView> {
    let mut view = HelpView::new();
    let lines = vec![
        HelpLine::new("Moving", "Up  Down", "Move by a row"),
        HelpLine::new("Blocks", "Ctrl+C", "Copy the block"),
        HelpLine::new("Moving", "Tab", "To the next track"),
    ];
    let everywhere = vec![HelpLine::new("Screens", "F2", "The pattern editor"), HelpLine::new("Playing", "F5", "Play the song")];
    view.set("Pattern", lines, everywhere);
    Harness::new(view)
}

#[test]
fn the_screens_keys_stand_left_and_those_for_everywhere_right() {
    let mut h = help();
    assert!(h.shows("Keys: Pattern"));
    let (left, first) = h.draw().find("Move by a row").unwrap();
    let (right, _) = h.draw().find("The pattern editor").unwrap();
    assert!(left < 100 && right > 100);
    assert_eq!(row_of(&mut h, "To the next track"), first + 1, "a group that comes in pieces stands together");
    let keys = h.draw().find("Ctrl+C").unwrap();
    assert_eq!(keys.1, row_of(&mut h, "Copy the block"));
    assert_eq!(h.draw().find_all("Moving").len(), 1);
}

#[test]
fn typing_leaves_only_the_lines_that_have_the_words() {
    let mut h = help();
    h.type_text("track next");
    assert!(h.shows("To the next track") && !h.shows("Move by a row") && !h.shows("The pattern editor"));
    h.press(Key::Esc);
    assert!(h.shows("Move by a row"), "Escape forgets the words first");
    h.type_text("xyz");
    assert!(h.shows("No key and no command has that"));
    h.press(Key::Esc);
    h.press(Key::Esc);
    assert!(matches!(h.take_actions()[..], [Action::Back]));
}

#[test]
fn a_long_table_scrolls_and_loses_no_line() {
    let mut view = HelpView::new();
    let line = |i: usize| HelpLine::new(&format!("Group {}", i / 10), "F1", &format!("Command {i:03}."));
    view.set("Long", (0..200).map(line).collect(), vec![HelpLine::new("All", "F2", "The last of all")]);
    let mut h = Harness::sized(view, 1280, 480);
    let mut seen = std::collections::HashSet::new();
    for _ in 0..40 {
        let text = h.text();
        seen.extend((0..200).filter(|i| text.contains(&format!("Command {i:03}."))));
        h.press(Key::PageDown);
    }
    assert_eq!(seen.len(), 200);
    assert!(h.shows("The last of all"));
    h.press(Key::Home);
    assert!(h.shows("Command 000."));
    let (x, y) = h.middle_of(10, 10);
    h.mouse(MouseEvent::wheel(x, y, -10.0));
    assert!(!h.shows("Command 000."), "the wheel scrolls");
}

#[test]
fn long_keys_and_long_words_go_on_below_and_are_never_cut() {
    let mut view = HelpView::new();
    let line = HelpLine::new("Moving", "Up  Down  PgUp  PgDn  Home  End", "Choose the instrument that notes are typed with, in every screen");
    let next = HelpLine::new("Moving", "Esc", "Go back");
    view.set("Song", vec![line, next], vec![HelpLine::new("All", "F1", "Help")]);
    for (width, height) in [(1600, 400), (1000, 400), (480, 400)] {
        let mut h = Harness::sized(std::mem::take(&mut view), width, height);
        let text = h.text();
        assert!(!text.contains('…'), "{text}");
        for word in ["Home", "End", "notes", "typed", "screen", "Go back", "Help"] {
            assert!(text.contains(word), "{word}\n{text}");
        }
        view = h.view;
    }
}

#[test]
fn the_right_button_opens_a_menu_in_help_and_messages() {
    let mut h = help();
    h.right_click(20, 20);
    click_on(&mut h, "Go back");
    assert!(matches!(h.take_actions()[..], [Action::Back]));
}

fn messages() -> Harness<MessagesView> {
    let mut view = MessagesView::new();
    view.push(1.0, "Song opened");
    view.push(2.0, "Undo: Transpose");
    view.push(3.0, "Undo: Transpose");
    Harness::new(view)
}

#[test]
fn everything_said_is_listed_with_its_time_and_repeats_are_counted() {
    let mut h = messages();
    assert!(h.shows("2 messages") && h.shows("Undo: Transpose  (2 times)"));
    let row = row_of(&mut h, "Song opened");
    let line = h.text().lines().nth(row as usize).unwrap().to_owned();
    let time = line.trim_start().split(' ').next().unwrap();
    assert!(time.len() == 8 && time.matches(':').count() == 2, "{line}");
    let accent = h.theme.accent;
    assert_eq!(ground(&mut h, "(2 times)"), accent, "one is on the latest");
}

#[test]
fn the_chosen_message_stands_below_with_all_its_words() {
    let mut h = messages();
    let words = "word ".repeat(100) + "end";
    h.view.push(4.0, &words);
    h.now = 5.0;
    assert!(h.shows("end") && h.shows("1.00 s ago"), "{}", h.text());
    h.press(Key::Home);
    h.view.push(6.0, "news");
    let accent = h.theme.accent;
    assert_eq!(ground(&mut h, "Song opened"), accent, "news do not take one away from what one reads");
    ctrl(&mut h, 'l');
    assert!(h.shows("Nothing was said yet"));
    h.press(Key::Esc);
    assert!(matches!(h.take_actions()[..], [Action::Back]));
}

#[test]
fn thousands_of_messages_are_kept_within_bounds() {
    let mut h = messages();
    for i in 0..5000 {
        h.view.push(i as f64, &format!("message {i}"));
    }
    assert!(h.shows("message 4999") && !h.shows("5002 messages"));
}

fn line(cols: i32, change: impl FnOnce(&mut Status, &mut Session, &mut bool)) -> (Screen, String) {
    let mut screen = Screen::new(cols * 8, 48);
    let song = band();
    let (mut status, mut session, mut dirty) = (Status { running: true, ..Status::default() }, Session::default(), false);
    change(&mut status, &mut session, &mut dirty);
    let top = Top { view: "Pattern", song: &song, name: &song.title, dirty, status: &status, session: &session, level: (0.5, 2.0) };
    top_line(&mut screen, &Theme::AMBER, Cells::new(0, 0, cols, 1), &top);
    let text = screen.text_at(0, 0, cols);
    (screen, text)
}

#[test]
fn the_top_line_says_everything_about_the_song_and_where_it_plays() {
    let (screen, text) = line(200, |status, session, dirty| {
        (status.playing, status.beat, status.tempo, status.load) = (true, 9.5, 174.0, 0.12);
        (session.instrument, session.octave, session.step, session.record, *dirty) = (3, 5, 2, true, true);
    });
    for words in ["HUM", "Warehouse 91 not saved", "Pattern", "▶", "Song 003.2.03", "Tempo 174.00", "Octave 5", "Step 2", "Instrument 03 Growl", "● Rec", "Follow", "12%"] {
        assert!(text.contains(words), "{words}\n{text}");
    }
    let record = Theme::AMBER.record;
    let mark = text.chars().position(|ch| ch == '●').unwrap() as i32;
    assert_eq!(screen.cell(mark, 0).unwrap().fg, record);
    assert!((0..16).any(|y| (0..1600).any(|x| screen.get(x, y) == Some(record))), "the right side is over");
    let (screen, text) = line(200, |_, _, _| {});
    let mark = text.chars().position(|ch| ch == '●').unwrap() as i32;
    assert_eq!(screen.cell(mark, 0).unwrap().fg, Theme::AMBER.faint, "not recording");
    assert!(text.contains("■") && text.contains("Song 001.1.01") && !text.contains("not saved"));
}

#[test]
fn the_top_line_answers_where_its_marks_stand_for_the_mouse() {
    for cols in [200, 128, 90] {
        let mut screen = Screen::new(cols * 8, 48);
        let (song, status, session) = (band(), Status { running: true, ..Status::default() }, Session::default());
        let top = Top { view: "Pattern", song: &song, name: &song.title, dirty: false, status: &status, session: &session, level: (0.0, 0.0) };
        let spots = top_line(&mut screen, &Theme::AMBER, Cells::new(0, 0, cols, 1), &top);
        for (spot, word) in [(TopSpot::Record, "● Rec"), (TopSpot::Follow, "Follow")] {
            let at = spots.iter().find(|(_, other)| *other == spot).map(|(cells, _)| (cells.col, cells.row));
            assert_eq!(at, screen.find(word), "{word} in {cols} columns");
        }
    }
}

#[test]
fn a_pattern_on_its_own_is_told_from_the_song() {
    let (_, text) = line(200, |status, _, _| {
        (status.playing, status.beat, status.pattern) = (true, 40.0, Some((hum_song::PatternId(50), 6.4)));
    });
    assert!(text.contains("Pattern 001.2.03"), "{text}");
}

#[test]
fn nothing_in_the_top_line_moves_while_the_song_plays() {
    let at = |beat| line(200, |status, _, _| (status.playing, status.beat) = (true, beat)).1.find("Tempo");
    assert_eq!(at(0.0), at(3999.75));
}

#[test]
fn a_smaller_window_has_shorter_words_for_the_numbers_that_say_nothing_alone() {
    let (_, text) = line(128, |_, session, _| (session.instrument, session.octave, session.step) = (3, 5, 2));
    for words in ["Pattern", "Oct 5", "Step 2", "03 Growl", "● Rec", "Follow"] {
        assert!(text.contains(words), "{words}\n{text}");
    }
}

#[test]
fn a_narrow_top_line_keeps_the_song_and_its_place() {
    for cols in [100, 80, 60, 40, 20, 5, 0] {
        let (_, text) = line(cols, |_, _, dirty| *dirty = true);
        if cols >= 60 {
            assert!(text.contains("001.1.01") && text.contains("Ware"), "{cols}: {text}");
        }
        if cols >= 80 {
            assert!((text.contains(" *") || text.contains(" not saved")) && text.contains("125.00"), "{cols}: {text}");
        }
    }
}

#[test]
fn without_a_sound_card_the_top_line_says_so() {
    let (_, text) = line(160, |status, _, _| status.running = false);
    assert!(text.contains("no sound"));
}

#[test]
fn a_message_stands_bright_and_then_grows_dim() {
    let theme = Theme::AMBER;
    let show = |age| {
        let mut screen = Screen::new(800, 16);
        status_line(&mut screen, &theme, Cells::new(0, 0, 100, 1), Some(("Undo: Transpose", age)), "F1 help");
        assert_eq!(screen.find("Undo: Transpose"), Some((1, 0)));
        assert!(screen.find("F1 help").is_some());
        screen.cell(1, 0).unwrap().fg
    };
    assert_eq!([show(0.0), show(3.9)], [theme.text; 2]);
    assert_eq!([show(6.0), show(600.0)], [theme.dim; 2]);
    let between = show(4.7);
    assert!(between != theme.text && between != theme.dim);
}

#[test]
fn a_long_message_takes_the_place_of_the_hint_and_is_cut() {
    let mut screen = Screen::new(320, 16);
    let long = "This folder cannot be read because the disk is asleep";
    status_line(&mut screen, &Theme::AMBER, Cells::new(0, 0, 40, 1), Some((long, 0.0)), "F1 help");
    let text = screen.text_at(0, 0, 40);
    assert!(text.trim_end().ends_with('…') && !text.contains("F1"), "{text}");
    status_line(&mut screen, &Theme::AMBER, Cells::new(0, 0, 40, 1), None, "F1 help");
    assert!(screen.text_at(0, 0, 40).contains("F1 help"));
}

#[test]
fn help_lists_its_own_keys() {
    let h = help();
    assert!(h.view.help().iter().any(|line| line.keys == "Esc"));
}
