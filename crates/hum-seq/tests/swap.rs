//! A new plan while the song plays.

mod common;

use common::*;
use hum_seq::{Expression, Plan, Player};
use hum_song::*;
use std::sync::Arc;

/// Plays `song` for some frames, changes it, and plays on. What is written down is what comes after the change.
fn edit(song: &Song, before: i64, change: impl FnOnce(&mut Song), after: i64) -> (Player, Tape) {
    let first = plan(song);
    let mut player = Player::new(first.clone(), RATE);
    let mut tape = Tape::default();
    player.play();
    run(&mut player, &mut tape, before, &[512]);
    tape.clear();
    let mut song = song.clone();
    change(&mut song);
    let old = player.swap_plan(Arc::new(Plan::compile(&song, Some(&first))));
    assert!(Arc::ptr_eq(&old, &first), "the old plan comes back to be dropped elsewhere");
    run(&mut player, &mut tape, after, &[512]);
    (player, tape)
}

#[test]
fn swapping_in_the_same_song_changes_nothing_at_any_place() {
    let mut song = big::song();
    let first = plan(&song);
    let mut alone = (Player::new(first.clone(), 44_100.0), Tape::default());
    let mut swapped = (Player::new(first.clone(), 44_100.0), Tape::default());
    let mut patterns = 0;
    for (player, _) in [&mut alone, &mut swapped] {
        player.play();
    }
    for n in 0..4000 {
        run(&mut alone.0, &mut alone.1, 211, &[211]);
        // Every other time with patterns and lanes that are equal, but not the same.
        if n % 2 == 0 {
            song.patterns = song.patterns.iter().map(|p| Arc::new((**p).clone())).collect();
            song.lanes = song.lanes.iter().map(|l| Arc::new((**l).clone())).collect();
            patterns += 1;
        }
        let new = Arc::new(Plan::compile(&song, Some(swapped.0.plan())));
        swapped.0.swap_plan(new);
        run(&mut swapped.0, &mut swapped.1, 211, &[211]);
    }
    let differs = alone.1.events.iter().zip(&swapped.1.events).position(|(a, b)| a != b);
    assert_eq!(differs.map(|n| (alone.1.lines()[n].clone(), swapped.1.lines()[n].clone())), None);
    assert_eq!((alone.1.events.len(), alone.1.gains), (swapped.1.events.len(), swapped.1.gains));
    assert!(patterns == 2000 && alone.1.events.len() > 5000);
}

#[test]
fn a_note_whose_cell_is_deleted_is_released_and_the_others_sound_on() {
    let columns = vec![notes(8, &[(0, "C-5")]), notes(8, &[(0, "E-5"), (2, "G-5")])];
    let song = one_track(8, columns);
    let (_, tape) = edit(&song, 1000, |song| set_cell(song, 0, 0, 0, ""), 2 * ROW);
    assert_eq!(tape.lines(), ["1000 m1 off 60 #1", "11520 m1 off 64 #2", "11520 m1 on 67 1 #3"]);
    // Another key is another note; another volume is not.
    let (_, tape) = edit(&song, 1000, |song| set_cell(song, 0, 0, 0, "D-5"), ROW);
    assert_eq!(tape.lines(), ["1000 m1 off 60 #1"]);
    let (_, tape) = edit(&song, 1000, |song| set_cell(song, 0, 0, 0, "C-5 v20 D04"), ROW);
    assert_eq!(tape.lines(), Vec::<String>::new());
}

#[test]
fn notes_are_released_when_their_lane_clip_or_track_is_muted_or_removed() {
    let song = one_column(&[(0, "C-5")]);
    let edits: [fn(&mut Song); 9] = [
        |song| Arc::make_mut(&mut song.lanes[0]).muted = true,
        |song| Arc::make_mut(&mut song.lanes[0]).clips[0].muted = true,
        |song| Arc::make_mut(&mut song.patterns[0]).tracks[0].muted = true,
        |song| Arc::make_mut(&mut song.lanes[0]).clips.clear(),
        |song| song.lanes.clear(),
        |song| song.patterns.clear(),
        |song| Arc::make_mut(&mut song.patterns[0]).tracks.clear(),
        // Moved away from under the playhead, and another lane made solo.
        |song| Arc::make_mut(&mut song.lanes[0]).clips[0].start = 10.0,
        |song| {
            let lane = add_lane(song, &[]);
            song.lane_mut(lane).unwrap().solo = true;
        },
    ];
    for (n, change) in edits.into_iter().enumerate() {
        let (player, tape) = edit(&song, 1000, change, 2 * ROW);
        assert_eq!(tape.lines(), ["1000 m1 off 60 #1"], "edit {n}");
        assert!(player.is_playing());
    }
}

#[test]
fn a_note_that_came_from_the_clip_before_is_released_when_that_clip_goes() {
    let mut song = one_column(&[(7, "C-5")]);
    let rest = add_pattern(&mut song, 8, vec![track(1, vec![notes(8, &[])])]);
    let clip = Clip { id: ClipId(500), start: 2.0, length: 2.0, muted: false, content: ClipContent::Pattern { pattern: rest, first_row: 0 } };
    Arc::make_mut(&mut song.lanes[0]).clips.push(clip);
    let there = 2 * BEAT + 1000;
    let (_, tape) = edit(&song, there, |song| song.title = "x".into(), ROW);
    assert_eq!(tape.lines(), Vec::<String>::new());
    let (_, tape) = edit(&song, there, |song| drop(Arc::make_mut(&mut song.lanes[0]).clips.remove(0)), ROW);
    assert_eq!(tape.lines(), [format!("{there} m1 off 60 #1")]);
}

#[test]
fn an_edit_further_down_is_played_and_the_row_that_plays_goes_on() {
    let song = one_column(&[(0, "C-5 D04"), (1, "D-5")]);
    let change = |song: &mut Song| {
        set_cell(song, 0, 0, 1, "E-5 d80");
        set_cell(song, 0, 0, 0, "C-5");
    };
    let (_, tape) = edit(&song, 2000, change, 2 * ROW);
    // The slide of the row goes on to its end.
    assert_eq!(tape.expression(Expression::Volume), [(2880, 0.8125), (3840, 0.75), (4800, 0.6875)]);
    assert_eq!(tape.note_lines(), ["8640 m1 off 60 #1", "8640 m1 on 64 1 #2"]);
}

#[test]
fn an_edit_of_the_value_in_force_is_heard_at_once_and_others_send_nothing() {
    let column = |value| values(at(LEAD, CUTOFF), 8, &[(0, value, false), (6, 0, false)]);
    let mut song = one_track(8, vec![column(0x8000)]);
    add_envelope(&mut song, EnvTarget::Param(at(LEAD, WIDTH)), &[(0.0, 0.5, Shape::Hold)]);
    let (_, tape) = edit(&song, 2000, |song| Arc::make_mut(&mut song.patterns[0]).tracks[0].columns[0] = column(0xFFFF), ROW);
    assert_eq!(tape.lines(), ["2000 m1 p10 = 1"]);
    let raise = |song: &mut Song| Arc::make_mut(&mut song.lanes[0]).envelopes[0].points[0].value = 0.75;
    let (_, tape) = edit(&song, 2000, raise, ROW);
    assert_eq!(tape.lines(), ["2000 m1 p11 = 175"]);
    let add = |song: &mut Song| Arc::make_mut(&mut song.patterns[0]).tracks[0].columns.push(notes(8, &[]));
    let (_, tape) = edit(&song, 2000, add, ROW);
    assert_eq!(tape.lines(), Vec::<String>::new());
}

#[test]
fn a_clip_put_under_the_playhead_joins_in() {
    let song = one_column(&[]);
    let change = |song: &mut Song| {
        let columns = vec![notes(8, &[(0, "C-5"), (1, "D-5")]), values(at(BASS, CUTOFF), 8, &[(0, 0xFFFF, false)])];
        let pattern = add_pattern(song, 8, vec![track(2, columns)]);
        add_lane(song, &[(pattern, 0.0, 2.0, 0)]);
    };
    let (_, tape) = edit(&song, 1000, change, ROW);
    assert_eq!(tape.lines(), ["1000 m2 p10 = 1", "5760 m2 on 74 1 #1"]);
}

#[test]
fn a_new_tempo_volume_or_loop_of_the_song_is_taken_over_and_else_what_was_set_stays() {
    let mut song = one_column(&[(0, "T96")]);
    (song.loop_start, song.loop_end) = (1.0, 2.0);
    let set = |song: &mut Song, param: u32, value| song.machine_mut(MASTER).unwrap().params[param as usize].value = value;
    let (player, tape) = edit(&song, 1000, |song| song.title = "x".into(), 100);
    assert_eq!((player.transport().tempo, tape.events.len()), (150.0, 0));
    let change = |song: &mut Song| {
        set(song, MASTER_TEMPO, 100.0);
        set(song, MASTER_VOLUME, 0.5);
        song.loop_on = true;
    };
    let (player, tape) = edit(&song, 1000, change, 100);
    assert_eq!(tape.lines(), ["1000 m0 p1 = 100", "1000 m0 p0 = 0.5"]);
    assert_eq!((player.transport().tempo, player.transport().loop_range.map(|l| l.end_beats)), (100.0, Some(2.0)));
    // While stopped nothing is sent, and it is known at once.
    let mut player = Player::new(plan(&song), RATE);
    set(&mut song, MASTER_TEMPO, 90.0);
    player.swap_plan(plan(&song));
    assert_eq!(player.transport().tempo, 90.0);
}

#[test]
fn a_pattern_that_plays_by_itself_follows_its_edits_and_ends_when_it_is_deleted() {
    let mut song = one_column(&[(0, "C-5"), (2, "D-5")]);
    let id = song.patterns[0].id;
    let mut player = Player::new(plan(&song), RATE);
    let mut tape = Tape::default();
    player.play_pattern(id, 0, true);
    run(&mut player, &mut tape, 1000, &[512]);
    set_cell(&mut song, 0, 0, 2, "E-5");
    player.swap_plan(plan(&song));
    run(&mut player, &mut tape, 2 * ROW, &[512]);
    assert_eq!(tape.lines(), ["0 m1 on 60 1 #1", "11520 m1 off 60 #1", "11520 m1 on 64 1 #2"]);
    song.patterns.clear();
    player.swap_plan(plan(&song));
    run(&mut player, &mut tape, ROW, &[512]);
    assert_eq!(tape.lines()[3..], ["12520 m1 off 64 #2"]);
    assert!(!player.is_playing());
}

#[test]
fn a_plan_put_in_before_the_first_segment_is_the_one_that_plays() {
    let mut player = Player::new(plan(&one_column(&[(0, "C-5")])), RATE);
    let mut tape = Tape::default();
    player.play();
    player.swap_plan(plan(&one_column(&[(0, "D-5")])));
    run(&mut player, &mut tape, 100, &[64]);
    assert_eq!(tape.lines(), ["0 m1 on 62 1 #1"]);
}
