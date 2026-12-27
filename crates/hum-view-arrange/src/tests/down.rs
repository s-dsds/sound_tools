//! What stands where when time runs down.

use super::*;
use crate::grid::Step;

#[test]
fn clips_are_named_in_their_first_row_and_a_line_runs_down_their_length() {
    let mut bench = down();
    let text = bench.text();
    let layout = layout(&bench);
    let screen = &bench.screen;
    let col = |slot: usize| layout.slots[slot].clips.col;
    let (top, drums, bass, voice) = (layout.body.row, col(0), col(1), col(2));
    assert_eq!(screen.text_at(drums, top, 7), "00 Beat", "{text}");
    for row in 1..3 {
        assert_eq!(screen.text_at(drums, top + row, 1), "│");
    }
    assert_eq!(screen.text_at(drums, top + 3, 1), "└");
    assert_eq!(screen.text_at(drums, top + 4, 7), "01 Fill");
    assert_eq!(screen.text_at(drums, top + 6, 2), "··");
    assert_eq!(screen.text_at(bass, top + 2, 7), "02 Line");
    assert_eq!(screen.text_at(voice, top + 1, 13), "~  voice take");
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
    let x = layout.lanes_px().right() - 40;
    assert_eq!(bench.screen.get(x, layout.px_of(10.0)), Some(theme.live));
    let word = layout.px(layout.slots[0].clips).x;
    let through = (word..word + 8).any(|x| bench.screen.get(x, layout.px_of(10.0)) == Some(theme.live));
    assert!(!through, "it does not run through a sign");
    assert_eq!(bench.screen.get(x, layout.px_of(24.0)), Some(theme.dim));
    let left = layout.px(layout.ruler).x + 1;
    assert_eq!(bench.screen.get(left, layout.px_of(12.0)), Some(theme.live));
    assert_ne!(bench.screen.get(left, layout.px_of(17.0)), Some(theme.live));
}

#[test]
fn a_waveform_runs_down_behind_the_text_also_of_a_clip_that_is_picked() {
    let mut bench = down();
    bench.view.clicked = Some(SUNG);
    bench.draw();
    let layout = layout(&bench);
    let theme = bench.theme;
    let place = layout.px(layout.slots[2].clips);
    let lit = |beat: f64| {
        let y = layout.px_of(beat);
        (place.x + 16..place.right()).filter(|x| bench.screen.get(*x, y) == Some(theme.background.mix(theme.audio, 0.6))).count()
    };
    // Its second and its fourth second are loud, on the rows of bars 2 and 3; the first row holds the name.
    assert!(lit(6.5) == 0 && lit(8.5) < 3 && lit(10.5) > 60, "{} {} {}", lit(6.5), lit(8.5), lit(10.5));
    assert_eq!(bench.screen.get(place.right() - 2, layout.px_of(8.5)), Some(theme.selection()));
}

#[test]
fn a_block_is_filled_no_further_than_it_goes() {
    let mut bench = down();
    bench.press_with(hum_screen::input::Mods::SHIFT, hum_screen::input::Key::Down);
    bench.draw();
    let layout = layout(&bench);
    let place = layout.px(layout.slots[0].clips);
    let filled = |row: i32| [place.x, place.right() - 2].map(|x| bench.screen.get(x, place.y + row * 16) == Some(bench.theme.selection()));
    // The clip that begins in it goes on for two more rows.
    assert_eq!((filled(0)[1], filled(2), filled(3)), (true, [false; 2], [false; 2]));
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

#[test]
fn in_a_narrow_window_nothing_lies_over_what_the_title_says() {
    for width in (512..1100).step_by(8) {
        let mut bench = down();
        bench.screen.resize(width, 600);
        let text = bench.text();
        let title = text.lines().find(|line| line.contains("Arrangement")).unwrap();
        let place = title.find("time runs");
        assert!(place.is_none_or(|at| title[..at].ends_with("  ")), "{width}: {title}");
        assert!(place.is_none() || title.contains("Loop"), "{width}: {title}");
    }
}
