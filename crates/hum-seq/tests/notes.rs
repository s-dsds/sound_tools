//! Clips, notes, and who can be heard.

mod common;

use common::*;
use hum_seq::{Event, EventKind, Expression, MachineId, Plan, Player};
use hum_song::*;
use std::sync::Arc;

#[test]
fn a_clip_plays_its_pattern_from_its_first_row_and_again_from_the_top_while_it_lasts() {
    let mut song = song();
    let pattern = add_pattern(&mut song, 4, vec![track(1, vec![notes(4, &[(0, "C-5"), (2, "E-5")])])]);
    // From beat 1, six rows long, beginning at row 2: rows 2 3 0 1 2 3.
    add_lane(&mut song, &[(pattern, 1.0, 1.5, 2)]);
    let expected = [
        "23040 m1 on 64 1 #1",
        "34560 m1 off 64 #1",
        "34560 m1 on 60 1 #2",
        "46080 m1 off 60 #2",
        "46080 m1 on 64 1 #3",
        "57600 m1 off 64 #3",
    ];
    assert_eq!(play(&song, 4 * BEAT).lines(), expected);
}

#[test]
fn clips_may_stand_in_any_order() {
    let mut song = song();
    let pattern = add_pattern(&mut song, 4, vec![track(1, vec![notes(4, &[(0, "C-5")])])]);
    add_lane(&mut song, &[(pattern, 2.0, 0.5, 0), (pattern, 0.0, 0.5, 0), (pattern, 1.0, 0.5, 0)]);
    let starts: Vec<i64> = play(&song, 3 * BEAT).events.iter().step_by(2).map(|event| event.0).collect();
    assert_eq!(starts, [0, BEAT, 2 * BEAT]);
}

#[test]
fn rows_follow_the_patterns_own_rows_per_beat_or_else_the_songs() {
    let mut song = one_column(&[(3, "C-5")]);
    song.lpb = 8;
    assert_eq!(play(&song, BEAT).lines()[0], "8640 m1 on 60 1 #1");
    Arc::make_mut(&mut song.patterns[0]).lpb = 3;
    assert_eq!(play(&song, 2 * BEAT).lines()[0], "23040 m1 on 60 1 #1");
}

#[test]
fn a_note_goes_to_the_instrument_of_its_cell_or_the_last_one_named_or_the_tracks() {
    let given = [(0, "C-5"), (1, "C-5 i2"), (2, "C-5"), (3, "i1"), (4, "C-5")];
    let expected = [
        "0 m1 on 60 1 #1",
        "5760 m1 off 60 #1",
        "5760 m2 on 72 1 #2",
        "11520 m2 off 72 #2",
        "11520 m2 on 72 1 #3",
        "23040 m2 off 72 #3",
        "23040 m1 on 60 1 #4",
    ];
    assert_eq!(play(&one_column(&given), 5 * ROW).lines(), expected);
}

#[test]
fn a_note_without_an_instrument_ends_the_one_before_it_and_starts_none() {
    let song = one_column(&[(0, "C-5"), (1, "C-5 i9")]);
    assert_eq!(play(&song, 2 * ROW).lines(), ["0 m1 on 60 1 #1", "5760 m1 off 60 #1"]);
}

#[test]
fn a_note_that_the_transpose_puts_off_the_keyboard_is_not_played() {
    let mut song = one_column(&[(0, "B-9 i2")]);
    assert_eq!(play(&song, ROW).lines(), Vec::<String>::new());
    song.instruments[1].transpose = 8;
    assert_eq!(play(&song, ROW).lines(), ["0 m2 on 127 1 #1"]);
}

#[test]
fn a_note_ends_the_one_of_its_own_column_only() {
    let columns = vec![notes(8, &[(0, "C-5"), (1, "D-5")]), notes(8, &[(0, "E-5")])];
    let expected = ["0 m1 on 60 1 #1", "0 m1 on 64 1 #2", "5760 m1 off 60 #1", "5760 m1 on 62 1 #3"];
    assert_eq!(play(&one_track(8, columns), 2 * ROW).lines(), expected);
}

#[test]
fn off_releases_and_cut_chokes_and_fade_releases() {
    let song = one_column(&[(0, "C-5"), (1, "==="), (2, "C-5"), (3, "^^^"), (4, "C-5"), (5, "~~~"), (6, "===")]);
    let expected = [
        "0 m1 on 60 1 #1",
        "5760 m1 off 60 #1",
        "11520 m1 on 60 1 #2",
        "17280 m1 cut 60 #2",
        "23040 m1 on 60 1 #3",
        "28800 m1 off 60 #3",
    ];
    assert_eq!(play(&song, 8 * ROW).lines(), expected);
}

#[test]
fn volume_is_the_velocity_of_a_note_and_alone_the_level_of_the_sounding_one() {
    let half = 63.0 / 127.0;
    let song = one_column(&[(0, "C-5 v7F"), (1, "v3F"), (2, "C-5 v3F"), (3, "v7F"), (4, "v3F")]);
    let tape = play(&song, 6 * ROW);
    assert_eq!(tape.note_lines()[0], "0 m1 on 60 1 #1");
    assert_eq!(tape.note_lines()[2], format!("11520 m1 on 60 {half} #2"));
    // Relative to the velocity the note began with.
    let expected = [(ROW, half), (3 * ROW, 1.0 / half), (4 * ROW, 1.0)];
    assert_eq!(tape.expression(Expression::Volume), expected);
}

#[test]
fn pan_moves_the_sounding_note_and_stays_for_later_ones() {
    let song = one_column(&[(0, "C-5 p20"), (1, "p80"), (2, "C-5"), (3, "p40"), (4, "C-5")]);
    let tape = play(&song, 6 * ROW);
    assert_eq!(tape.expression(Expression::Pan), [(0, 0.25), (ROW, 1.0), (2 * ROW, 1.0), (3 * ROW, 0.5)]);
    assert_eq!(tape.lines()[1], "0 m1 Pan 0.25 60 #1", "after the note it is for");
}

#[test]
fn the_delay_column_moves_a_cell_later_by_parts_of_a_row() {
    let song = one_column(&[(0, "C-5 d40"), (1, "v00 d80 "), (2, "=== dFF")]);
    let expected = ["1440 m1 on 60 1 #1", "8640 m1 Volume 0 60 #1", "17258 m1 off 60 #1"];
    assert_eq!(play(&song, 8 * ROW).lines(), expected);
}

#[test]
fn every_note_has_its_own_id_and_its_expressions_carry_it_with_the_key() {
    let columns = vec![notes(8, &[(0, "C-5 p00"), (2, "C-5 v10")]), notes(8, &[(0, "C-5"), (1, "p00")])];
    let tape = play(&one_track(8, columns), 9 * ROW);
    let mut started = Vec::new();
    let mut expressions = 0;
    for (_, _, event) in &tape.events {
        match event.kind {
            EventKind::NoteOn { note, .. } => {
                assert!(note.id > 0 && !started.contains(&note), "{note:?} again");
                started.push(note);
            }
            EventKind::NoteExpression { note, .. } | EventKind::NoteOff { note, .. } => {
                assert!(started.contains(&note), "{note:?} never started");
                expressions += 1;
            }
            _ => {}
        }
    }
    // Two pans at once, one pan kept by a later note, three releases.
    assert_eq!((started.len(), expressions), (3, 6));
}

#[test]
fn one_pattern_plays_several_machines() {
    let mut song = song();
    let tracks = vec![track(1, vec![notes(4, &[(0, "C-5")])]), track(2, vec![notes(4, &[(0, "C-3"), (1, "D-3 i1")])])];
    let pattern = add_pattern(&mut song, 4, tracks);
    add_lane(&mut song, &[(pattern, 0.0, 1.0, 0)]);
    let expected = ["0 m1 on 60 1 #1", "0 m2 on 48 1 #2", "5760 m2 off 48 #2", "5760 m1 on 38 1 #3"];
    assert_eq!(play(&song, 2 * ROW).lines(), expected);
}

/// Two lanes, each with a note of its own.
fn two_lanes() -> Song {
    let mut song = song();
    for note in ["C-5", "E-5"] {
        let pattern = add_pattern(&mut song, 4, vec![track(1, vec![notes(4, &[(0, note)])])]);
        add_lane(&mut song, &[(pattern, 0.0, 1.0, 0)]);
    }
    song
}

fn keys(song: &Song) -> Vec<i16> {
    let key = |(_, _, event): &(i64, MachineId, Event)| match event.kind {
        EventKind::NoteOn { note, .. } => Some(note.key),
        _ => None,
    };
    play(song, BEAT).events.iter().filter_map(key).collect()
}

#[test]
fn muted_lanes_clips_and_tracks_are_silent() {
    let song = two_lanes();
    assert_eq!(keys(&song), [60, 64]);

    let mut muted = song.clone();
    Arc::make_mut(&mut muted.lanes[0]).muted = true;
    assert_eq!(keys(&muted), [64]);

    let mut muted = song.clone();
    Arc::make_mut(&mut muted.lanes[1]).clips[0].muted = true;
    assert_eq!(keys(&muted), [60]);

    let mut muted = song.clone();
    Arc::make_mut(&mut muted.patterns[0]).tracks[0].muted = true;
    assert_eq!(keys(&muted), [64]);
}

#[test]
fn if_a_lane_is_solo_only_solo_lanes_play() {
    let mut song = two_lanes();
    Arc::make_mut(&mut song.lanes[1]).solo = true;
    assert_eq!(keys(&song), [64]);
    Arc::make_mut(&mut song.lanes[0]).solo = true;
    assert_eq!(keys(&song), [60, 64]);
    Arc::make_mut(&mut song.lanes[0]).muted = true;
    assert_eq!(keys(&song), [64], "a muted lane is silent even if it is solo");
}

#[test]
fn a_clip_that_nothing_follows_releases_its_notes_where_it_ends() {
    let mut song = song();
    let pattern = add_pattern(&mut song, 4, vec![track(1, vec![notes(4, &[(0, "C-5"), (2, "C-5 d80")])])]);
    // Cut off in the middle of row 2, before the delayed note.
    add_lane(&mut song, &[(pattern, 0.0, 0.6, 0), (pattern, 1.0, 0.25, 1)]);
    assert_eq!(play(&song, 2 * BEAT).lines(), ["0 m1 on 60 1 #1", "13824 m1 off 60 #1"]);
}

#[test]
fn a_note_sounds_on_into_the_clip_that_touches_and_ends_with_the_next_note_there() {
    let mut song = song();
    let first = add_pattern(&mut song, 4, vec![track(1, vec![notes(4, &[(3, "C-5 i2 v40")])])]);
    let second = add_pattern(&mut song, 4, vec![track(1, vec![notes(4, &[(1, "E-5")])])]);
    add_lane(&mut song, &[(first, 0.0, 1.0, 0), (second, 1.0, 1.0, 0)]);
    let velocity = 64.0 / 127.0;
    let expected = [
        format!("17280 m2 on 72 {velocity} #1"),
        "28800 m2 off 72 #1".into(),
        // The other pattern does not know the instrument that was named in the first.
        "28800 m1 on 64 1 #2".into(),
        "46080 m1 off 64 #2".into(),
    ];
    assert_eq!(play(&song, 3 * BEAT).lines(), expected);

    // On another lane it is another voice.
    let clip = Arc::make_mut(&mut song.lanes[0]).clips.pop().unwrap();
    add_lane(&mut song, &[]);
    Arc::make_mut(&mut song.lanes[1]).clips.push(clip);
    assert_eq!(play(&song, 3 * BEAT).lines()[1], "23040 m2 off 72 #1");
}

/// Two patterns of a beat behind each other on one lane.
fn one_after_the_other(first: Vec<Track>, second: Vec<Track>) -> Song {
    let mut song = song();
    let first = add_pattern(&mut song, 4, first);
    let second = add_pattern(&mut song, 4, second);
    add_lane(&mut song, &[(first, 0.0, 1.0, 0), (second, 1.0, 1.0, 0)]);
    song
}

fn held(keys: &[&str]) -> Vec<Column> {
    keys.iter().map(|key| notes(4, &[(0, key)])).collect()
}

fn ends(tape: &Tape) -> Vec<String> {
    let mut ends: Vec<_> = tape.note_lines().into_iter().filter(|line| line.contains(" off ")).collect();
    ends.sort();
    ends
}

#[test]
fn a_held_note_is_ended_in_the_column_of_its_own_machine_wherever_that_stands_in_the_next_pattern() {
    let first = vec![track(1, held(&["C-5"]))];
    let second = vec![track(2, vec![notes(4, &[(3, "D-4")])]), track(1, vec![notes(4, &[(1, "===")])])];
    let tape = play(&one_after_the_other(first, second), 2 * BEAT - 1);
    assert_eq!(tape.lines(), ["0 m1 on 60 1 #1", "28800 m1 off 60 #1", "40320 m2 on 62 1 #2"]);
}

#[test]
fn a_new_note_there_ends_it_also_two_patterns_later() {
    let mut song = song();
    let late = || vec![notes(4, &[(3, "E-4")])];
    let first = add_pattern(&mut song, 4, vec![track(1, held(&["C-5"]))]);
    let between = add_pattern(&mut song, 4, vec![track(2, vec![notes(4, &[(1, "v40")])]), track(1, vec![notes(4, &[])])]);
    let last = add_pattern(&mut song, 4, vec![track(2, late()), track(2, late()), track(1, vec![notes(4, &[(0, "D-5")])])]);
    add_lane(&mut song, &[(first, 0.0, 1.0, 0), (between, 1.0, 1.0, 0), (last, 2.0, 1.0, 0)]);
    let expected = ["0 m1 on 60 1 #1", "46080 m1 off 60 #1", "46080 m1 on 62 1 #2"];
    assert_eq!(play(&song, 2 * BEAT + ROW).note_lines(), expected);
}

#[test]
fn a_held_note_ends_with_its_clip_if_nothing_in_the_next_pattern_could_end_it() {
    let first = || vec![track(1, held(&["C-5"]))];
    let next = |given: &[(usize, &str)]| one_after_the_other(first(), vec![track(2, vec![notes(4, given)])]);
    assert_eq!(play(&next(&[]), 3 * BEAT).lines(), ["0 m1 on 60 1 #1", "23040 m1 off 60 #1"]);
    // As it always was: the column with the same number may be another machine's.
    assert_eq!(play(&next(&[(1, "===")]), 3 * BEAT).lines(), ["0 m1 on 60 1 #1", "28800 m1 off 60 #1"]);
}

#[test]
fn two_tracks_of_one_machine_are_told_apart_and_parameter_columns_do_not_count() {
    let off = |row: usize| notes(4, &[(row, "===")]);
    let first = vec![track(1, held(&["C-5", "D-5"])), track(1, held(&["E-5"]))];
    let knob = values(at(LEAD, CUTOFF), 4, &[]);
    let ours = [track(1, vec![off(0), knob, off(1)]), track(1, vec![off(2)])];
    let mut second = vec![track(2, vec![off(3), off(3)]), track(2, vec![off(3)])];
    second.extend(ours);
    let tape = play(&one_after_the_other(first, second), 3 * BEAT);
    assert_eq!(ends(&tape), ["23040 m1 off 60 #1", "28800 m1 off 62 #2", "34560 m1 off 64 #3"]);
}

#[test]
fn a_note_goes_on_as_loud_and_as_high_as_it_is_into_another_pattern() {
    let mut song = song();
    let first = add_pattern(&mut song, 4, vec![track(1, vec![notes(4, &[(3, "C-5 M20 FF8")])])]);
    let second = add_pattern(&mut song, 4, vec![track(1, vec![notes(4, &[(1, "M20")])])]);
    add_lane(&mut song, &[(first, 0.0, 1.0, 0), (second, 1.0, 1.0, 0)]);
    let tape = play(&song, 2 * BEAT);
    // The volume of a column is its own: half of it was the first one's, and the second takes half again.
    assert_eq!(tape.expression(Expression::Volume), [(3 * ROW, 0.5), (5 * ROW, 0.25)]);
    assert_eq!(tape.expression(Expression::Tuning), [(3 * ROW, 0.5)]);
}

#[test]
fn a_column_keeps_its_memory_into_a_clip_of_the_same_pattern() {
    let mut song = song();
    // The slide of row 3 is repeated by row 0 of the next clip.
    let pattern = add_pattern(&mut song, 4, vec![track(1, vec![notes(4, &[(0, "D00"), (2, "C-5"), (3, "DF8")])])]);
    add_lane(&mut song, &[(pattern, 0.0, 1.0, 0), (pattern, 1.0, 1.0, 0)]);
    let tape = play(&song, BEAT + ROW);
    assert_eq!(tape.expression(Expression::Volume), [(3 * ROW, 0.875), (4 * ROW, 0.75)]);
}

#[test]
fn the_player_and_its_plan_can_go_to_other_threads() {
    fn moves<T: Send>() {}
    fn shares<T: Send + Sync>() {}
    moves::<Player>();
    shares::<Plan>();
}
