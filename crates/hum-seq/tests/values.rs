//! Parameter columns, curves, envelopes and control cables.

mod common;

use common::*;
use hum_seq::{Player, MAX_MOVED};
use hum_song::*;
use std::sync::Arc;

const HALF: f64 = 0x8000 as f64 / 65535.0;

fn column(target: ParamTarget, given: &[(usize, u16, bool)]) -> Song {
    one_track(8, vec![values(target, 8, given)])
}

/// The song's first pattern with a curve, in rows.
fn curve(rows: u32, target: ParamTarget, given: &[(f64, f32, Shape)]) -> Song {
    let mut song = one_track(rows, vec![]);
    Arc::make_mut(&mut song.patterns[0]).curves.push(Curve { target, points: points(given) });
    song
}

#[test]
fn a_parameter_column_sets_the_plain_value_at_the_rows_time() {
    let cutoff = play(&column(at(LEAD, CUTOFF), &[(0, 0, false), (1, 0xFFFF, false), (3, 0xFFFF, false)]), 8 * ROW);
    // The same value twice is said twice: something else may have moved the parameter.
    assert_eq!(cutoff.lines(), ["0 m1 p10 = 0", "5760 m1 p10 = 1", "17280 m1 p10 = 1"]);
    let width = play(&column(at(LEAD, WIDTH), &[(2, 0x8000, false)]), 8 * ROW);
    assert_eq!(width.param(at(LEAD, WIDTH)), [(2 * ROW, 100.0 + HALF * 100.0)]);
    let mode = play(&column(at(LEAD, MODE), &[(0, 0x3000, false)]), 8 * ROW);
    assert_eq!(mode.param(at(LEAD, MODE)), [(0, 2.0)], "whole numbers only");
}

#[test]
fn a_value_that_glides_goes_straight_to_the_next_below_it_in_steps_of_64_frames() {
    let got = play(&column(at(LEAD, CUTOFF), &[(0, 0, true), (2, 0xFFFF, true)]), 8 * ROW).param(at(LEAD, CUTOFF));
    // Two rows are 180 steps. The last value has none below it and stays.
    let want: Vec<_> = (0..=180).map(|n| (n * 64, n as f64 / 180.0)).collect();
    assert_eq!(got.len(), want.len());
    assert!(got.iter().zip(&want).all(|(a, b)| a.0 == b.0 && (a.1 - b.1).abs() < 1e-12), "{got:?}");
}

#[test]
fn a_glide_ends_on_time_when_the_tempo_changes_at_one_of_its_steps() {
    let mut song = column(at(LEAD, CUTOFF), &[(0, 0, true), (3, 0xFFFF, false)]);
    // Twice as fast from beat 0.5 on, which is a step of the glide: the last of three rows takes half as long.
    let tempo = |tempo: f64| ((tempo - 20.0) / 979.0) as f32;
    let given = [(0.0, tempo(125.0), Shape::Hold), (0.5, tempo(250.0), Shape::Hold)];
    add_envelope(&mut song, EnvTarget::Param(at(MASTER, MASTER_TEMPO)), &given);
    let got = play(&song, 2 * BEAT).param(at(LEAD, CUTOFF));
    let (frame, value) = got[got.len() - 1];
    assert!((frame - (2 * ROW + ROW / 2)).abs() <= 1 && value == 1.0, "{frame} {value}");
    assert!(got.windows(2).all(|pair| pair[1].0 - pair[0].0 <= 64 && pair[1].1 > pair[0].1));
}

#[test]
fn a_glide_that_stands_still_or_moves_a_whole_number_sends_only_what_changes() {
    let still = play(&column(at(LEAD, CUTOFF), &[(0, 0x8000, true), (4, 0x8000, false)]), 8 * ROW);
    assert_eq!(still.param(at(LEAD, CUTOFF)), [(0, HALF), (4 * ROW, HALF)]);
    let steps = play(&column(at(LEAD, MODE), &[(0, 0, true), (4, 0xFFFF, false)]), 8 * ROW).param(at(LEAD, MODE));
    // The glide is at 10 before its end, where the cell says it once more.
    let want: Vec<f64> = (0..=10).chain([10]).map(f64::from).collect();
    assert_eq!(steps.iter().map(|(_, value)| *value).collect::<Vec<_>>(), want);
}

#[test]
fn a_curve_says_its_value_at_its_points_and_every_64_frames_between() {
    // The second point lies between two steps, a third of a row late: frame 7680 + 21.33.
    let target = at(LEAD, CUTOFF);
    let second = 4.0 / 3.0 + 1.0 / 270.0;
    let song = curve(4, target, &[(1.0, 0.25, Shape::Line), (second, 0.5, Shape::Hold), (2.0, 0.75, Shape::Hold), (2.5, 0.0, Shape::Line)]);
    let got = play(&song, BEAT).param(target);
    let frames: Vec<i64> = got.iter().map(|(frame, _)| *frame).collect();
    // Before its first point it stays at that one's value.
    let mut want = vec![0];
    want.extend((1..=30).map(|n| ROW + n * 64));
    want.extend([7702, 2 * ROW, 2 * ROW + ROW / 2]);
    assert_eq!(frames, want);
    assert_eq!((got[0].1, got[31].1, got[32].1, got[33].1), (0.25, 0.5, 0.75, 0.0));
    let part = 15.0 * 64.0 / (second - 1.0) / ROW as f64;
    assert!((got[15].1 - (0.25 + 0.25 * part)).abs() < 1e-12);
}

#[test]
fn a_smooth_point_eases_out_and_in() {
    let target = at(LEAD, CUTOFF);
    let got = play(&curve(4, target, &[(0.0, 0.0, Shape::Smooth), (4.0, 1.0, Shape::Line)]), BEAT).param(target);
    let value = |part: i64| got.iter().find(|(frame, _)| *frame == BEAT * part / 4).unwrap().1;
    assert_eq!([0, 1, 2, 3].map(value), [0.0, 0.15625, 0.5, 0.84375]);
}

#[test]
fn a_curve_begins_again_with_every_pass_of_its_pattern() {
    let target = at(LEAD, CUTOFF);
    let mut song = curve(4, target, &[(0.0, 1.0, Shape::Hold), (2.0, 0.0, Shape::Hold)]);
    Arc::make_mut(&mut song.lanes[0]).clips[0].length = 2.0;
    let want = [(0, 1.0), (2 * ROW, 0.0), (4 * ROW, 1.0), (6 * ROW, 0.0)];
    assert_eq!(play(&song, 2 * BEAT).param(target), want);
}

#[test]
fn an_envelope_moves_a_parameter_over_the_songs_time() {
    let target = at(LEAD, WIDTH);
    let mut song = song();
    add_envelope(&mut song, EnvTarget::Param(target), &[(1.0, 0.5, Shape::Line), (1.5, 1.0, Shape::Line)]);
    let got = play(&song, 4 * BEAT).param(target);
    assert_eq!((got[0], got[1], got.last()), ((0, 150.0), (BEAT + 64, 150.0 + 50.0 / 180.0), Some(&(BEAT * 3 / 2, 200.0))));
    assert_eq!(got.len(), 181);
}

#[test]
fn an_envelope_on_a_cable_sends_its_gain() {
    let mut song = song();
    let cable = CableId(77);
    let given = [(0.0, 0.5, Shape::Hold), (1.0, 1.0, Shape::Hold), (2.0, 0.0, Shape::Hold)];
    add_envelope(&mut song, EnvTarget::CableGain(cable), &given);
    let tape = play(&song, 3 * BEAT);
    assert_eq!(tape.gains, [(0, cable, 1.0), (BEAT, cable, 4.0), (2 * BEAT, cable, 0.0)]);
}

#[test]
fn of_three_that_move_one_parameter_the_column_wins_over_the_curve_over_the_envelope() {
    let target = at(LEAD, CUTOFF);
    let mut song = column(target, &[(0, 0x4000, true), (4, 0x8000, false)]);
    Arc::make_mut(&mut song.patterns[0]).curves.push(Curve { target, points: points(&[(0.0, 1.0, Shape::Line), (4.0, 0.9, Shape::Line)]) });
    add_envelope(&mut song, EnvTarget::Param(target), &[(0.0, 0.0, Shape::Line), (1.0, 0.1, Shape::Line)]);
    let got = play(&song, BEAT).param(target);
    // All three move at every step, and the last word is the column's.
    for three in got.chunks(3) {
        assert!(three.iter().all(|(frame, _)| *frame == three[0].0));
        assert!(three[0].1 <= 0.1 && three[1].1 >= 0.9 && (0.25..=0.5001).contains(&three[2].1), "{three:?}");
    }
    assert_eq!(got.len(), 3 * 360);
}

#[test]
fn a_control_cable_sends_the_targets_value_through_its_curve_in_the_targets_range() {
    let mut song = column(at(KNOBS, 0), &[(0, 0, false), (1, 0xFFFF, false)]);
    add_control(&mut song, at(KNOBS, 0), at(LEAD, CUTOFF), Transfer::range(1.0, 0.25));
    add_control(&mut song, at(KNOBS, 0), at(BASS, WIDTH), Transfer { points: vec![(0.0, 0.5), (1.0, 0.75)] });
    let expected = ["0 m3 p0 = 0", "0 m1 p10 = 1", "0 m2 p11 = 150", "5760 m3 p0 = 1", "5760 m1 p10 = 0.25", "5760 m2 p11 = 175"];
    assert_eq!(play(&song, BEAT).lines(), expected);

    song.cables[0].muted = true;
    assert_eq!(play(&song, BEAT).param(at(LEAD, CUTOFF)), []);
}

#[test]
fn control_cables_are_followed_for_envelopes_curves_commands_and_the_user() {
    let follower = at(BASS, CUTOFF);
    let connected = |mut song: Song, from: ParamTarget| {
        add_control(&mut song, from, follower, Transfer::identity());
        song
    };
    let mut envelope = song();
    add_envelope(&mut envelope, EnvTarget::Param(at(KNOBS, 1)), &[(0.0, 0.5, Shape::Hold)]);
    let songs = [
        connected(envelope, at(KNOBS, 1)),
        connected(curve(4, at(KNOBS, 1), &[(0.0, 0.5, Shape::Hold)]), at(KNOBS, 1)),
        connected(one_column(&[(0, "V40")]), at(MASTER, MASTER_VOLUME)),
        connected(one_column(&[(0, "C-5 O80")]), at(LEAD, OFFSET)),
    ];
    for song in &songs {
        assert_eq!(play(song, ROW).param(follower), [(0, 0.5)]);
    }

    let mut player = Player::new(plan(&songs[0]), RATE);
    let mut tape = Tape::default();
    player.set_param(at(KNOBS, 1), 0.75, &mut tape);
    assert_eq!(tape.lines(), ["0 m3 p1 = 0.75", "0 m2 p10 = 0.75"]);
    assert!(tape.events.iter().all(|(_, _, event)| event.live));
    player.set_param(at(LEAD, 99), 12.5, &mut tape);
    assert_eq!(tape.lines()[2], "0 m1 p99 = 12.5", "a parameter the song does not know goes through as it is");
}

#[test]
fn chains_of_control_cables_are_followed_and_a_loop_is_cut_after_eight_steps() {
    let mut song = song();
    add_control(&mut song, at(KNOBS, 0), at(KNOBS, 1), Transfer::range(0.5, 1.0));
    add_control(&mut song, at(KNOBS, 1), at(KNOBS, 0), Transfer::identity());
    let mut player = Player::new(plan(&song), RATE);
    let mut tape = Tape::default();
    player.set_param(at(KNOBS, 0), 0.0, &mut tape);
    let values: Vec<f64> = [0, 1].map(|knob| tape.param(at(KNOBS, knob))).concat().iter().map(|(_, value)| *value).collect();
    // Eight steps after the first value, each two of them half as far from 1.
    assert_eq!(values, [0.0, 0.5, 0.75, 0.875, 0.9375, 0.5, 0.75, 0.875, 0.9375]);
}

#[test]
fn a_mesh_of_control_cables_ends_at_a_fixed_number_of_events() {
    let mut song = song();
    for (from, to) in (0..12).flat_map(|from| (0..12).map(move |to| (from, to))) {
        add_control(&mut song, at(KNOBS, from), at(KNOBS, to), Transfer::identity());
    }
    let mut player = Player::new(plan(&song), RATE);
    let mut tape = Tape::default();
    player.set_param(at(KNOBS, 0), 0.5, &mut tape);
    assert_eq!(tape.events.len(), MAX_MOVED);
    assert!(player.lost() > 0);
}

#[test]
fn a_target_that_the_song_does_not_have_gets_nothing() {
    let tape = play(&column(at(LEAD, 99), &[(0, 1, false)]), ROW);
    assert_eq!(tape.lines(), Vec::<String>::new());
    let tape = play(&column(at(MachineId(50), CUTOFF), &[(0, 1, false)]), ROW);
    assert_eq!(tape.lines(), Vec::<String>::new());
}

#[test]
fn a_start_in_the_middle_sets_what_is_in_force_there() {
    let mut song = one_track(
        8,
        vec![
            values(at(LEAD, CUTOFF), 8, &[(1, 0x8000, false), (6, 0, false)]),
            values(at(LEAD, WIDTH), 8, &[(0, 0, true), (4, 0xFFFF, false)]),
            values(at(LEAD, MODE), 8, &[(4, 0, false)]),
            notes(8, &[(0, "C-5"), (2, "E-5")]),
        ],
    );
    add_envelope(&mut song, EnvTarget::Param(at(BASS, CUTOFF)), &[(0.0, 0.0, Shape::Line), (1.0, 1.0, Shape::Line)]);
    let mut player = Player::new(plan(&song), RATE);
    let mut tape = Tape::default();
    player.seek(0.5);
    player.play();
    run(&mut player, &mut tape, 1, &[512]);
    // The mode has no value above row 2; the first note is not made up for.
    assert_eq!(tape.lines(), ["0 m2 p10 = 0.5", &format!("0 m1 p10 = {HALF}"), "0 m1 p11 = 150", "0 m1 on 64 1 #1"]);
}

#[test]
fn a_later_pass_starts_with_what_the_pass_before_left() {
    let target = at(LEAD, CUTOFF);
    let mut song = column(target, &[(2, 0, false), (6, 0x8000, true)]);
    Arc::make_mut(&mut song.lanes[0]).clips[0].length = 8.0;
    let mut player = Player::new(plan(&song), RATE);
    let mut tape = Tape::default();
    // Row 1 of the third pass.
    player.seek(4.25);
    player.play();
    run(&mut player, &mut tape, 2 * ROW, &[512]);
    assert_eq!(tape.param(target), [(0, HALF), (ROW, 0.0)]);
}

#[test]
fn a_muted_lanes_envelopes_rest_and_those_of_lanes_that_are_not_solo_play_on() {
    let target = at(LEAD, CUTOFF);
    let mut song = song();
    add_envelope(&mut song, EnvTarget::Param(target), &[(0.0, 0.5, Shape::Hold)]);
    add_lane(&mut song, &[]);
    Arc::make_mut(&mut song.lanes[1]).solo = true;
    assert_eq!(play(&song, ROW).param(target), [(0, 0.5)]);
    Arc::make_mut(&mut song.lanes[0]).muted = true;
    assert_eq!(play(&song, ROW).param(target), []);
}

#[test]
fn points_in_any_order_and_numbers_that_are_none_do_no_harm() {
    let target = at(LEAD, CUTOFF);
    let given = [(3.0, 0.75, Shape::Hold), (f64::NAN, 0.1, Shape::Line), (1.0, 0.25, Shape::Hold), (2.0, f32::NAN, Shape::Hold), (2.0, 7.0, Shape::Hold)];
    let got = play(&curve(4, target, &given), BEAT).param(target);
    assert_eq!(got, [(0, 0.25), (2 * ROW, 1.0), (3 * ROW, 0.75)]);
}
