//! Notes that sound on after the clip they began in.

mod common;

use common::*;
use hum_seq::overhangs;

#[test]
fn a_note_that_its_clip_does_not_end_is_found_with_where_it_began_and_where_it_ends() {
    let mut song = song();
    // Tracks at the same place with something written in each, so that the note goes on by any rule.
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
fn a_note_in_a_pattern_without_its_machine_is_lost() {
    let mut song = song();
    let lead = add_pattern(&mut song, 16, vec![track(1, vec![notes(16, &[(0, "C-5")])])]);
    let bass = add_pattern(&mut song, 16, vec![track(2, vec![notes(16, &[(8, "C-3")])])]);
    add_lane(&mut song, &[(lead, 0.0, 4.0, 0), (bass, 4.0, 4.0, 0)]);
    let found = overhangs(&song);
    assert_eq!(found.iter().map(|one| (one.machine, one.is_lost)).collect::<Vec<_>>(), [(LEAD, true)]);
    assert!((found[0].ended - 6.0).abs() < 0.01, "the bass ends it: {found:?}");
}
