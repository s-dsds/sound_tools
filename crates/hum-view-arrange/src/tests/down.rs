//! What stands where when time runs down.

use super::*;
use crate::grid::Step;

#[test]
fn clips_are_named_in_their_first_row_and_a_line_runs_down_their_length() {
    let mut bench = down();
    let text = bench.text();
    let layout = layout(&bench);
    let screen = &bench.screen;
    let (top, drums, bass, voice) = (layout.body.row, layout.slots[0].clips.col, layout.slots[1].clips.col, layout.slots[2].clips.col);
    assert_eq!(screen.text_at(drums, top, 7), "00 Beat", "{text}");
    for row in 1..3 {
        assert_eq!(screen.text_at(drums, top + row, 1), "│");
    }
    assert_eq!(screen.text_at(drums, top + 3, 1), "└");
    assert_eq!(screen.text_at(drums, top + 4, 7), "01 Fill");
    assert_eq!(screen.text_at(drums, top + 6, 2), "··");
    assert_eq!(screen.text_at(bass, top + 2, 7), "02 Line");
    assert_eq!(screen.text_at(voice, top + 1, 12), "~ voice take".replacen("~ ", "~  ", 1)[..13].trim_end().chars().take(12).collect::<String>());
    assert_eq!(screen.find("Drums"), Some((layout.slots[0].head.col + 3, layout.heads.row)));
}

#[test]
fn a_pattern_that_repeats_shows_its_number_where_it_begins_again() {
    let mut bench = down();
    bench.ws.edit("Longer", |song| edit::move_ends(song, &[C2], 8.0)).unwrap();
    bench.draw();
    let layout = layout(&bench);
    assert_eq!(bench.screen.text_at(layout.slots[0].clips.col, layout.body.row + 6, 7), "01     ");
}

#[test]
fn bars_and_beats_stand_at_the_left() {
    let mut bench = down();
    bench.view.step = Step::Beat;
    bench.draw();
    let layout = layout(&bench);
    let line = |row| bench.screen.text_at(layout.ruler.col, layout.body.row + row, 8).trim_end().to_owned();
    assert_eq!([line(0), line(1), line(4), line(5)], ["    1", "     .2", "    2", "     .2"]);
}

#[test]
fn a_row_too_long_to_show_all_that_begins_in_it_says_so() {
    let mut bench = down();
    bench.view.step = Step::Bars(8);
    assert!(bench.shows("+1"));
}

#[test]
fn the_first_digit_typed_stands_at_the_cursor() {
    let mut bench = down();
    at(&mut bench, DRUMS, 24.0);
    bench.type_text("0");
    bench.draw();
    let layout = layout(&bench);
    assert_eq!(bench.screen.text_at(layout.slots[0].clips.col, layout.body.row + 6, 2), "0_");
}

#[test]
fn the_playing_row_the_loop_and_the_songs_end_are_drawn() {
    let mut bench = down();
    bench.fake().status.playing = true;
    bench.fake().status.beat = 10.0;
    bench.ws.edit("Loop", |song| edit::set_loop(song, 8.0, 16.0)).unwrap();
    bench.draw();
    let layout = layout(&bench);
    let theme = bench.theme;
    let x = layout.body_px().x + 600;
    assert_eq!(bench.screen.get(x, layout.px_of(10.0)), Some(theme.live));
    assert_eq!(bench.screen.get(x, layout.px_of(24.0)), Some(theme.dim));
    let left = layout.px(layout.ruler).x + 1;
    assert_eq!(bench.screen.get(left, layout.px_of(12.0)), Some(theme.live));
    assert_ne!(bench.screen.get(left, layout.px_of(17.0)), Some(theme.live));
}

#[test]
fn the_songs_patterns_are_listed_beside_the_lanes() {
    let mut bench = down();
    let side = layout(&bench).side.unwrap();
    let text = bench.text();
    assert!(text.contains("02 Line"));
    let row = side.row + 2 + 2;
    assert_eq!(bench.screen.text_at(side.col + 1, row, 7), "02 Line");
    at(&mut bench, VOICE, 32.0);
    let (x, y) = bench.middle_of(side.col + 4, row);
    bench.mouse(hum_screen::input::MouseEvent::down(x, y).clicked(2));
    assert_eq!(numbers(&bench, VOICE), [2]);
}
