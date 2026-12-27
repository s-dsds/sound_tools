//! The effect commands, in the order of the table in `docs/design/hum.md`. Frames are exact.

mod common;

use common::*;
use hum_seq::Expression;
use hum_song::{MASTER_TEMPO, MASTER_VOLUME};
use std::f64::consts::TAU;

type Moves = Vec<(i64, f64)>;

fn hear(given: &[(usize, &str)], expression: Expression) -> Moves {
    play(&one_column(given), 8 * ROW).expression(expression)
}

fn volumes(given: &[(usize, &str)]) -> Moves {
    hear(given, Expression::Volume)
}

fn tunings(given: &[(usize, &str)]) -> Moves {
    hear(given, Expression::Tuning)
}

fn pans(given: &[(usize, &str)]) -> Moves {
    hear(given, Expression::Pan)
}

fn note_lines(given: &[(usize, &str)]) -> Vec<String> {
    play(&one_column(given), 8 * ROW).note_lines()
}

/// The ticks of a row but the first, with a value for each.
fn ticks(row: i64, value: impl Fn(f64) -> f64) -> Moves {
    (1..6).map(|tick| (row * ROW + tick * TICK, value(tick as f64))).collect()
}

fn close(got: Moves, want: Moves) {
    let same = got.len() == want.len() && got.iter().zip(&want).all(|(a, b)| a.0 == b.0 && (a.1 - b.1).abs() < 1e-12);
    assert!(same, "\n got {got:?}\nwant {want:?}");
}

/// A sine that goes around in `length` steps, at a step.
fn wave(step: f64, length: f64) -> f64 {
    (TAU * step / length).sin()
}

#[test]
fn d_slides_the_volume_on_every_tick_but_the_first() {
    let down = ticks(0, |t| 1.0 - t * 8.0 / 64.0);
    let up = ticks(1, |t| 0.375 + t * 4.0 / 64.0);
    assert_eq!(volumes(&[(0, "C-5 D08"), (1, "D40")]), [down, up].concat());
}

#[test]
fn d_with_an_f_moves_the_volume_once_at_the_rows_start() {
    assert_eq!(volumes(&[(0, "C-5 DF8"), (1, "D2F"), (2, "D34")]), [(0, 0.875), (ROW, 0.90625)]);
}

#[test]
fn volume_slides_end_at_silence_and_at_full_level_and_00_repeats_the_last() {
    let down = ticks(0, |t| (1.0 - t * 15.0 / 64.0).max(0.0));
    let up = ticks(2, |t| t * 11.0 / 64.0);
    // Row 1 slides on at silence, row 3 from 55/64 to the top in one tick.
    let got = volumes(&[(0, "C-5 D0F"), (1, "D00"), (2, "DB0"), (3, "D00")]);
    assert_eq!(got, [down, up, vec![(3 * ROW + TICK, 1.0)]].concat());
}

#[test]
fn e_and_f_slide_the_pitch_by_sixteenths_of_a_semitone() {
    let down = ticks(0, |t| -t * 0.75);
    let up = ticks(1, |t| -3.75 + t * 0.125);
    // They share their memory, and what a slide did stays.
    let up_again = ticks(3, |t| -3.125 + t * 0.125);
    assert_eq!(tunings(&[(0, "C-5 E0C"), (1, "F02"), (3, "F00")]), [down, up, up_again].concat());
}

#[test]
fn fine_and_extra_fine_pitch_slides_move_once() {
    let given = [(0, "C-5 FF8"), (1, "FE8"), (2, "EF2"), (3, "EE1")];
    assert_eq!(tunings(&given), [(0, 0.5), (ROW, 0.625), (2 * ROW, 0.5), (3 * ROW, 0.484375)]);
}

#[test]
fn g_slides_the_sounding_note_to_the_new_one_and_does_not_start_it() {
    let given = [(0, "C-5"), (1, "E-5 G10"), (2, "G00"), (3, "B-4 G18"), (4, "G00")];
    let to_e = vec![(ROW + TICK, 1.0), (ROW + 2 * TICK, 2.0), (ROW + 3 * TICK, 3.0), (ROW + 4 * TICK, 4.0)];
    // 1.5 semitones a tick, and not past the goal.
    let to_b = vec![(3 * ROW + TICK, 2.5), (3 * ROW + 2 * TICK, 1.0), (3 * ROW + 3 * TICK, -0.5), (3 * ROW + 4 * TICK, -1.0)];
    assert_eq!(tunings(&given), [to_e, to_b].concat());
    assert_eq!(note_lines(&given), ["0 m1 on 60 1 #1"]);
}

#[test]
fn g_starts_the_note_if_none_sounds() {
    assert_eq!(note_lines(&[(1, "E-5 G10")]), ["5760 m1 on 64 1 #1"]);
}

#[test]
fn g_with_a_volume_sets_the_level_of_the_sounding_note() {
    assert_eq!(volumes(&[(0, "C-5"), (1, "E-5 v00 G10")]), [(ROW, 0.0)]);
}

#[test]
fn h_is_a_vibrato_that_goes_on_over_rows_and_ends_with_them() {
    // Around in 64 / 8 ticks, a quarter of a semitone deep.
    let first = ticks(0, |t| wave(t, 8.0) / 4.0);
    let start = vec![(ROW, wave(6.0, 8.0) / 4.0)];
    let second = ticks(1, |t| wave(t + 6.0, 8.0) / 4.0);
    let end = vec![(2 * ROW, 0.0)];
    close(tunings(&[(0, "C-5 H84"), (1, "H00")]), [first, start, second, end].concat());
}

#[test]
fn u_is_a_vibrato_a_quarter_as_deep() {
    close(tunings(&[(0, "C-5 U84")]), [ticks(0, |t| wave(t, 8.0) / 16.0), vec![(ROW, 0.0)]].concat());
}

#[test]
fn speed_and_depth_of_a_vibrato_are_remembered_apart() {
    // The second row takes the speed of the first and is twice as deep.
    let first = ticks(0, |t| wave(t, 8.0) / 4.0);
    let start = vec![(ROW, wave(6.0, 8.0) / 2.0)];
    let second = ticks(1, |t| wave(t + 6.0, 8.0) / 2.0);
    close(tunings(&[(0, "C-5 H84"), (1, "H08")]), [first, start, second, vec![(2 * ROW, 0.0)]].concat());
}

#[test]
fn a_new_note_begins_the_vibrato_from_the_start() {
    let row = |row| [ticks(row, |t| wave(t, 8.0) / 4.0), vec![((row + 1) * ROW, 0.0)]].concat();
    let got = tunings(&[(0, "C-5 H84"), (1, "C-5 H84")]);
    // The end of the first is not sent: the note is over by then.
    close(got, [row(0)[..5].to_vec(), row(1)].concat());
}

#[test]
fn j_plays_the_note_and_two_above_it_tick_by_tick() {
    let one = |row: i64| (1..6).map(move |t| (row * ROW + t * TICK, [0.0, 4.0, 7.0][t as usize % 3]));
    let want: Moves = one(0).chain([(ROW, 0.0)]).chain(one(1)).chain([(2 * ROW, 0.0)]).collect();
    assert_eq!(tunings(&[(0, "C-5 J47"), (1, "J00")]), want);
}

#[test]
fn k_goes_on_with_the_vibrato_and_slides_the_volume() {
    let given = [(0, "C-5 H84"), (1, "K04"), (2, "K00")];
    assert_eq!(volumes(&given), [ticks(1, |t| 1.0 - t / 16.0), ticks(2, |t| 0.6875 - t / 16.0)].concat());
    let tuning = tunings(&given);
    assert_eq!(tuning.len(), 5 + 6 + 6 + 1);
    close(tuning[5..11].to_vec(), (6..12).map(|t| (t * TICK, wave(t as f64, 8.0) / 4.0)).collect());
}

#[test]
fn l_goes_on_with_the_slide_to_a_note_and_slides_the_volume() {
    let given = [(0, "C-5"), (1, "C-6 G08"), (2, "L02")];
    assert_eq!(volumes(&given), ticks(2, |t| 1.0 - t / 32.0));
    assert_eq!(tunings(&given), [ticks(1, |t| t / 2.0), ticks(2, |t| 2.5 + t / 2.0)].concat());
    assert_eq!(note_lines(&given).len(), 1);
}

#[test]
fn i_lets_the_note_through_for_x_ticks_and_not_for_y() {
    let off = |tick: i64| (tick * TICK, 0.0);
    let on = |tick: i64| (tick * TICK, 1.0);
    // On for 3, off for 2, over the border of the row, and on again when the command ends.
    assert_eq!(volumes(&[(0, "C-5 I32"), (1, "I00")]), [off(3), on(5), off(8), on(10)]);
    assert_eq!(volumes(&[(0, "C-5 I15")]), [off(1), on(6)]);
}

#[test]
fn m_and_n_set_and_slide_a_volume_that_stays_with_the_column() {
    let given = [(0, "C-5 M20"), (1, "N80"), (2, "C-5"), (3, "NF8"), (4, "M41")];
    let slide = ticks(1, |t| (0.5 + t / 8.0).min(1.0));
    // Tick 5 finds it at its top. The next note is loud already, and 41 is no volume.
    assert_eq!(volumes(&given), [vec![(0, 0.5)], slide[..4].to_vec(), vec![(3 * ROW, 0.875)]].concat());
    let given = [(0, "M20"), (1, "C-5 v3F"), (2, "v7F")];
    assert_eq!(volumes(&given), [(ROW, 0.5), (2 * ROW, 127.0 / 63.0 / 2.0)], "times the volume of the note");
}

#[test]
fn o_sets_the_offset_before_the_note_and_takes_it_back_before_the_next() {
    let lines = play(&one_column(&[(0, "C-5 O80"), (1, "O40"), (2, "C-5"), (3, "C-5")]), 4 * ROW).lines();
    let expected = [
        "0 m1 p13 = 0.5",
        "0 m1 on 60 1 #1",
        "11520 m1 p13 = 0",
        "11520 m1 off 60 #1",
        "11520 m1 on 60 1 #2",
        "17280 m1 off 60 #2",
        "17280 m1 on 60 1 #3",
    ];
    assert_eq!(lines, expected);
    // Not back and forth between two notes that both have one.
    let tape = play(&one_column(&[(0, "C-5 O80"), (1, "C-5 O40")]), 4 * ROW);
    assert_eq!(tape.param(at(LEAD, OFFSET)), [(0, 0.5), (ROW, 0.25)]);
}

#[test]
fn of_two_notes_at_one_frame_the_one_with_an_offset_does_not_lose_it() {
    let columns = vec![notes(8, &[(0, "C-5 O40"), (1, "C-5 O80")]), notes(8, &[(0, "E-5"), (1, "E-5")])];
    let tape = play(&one_track(8, columns), 2 * ROW);
    assert_eq!(tape.param(at(LEAD, OFFSET)), [(0, 0.25), (ROW, 0.0), (ROW, 0.5)]);
}

#[test]
fn p_and_x_move_and_set_the_pan() {
    let given = [(0, "C-5 X00"), (1, "P08"), (2, "P20"), (3, "XFF"), (4, "P4F"), (5, "PF2"), (6, "X80")];
    let right = ticks(1, |t| t / 8.0);
    let left = ticks(2, |t| 0.625 - t / 32.0);
    let once = vec![(3 * ROW, 1.0), (4 * ROW, 0.9375), (5 * ROW, 0.96875), (6 * ROW, 0.5)];
    assert_eq!(pans(&given), [vec![(0, 0.0)], right, left, once].concat());
}

#[test]
fn q_starts_the_note_again_every_y_ticks_and_changes_its_volume_by_x() {
    let given = [(0, "C-5 Q74"), (1, "Q00"), (2, "")];
    let expected = [
        "0 m1 on 60 1 #1",
        "3840 m1 off 60 #1",
        "3840 m1 on 60 0.5 #2",
        "7680 m1 off 60 #2",
        "7680 m1 on 60 0.25 #3",
    ];
    assert_eq!(note_lines(&given), expected);
    // On a note that sounds already the first comes after y ticks.
    assert_eq!(note_lines(&[(0, "C-5"), (1, "Q05")])[1..], ["10560 m1 off 60 #1", "10560 m1 on 60 1 #2"]);
}

#[test]
fn a_note_started_again_keeps_its_pitch() {
    let got = tunings(&[(0, "C-5 FF8"), (1, "Q05")]);
    assert_eq!(got, [(0, 0.5), (ROW + 5 * TICK, 0.5)]);
}

#[test]
fn r_is_a_tremolo_that_does_not_go_above_full_level() {
    let swell = |t: f64| (0.875 + wave(t, 8.0) / 4.0).min(1.0);
    let at = |t: i64| (ROW + t * TICK, swell(t as f64));
    // Ticks 2 and 3 are at the top already.
    close(volumes(&[(0, "C-5 DF8"), (1, "R88")]), vec![(0, 0.875), at(1), at(4), at(5), (2 * ROW, 0.875)]);
}

#[test]
fn sc_cuts_the_note_after_x_ticks() {
    assert_eq!(note_lines(&[(0, "C-5 SC3")]), ["0 m1 on 60 1 #1", "2880 m1 cut 60 #1"]);
    assert_eq!(note_lines(&[(0, "C-5 SC0")]), ["0 m1 on 60 1 #1", "960 m1 cut 60 #1"]);
    assert_eq!(note_lines(&[(0, "C-5 SC6")]), ["0 m1 on 60 1 #1"], "a row has ticks 0 to 5");
}

#[test]
fn sd_starts_the_note_after_x_ticks_and_the_one_before_sounds_until_then() {
    let given = [(0, "C-5"), (1, "E-5 v3F SD2"), (2, "G-5 SD6")];
    let velocity = 63.0 / 127.0;
    let start = format!("7680 m1 on 64 {velocity} #2");
    assert_eq!(note_lines(&given), ["0 m1 on 60 1 #1", "7680 m1 off 60 #1", &start]);
}

#[test]
fn t_sets_the_tempo_from_20_on() {
    // 150 quarter notes per minute: 4800 frames a row.
    let tape = play(&one_column(&[(0, "T96"), (1, "C-5"), (2, "T1F"), (3, "T00")]), 5 * ROW);
    assert_eq!(tape.lines()[..2], ["0 m0 p1 = 150", "4800 m1 on 60 1 #1"]);
    let tempo: Vec<f64> = tape.param(at(MASTER, MASTER_TEMPO)).iter().map(|(_, tempo)| *tempo).collect();
    assert_eq!(tempo[1..], [165.0, 180.0, 195.0, 210.0, 225.0, 240.0, 255.0, 270.0, 285.0, 300.0]);
}

#[test]
fn t_below_20_slides_the_tempo_on_every_tick_but_the_first() {
    let tape = play(&one_column(&[(0, "T05"), (1, "C-5")]), 2 * ROW);
    let tempo = tape.param(at(MASTER, MASTER_TEMPO));
    // The first tick is still played at 125, the second at 120.
    assert_eq!(tempo[..3], [(960, 120.0), (1960, 115.0), (3004, 110.0)]);
    assert_eq!(tempo.len(), 5);
    // 960 + 1000 + 120000 / 115 + ... frames
    let row: f64 = [125.0, 120.0, 115.0, 110.0, 105.0, 100.0].iter().map(|tempo| 120_000.0 / tempo).sum();
    let note = tape.lines().last().unwrap().clone();
    assert!(note.ends_with("on 60 1 #1") && note.starts_with(&format!("{} ", row.ceil())), "{note} {row}");
}

#[test]
fn v_and_w_set_and_slide_the_master_volume() {
    let tape = play(&one_column(&[(0, "V40"), (1, "W08"), (2, "WF8"), (3, "V81"), (4, "V80")]), 8 * ROW);
    let slide = ticks(1, |t| 0.5 - t / 16.0);
    let expected = [vec![(0, 0.5)], slide, vec![(2 * ROW, 0.125), (4 * ROW, 1.0)]].concat();
    assert_eq!(tape.param(at(MASTER, MASTER_VOLUME)), expected);
}

#[test]
fn y_swings_the_pan() {
    // Around in 256 / 8 ticks, a quarter of the way deep.
    close(pans(&[(0, "C-5 Y88")]), [ticks(0, |t| 0.5 + wave(t, 32.0) / 4.0), vec![(ROW, 0.5)]].concat());
}

#[test]
fn z_sets_the_free_parameter_of_the_instrument() {
    let tape = play(&one_column(&[(0, "Z40"), (1, "C-5 i2 Z7F")]), 2 * ROW);
    assert_eq!(tape.lines(), ["0 m1 p14 = 64", "5760 m2 p14 = 127", "5760 m2 on 72 1 #1"]);
}

#[test]
fn two_commands_in_one_cell_both_act() {
    let given = [(0, "C-5 D04 E10")];
    assert_eq!(volumes(&given), ticks(0, |t| 1.0 - t / 16.0));
    assert_eq!(tunings(&given), ticks(0, |t| -t));
    assert_eq!(volumes(&[(0, "C-5 D04 D02")]), ticks(0, |t| 1.0 - t * 6.0 / 64.0));
}

#[test]
fn effects_of_a_delayed_cell_count_their_ticks_from_it_and_end_with_the_row() {
    // Half a row late: ticks 1 and 2 are still in the row, tick 3 would be the next row's start.
    let half = ROW / 2;
    assert_eq!(volumes(&[(0, "C-5 d80 D08")]), [(half + TICK, 0.875), (half + 2 * TICK, 0.75)]);
}

#[test]
fn unknown_commands_and_commands_without_a_note_do_nothing() {
    let given = [(0, "D04 H84"), (1, "C-5 A03 B01"), (2, "C10 S83"), (3, "=== "), (4, "Q01 J47")];
    let tape = play(&one_column(&given), 8 * ROW);
    assert_eq!(tape.lines(), ["5760 m1 on 60 1 #1", "17280 m1 off 60 #1"]);
}
