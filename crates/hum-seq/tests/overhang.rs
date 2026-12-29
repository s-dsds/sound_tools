//! Notes that sound on after the clip they began in.

mod common;

use common::*;
use hum_seq::overhangs;

#[test]
fn a_note_that_its_clip_does_not_end_is_found_with_where_it_began_and_where_it_ends() {
    let mut song = song();
    let pick_up = add_pattern(&mut song, 16, vec![track(1, vec![notes(16, &[(0, "C-5"), (4, "==="), (14, "E-5")])])]);
    let same = add_pattern(&mut song, 16, vec![track(1, vec![notes(16, &[])])]);
    let end = add_pattern(&mut song, 16, vec![track(1, vec![notes(16, &[(8, "G-5"), (12, "===")])])]);
    add_lane(&mut song, &[(pick_up, 0.0, 4.0, 0), (same, 4.0, 8.0, 0), (end, 12.0, 4.0, 0)]);
    let found = overhangs(&song);
    assert_eq!(found.len(), 1, "{found:?}");
    let one = &found[0];
    assert_eq!((one.machine, one.pattern, one.track, one.column, one.row, one.key), (LEAD, pick_up, 0, 0, 14, 64));
    assert!(!one.is_lost && (one.began - 3.5).abs() < 0.01 && one.left == 4.0 && (one.ended - 14.0).abs() < 0.01, "{one:?}");
}

#[test]
fn a_note_that_nothing_follows_or_that_the_next_clip_ends_at_once_hangs_over_nothing() {
    let mut song = song();
    let open = add_pattern(&mut song, 16, vec![track(1, vec![notes(16, &[(0, "C-5")])])]);
    // The same again begins its first note where the clip ends; after a gap the notes are released.
    add_lane(&mut song, &[(open, 0.0, 4.0, 0), (open, 4.0, 4.0, 0), (open, 12.0, 4.0, 0)]);
    assert_eq!(overhangs(&song), []);
    // A clip that repeats its pattern has it for as long as it lasts.
    let once = add_pattern(&mut song, 16, vec![track(2, vec![notes(16, &[(0, "C-5")])])]);
    add_lane(&mut song, &[(once, 0.0, 16.0, 0)]);
    assert_eq!(overhangs(&song), []);
}

#[test]
fn a_note_ends_with_its_clip_if_no_column_after_it_could_end_it_and_goes_on_where_its_machine_stands() {
    let mut song = song();
    let lead = add_pattern(&mut song, 16, vec![track(1, vec![notes(16, &[(0, "C-5")])])]);
    // Something is written for the bass, but not in the column with the numbers of the lead's.
    let bass = add_pattern(&mut song, 16, vec![track(2, vec![notes(16, &[]), notes(16, &[(8, "C-3")])])]);
    add_lane(&mut song, &[(lead, 0.0, 4.0, 0), (bass, 4.0, 4.0, 0)]);
    assert_eq!(overhangs(&song), []);
    // The lead stands in the second track now, and says nothing for ten beats.
    let both = add_pattern(&mut song, 64, vec![track(2, vec![notes(64, &[])]), track(1, vec![notes(64, &[(40, "===")])])]);
    add_lane(&mut song, &[(lead, 16.0, 4.0, 0), (both, 20.0, 16.0, 0)]);
    let found = overhangs(&song);
    assert!(found.len() == 1 && !found[0].is_lost && (found[0].ended - 30.0).abs() < 0.01, "{found:?}");
}

#[test]
fn a_note_in_a_pattern_without_its_machine_is_lost() {
    let mut song = song();
    let lead = add_pattern(&mut song, 16, vec![track(1, vec![notes(16, &[(0, "C-5")])])]);
    let bass = add_pattern(&mut song, 16, vec![track(2, vec![notes(16, &[(8, "C-3")])])]);
    add_lane(&mut song, &[(lead, 0.0, 4.0, 0), (bass, 4.0, 4.0, 0)]);
    let found = overhangs(&song);
    assert_eq!(found.iter().map(|one| (one.machine, one.is_lost)).collect::<Vec<_>>(), [(LEAD, true)]);
    assert!((found[0].ended - 6.0).abs() < 0.01, "the bass ends it: {found:?}");
}

#[test]
fn a_note_off_in_a_column_where_nothing_sounds_changes_nothing_that_is_sent() {
    let song_with = |second: &[(usize, &str)]| {
        let mut song = song();
        let one = add_pattern(&mut song, 16, vec![track(1, vec![notes(16, &[(0, "C-5 v40"), (12, "===")]), notes(16, &[(2, "E-5 H48"), (6, "===")])])]);
        let two = add_pattern(&mut song, 16, vec![track(1, vec![notes(16, &[(0, "===")]), notes(16, second)]), track(2, vec![notes(16, &[(1, "C-3")])])]);
        add_lane(&mut song, &[(one, 0.0, 4.0, 0), (two, 4.0, 4.0, 0), (one, 8.0, 4.0, 0)]);
        play(&song, 13 * BEAT).lines()
    };
    assert_eq!(song_with(&[(0, "==="), (1, "=== d40"), (8, "G-5"), (12, "===")]), song_with(&[(8, "G-5"), (12, "===")]));
    assert_eq!(song_with(&[(0, "===")]), song_with(&[]));
}

#[test]
fn a_chord_goes_on_into_the_next_pattern_until_every_column_has_its_note_off() {
    let ends = |second: &[(usize, &str)]| {
        let mut song = song();
        let chord = add_pattern(&mut song, 16, vec![track(1, vec![notes(16, &[(12, "C-5")]), notes(16, &[(12, "E-5")])])]);
        let next = add_pattern(&mut song, 16, vec![track(1, vec![notes(16, &[(0, "===")]), notes(16, second)])]);
        add_lane(&mut song, &[(chord, 0.0, 4.0, 0), (next, 4.0, 4.0, 0)]);
        let lines = play(&song, 9 * BEAT).lines();
        lines.into_iter().filter(|line| line.contains(" off ")).collect::<Vec<_>>()
    };
    assert_eq!(ends(&[(8, "G-5"), (9, "===")])[..2], ["92160 m1 off 60 #1", "138240 m1 off 64 #2"], "the upper note hangs for two beats");
    assert_eq!(ends(&[(0, "==="), (8, "G-5"), (9, "===")])[..2], ["92160 m1 off 60 #1", "92160 m1 off 64 #2"]);
}

#[test]
fn a_late_note_off_in_an_empty_column_keeps_the_note_of_another_machine_until_there() {
    // The bass has no column in the second pattern. What is written in the column with its numbers takes its note over.
    let ended = |second: &[(usize, &str)]| {
        let mut song = song();
        let bass = add_pattern(&mut song, 16, vec![track(2, vec![notes(16, &[]), notes(16, &[(12, "C-3")])])]);
        let lead = add_pattern(&mut song, 16, vec![track(1, vec![notes(16, &[(0, "===")]), notes(16, second)])]);
        add_lane(&mut song, &[(bass, 0.0, 4.0, 0), (lead, 4.0, 4.0, 0)]);
        play(&song, 9 * BEAT).events.last().map(|event| event.0 / ROW)
    };
    assert_eq!([ended(&[]), ended(&[(0, "===")]), ended(&[(4, "===")])], [Some(16), Some(16), Some(20)]);
}

#[test]
fn a_note_ends_with_its_clip_if_the_next_pattern_has_no_column_with_its_numbers_even_if_its_machine_has_another_there() {
    let ended = |next: Vec<hum_song::Track>| {
        let mut song = song();
        let chord = add_pattern(&mut song, 16, vec![track(1, vec![notes(16, &[(0, "C-5")]), notes(16, &[(0, "E-5")])])]);
        let next = add_pattern(&mut song, 16, next);
        add_lane(&mut song, &[(chord, 0.0, 4.0, 0), (next, 4.0, 4.0, 0)]);
        let lines = play(&song, 9 * BEAT).lines();
        lines.into_iter().filter(|line| line.contains(" off ")).collect::<Vec<_>>()
    };
    // The second note of the chord has no second column to go on in; the first sounds until the note-off.
    assert_eq!(ended(vec![track(1, vec![notes(16, &[(8, "===")])])]), ["92160 m1 off 64 #2", "138240 m1 off 60 #1"]);
    assert_eq!(ended(vec![track(1, vec![notes(16, &[(8, "===")]), notes(16, &[(8, "===")])])]), ["138240 m1 off 60 #1", "138240 m1 off 64 #2"]);
}
