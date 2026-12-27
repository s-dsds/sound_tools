//! Segments, the transport, and how the song starts, stops, jumps and repeats.

mod common;

use common::*;
use hum_seq::{Player, Transport, LAST_NOTE_ID};
use hum_song::*;
use std::sync::Arc;

/// Plays the song with everything in it, cut in some way.
fn cut(sizes: &[usize]) -> Tape {
    let mut player = Player::new(plan(&big::song()), 44_100.0);
    let mut tape = Tape::default();
    player.play();
    run(&mut player, &mut tape, 44_100 * 25, sizes);
    assert_eq!(player.lost(), 0);
    tape
}

#[test]
fn the_events_of_a_song_are_the_same_however_the_time_is_cut() {
    let whole = cut(&[1 << 20]);
    // It is worth something only if everything happened, and more than once.
    let jumps = whole.segments.windows(2).filter(|pair| pair[1].1.position_beats < pair[0].1.position_beats).count();
    let tempos = whole.param(at(MASTER, MASTER_TEMPO)).len();
    assert!(jumps >= 3 && tempos > 500 && whole.events.len() > 10_000, "{jumps} {tempos} {}", whole.events.len());

    for sizes in [&[64][..], &[256], &[1000], &[1], &[1, 63, 64, 65, 7, 999, 13]] {
        let other = cut(sizes);
        let differs = whole.events.iter().zip(&other.events).position(|(a, b)| a != b);
        let show = |tape: &Tape, n: usize| tape.lines()[n.saturating_sub(3)..(n + 3).min(tape.events.len())].to_vec();
        assert!(differs.is_none(), "{sizes:?}: {:?} {:?}", show(&whole, differs.unwrap()), show(&other, differs.unwrap()));
        assert_eq!((whole.events.len(), &whole.gains), (other.events.len(), &other.gains), "{sizes:?}");
        // Where the song was cut does not change where it is.
        for (start, transport) in &whole.segments {
            if let Ok(n) = other.segments.binary_search_by_key(start, |(start, _)| *start) {
                assert_eq!(*transport, other.segments[n].1, "{sizes:?} at {start}");
            }
        }
    }
}

#[test]
fn within_a_segment_the_tempo_is_constant_and_the_next_one_begins_where_it_ends() {
    let tape = cut(&[1 << 20]);
    let mut jumps = 0;
    for pair in tape.segments.windows(2) {
        let ((start, transport), (next_start, next)) = (&pair[0], &pair[1]);
        let after = transport.after((next_start - start) as usize, 44_100.0);
        if next.position_beats < transport.position_beats {
            jumps += 1;
            // The loop's end lies in the last frame before the jump.
            let over = after.position_beats - 14.7;
            assert!(over > -1e-9 && over < transport.tempo / 60.0 / 44_100.0 + 1e-9, "{over}");
            assert!((next.position_beats - 1.3 - over).abs() < 1e-9);
        } else {
            assert!((after.position_beats - next.position_beats).abs() < 1e-9, "{transport:?} {next:?}");
            assert!((after.position_seconds - next.position_seconds).abs() < 1e-9);
        }
    }
    assert!(jumps >= 3);
    // A tempo that was sent is that of the segment which begins at its frame.
    let mut sent = tape.param(at(MASTER, MASTER_TEMPO));
    sent.reverse();
    sent.dedup_by_key(|(frame, _)| *frame);
    assert!(sent.len() > 500);
    for (frame, tempo) in sent {
        let n = tape.segments.binary_search_by_key(&frame, |(start, _)| *start).expect("a segment begins at the change");
        assert_eq!(tape.segments[n].1.tempo, tempo);
    }
}

#[test]
fn a_segment_covers_all_it_is_asked_for_unless_something_changes() {
    let mut player = Player::new(plan(&one_column(&[(0, "C-5 D04"), (2, "T96")])), RATE);
    let mut tape = Tape::default();
    assert_eq!(player.segment(500, &mut tape).frames, 500, "stopped");
    assert!(tape.events.is_empty() && !player.is_playing());
    player.play();
    assert_eq!(player.segment(1 << 20, &mut tape).frames, 2 * ROW as usize);
    assert_eq!(player.segment(1 << 20, &mut tape).frames, 1 << 20);
    assert_eq!(player.segment(0, &mut tape).frames, 1, "at least one");
}

#[test]
fn the_transport_knows_tempo_beats_seconds_and_bars() {
    let mut song = one_column(&[(4, "T3C")]);
    song.beats_per_bar = 3;
    (song.loop_start, song.loop_end) = (6.0, 12.0);
    let mut player = Player::new(plan(&song), RATE);
    let mut tape = Tape::default();
    player.play();
    run(&mut player, &mut tape, BEAT, &[4096]);
    let at_change = player.segment(1000, &mut tape);
    // 60 per minute from beat 1 on, which came after 0.48 seconds.
    let expected = Transport {
        playing: true,
        recording: false,
        tempo: 60.0,
        time_signature: (3, 4),
        position_beats: 1.0,
        position_seconds: 0.48,
        bar_start_beats: 0.0,
        bar_number: 0,
        loop_range: None,
    };
    assert_eq!(at_change.transport, expected);
    run(&mut player, &mut tape, 2 * 48_000 - 1000, &[333]);
    let bar = player.transport();
    assert_eq!((bar.position_beats, bar.bar_start_beats, bar.bar_number), (3.0, 3.0, 1));
    player.set_loop(Some((6.0, 12.0)));
    let range = player.transport().loop_range.unwrap();
    assert_eq!((range.start_beats, range.end_beats, range.start_seconds, range.end_seconds), (6.0, 12.0, 6.0, 12.0));
}

#[test]
fn stop_releases_every_note_and_keeps_the_place() {
    let columns = vec![notes(8, &[(0, "C-5 O80"), (2, "D-5")]), notes(8, &[(0, "E-5 i2")])];
    let mut player = Player::new(plan(&one_track(8, columns)), RATE);
    let mut tape = Tape::default();
    player.play();
    run(&mut player, &mut tape, ROW + 100, &[256]);
    tape.clear();
    player.stop(&mut tape);
    // The offset goes back too: the next note may be played by hand.
    assert_eq!(tape.lines(), ["5860 m1 p13 = 0", "5860 m1 off 60 #1", "5860 m2 off 76 #2"]);
    tape.clear();
    let there = player.transport().position_beats;
    assert!(!player.is_playing() && (there - 5860.0 / BEAT as f64).abs() < 1e-12);
    run(&mut player, &mut tape, 1000, &[256]);
    assert_eq!((tape.lines(), player.transport().position_beats), (vec![], there));
    // On from there: the note of row 2 comes 5660 frames later.
    player.play();
    run(&mut player, &mut tape, ROW, &[256]);
    assert_eq!(tape.lines(), [format!("{} m1 on 62 1 #3", 6860 + 5660)]);
}

#[test]
fn a_song_stopped_just_before_a_row_plays_that_row_when_it_goes_on() {
    // Rows of 5760.92 frames, so that a row lies between two frames.
    let mut song = one_column(&[(1, "C-5")]);
    song.machine_mut(MASTER).unwrap().params[MASTER_TEMPO as usize].value = 124.98;
    let mut player = Player::new(plan(&song), RATE);
    let mut tape = Tape::default();
    player.play();
    run(&mut player, &mut tape, 5761, &[5761]);
    player.stop(&mut tape);
    player.play();
    run(&mut player, &mut tape, 10, &[10]);
    assert_eq!(tape.lines(), ["5761 m1 on 60 1 #1"]);
}

#[test]
fn a_seek_releases_the_notes_and_goes_on_from_the_beat() {
    let mut player = Player::new(plan(&one_column(&[(0, "C-5"), (3, "D-5"), (4, "E-5"), (5, "F-5")])), RATE);
    let mut tape = Tape::default();
    player.play();
    run(&mut player, &mut tape, 1000, &[256]);
    player.seek(1.0);
    assert_eq!(player.transport().position_beats, 1.0);
    run(&mut player, &mut tape, ROW + 1, &[256]);
    let expected = ["0 m1 on 60 1 #1", "1000 m1 off 60 #1", "1000 m1 on 64 1 #2", "6760 m1 off 64 #2", "6760 m1 on 65 1 #3"];
    assert_eq!(tape.lines(), expected);
}

#[test]
fn a_loop_releases_the_notes_at_its_end_and_begins_again() {
    let mut song = one_column(&[(1, "C-5"), (3, "D-5"), (4, "E-5")]);
    (song.loop_on, song.loop_start, song.loop_end) = (true, 0.25, 1.0);
    let expected = [
        "5760 m1 on 60 1 #1",
        "17280 m1 off 60 #1",
        "17280 m1 on 62 1 #2",
        "23040 m1 off 62 #2",
        "23040 m1 on 60 1 #3",
        "34560 m1 off 60 #3",
        "34560 m1 on 62 1 #4",
    ];
    assert_eq!(play(&song, 40_000).lines(), expected);
}

#[test]
fn a_loop_set_while_playing_counts_from_its_next_end() {
    let mut player = Player::new(plan(&one_column(&[(0, "C-5"), (2, "D-5"), (4, "E-5"), (6, "F-5")])), RATE);
    let mut tape = Tape::default();
    player.play();
    run(&mut player, &mut tape, 100, &[100]);
    player.set_loop(Some((0.5, 1.0)));
    run(&mut player, &mut tape, BEAT, &[512]);
    assert_eq!(player.transport().position_beats, 0.5 + 100.0 / BEAT as f64);
    // Already behind its end: the song plays on.
    player.set_loop(Some((0.0, 0.25)));
    run(&mut player, &mut tape, BEAT, &[512]);
    assert_eq!(player.transport().position_beats, 1.5 + 100.0 / BEAT as f64);
    // Too short, and turned around.
    for range in [(1.6, 1.601), (4.0, 2.0)] {
        player.set_loop(Some(range));
        assert_eq!(player.transport().loop_range, None);
    }
}

#[test]
fn a_loop_of_a_broken_number_of_frames_does_not_drift() {
    let mut song = one_column(&[(0, "C-5")]);
    song.machine_mut(MASTER).unwrap().params[MASTER_TEMPO as usize].value = 133.7;
    (song.loop_on, song.loop_start, song.loop_end) = (true, 0.0, 0.25);
    let per_loop = 48_000.0 * 60.0 / 133.7 / 4.0;
    let tape = play(&song, (per_loop * 500.5) as i64);
    let starts: Vec<i64> = tape.events.iter().filter(|(_, _, e)| matches!(e.kind, hum_seq::EventKind::NoteOn { .. })).map(|e| e.0).collect();
    let expected: Vec<i64> = (0..=500).map(|n| (f64::from(n) * per_loop - 1e-4).ceil() as i64).collect();
    assert_eq!(starts, expected);
}

#[test]
fn a_pattern_plays_by_itself_once_from_a_row_and_then_stops() {
    let mut song = one_column(&[(0, "C-5"), (5, "D-5"), (6, "T96")]);
    add_envelope(&mut song, EnvTarget::Param(at(LEAD, CUTOFF)), &[(0.0, 0.5, Shape::Hold)]);
    let alone = add_pattern(&mut song, 6, vec![track(2, vec![notes(6, &[(1, "E-5"), (4, "F-5")])])]);
    let mut player = Player::new(plan(&song), RATE);
    let mut tape = Tape::default();
    player.play();
    run(&mut player, &mut tape, 100, &[64]);
    tape.clear();
    assert!(!player.play_pattern(PatternId(99), 0, false));
    assert!(player.play_pattern(alone, 4, false));
    assert_eq!(player.audition(), Some((alone, 4.0)));
    run(&mut player, &mut tape, 3 * ROW, &[1024]);
    // Without the song's envelope. It ends with row 5.
    assert_eq!(tape.lines(), ["100 m1 off 60 #1", "100 m2 on 77 1 #2", "11620 m2 off 77 #2"]);
    assert!(!player.is_playing() && player.audition().is_none());
    assert!((player.transport().position_beats - 100.0 / BEAT as f64).abs() < 1e-12, "the song is where it was");
}

#[test]
fn a_pattern_that_changes_the_tempo_ends_with_its_last_row() {
    // At 250 from row 2 on: two rows of 5760 frames and six of 2880.
    let song = one_column(&[(0, "C-5"), (2, "TFA")]);
    let mut player = Player::new(plan(&song), RATE);
    let mut tape = Tape::default();
    player.play_pattern(song.patterns[0].id, 0, false);
    run(&mut player, &mut tape, 8 * ROW, &[1024]);
    assert_eq!(tape.lines(), ["0 m1 on 60 1 #1", "11520 m0 p1 = 250", "28800 m1 off 60 #1"]);
}

#[test]
fn a_looped_pattern_goes_on_until_the_song_is_played_again() {
    let mut song = one_column(&[(0, "C-5")]);
    let alone = add_pattern(&mut song, 2, vec![track(2, vec![notes(2, &[(0, "E-5")])])]);
    let mut player = Player::new(plan(&song), RATE);
    let mut tape = Tape::default();
    player.seek(0.25);
    player.play_pattern(alone, 1, true);
    run(&mut player, &mut tape, 4 * ROW, &[1024]);
    // The note sounds on over the pattern's end.
    let expected = ["5760 m2 on 76 1 #1", "17280 m2 off 76 #1", "17280 m2 on 76 1 #2"];
    assert_eq!(tape.lines(), expected);
    assert_eq!(player.audition(), Some((alone, 1.0)));
    player.play_song();
    assert_eq!(player.transport().position_beats, 0.25);
    run(&mut player, &mut tape, 1, &[1024]);
    assert_eq!(tape.lines()[3..], ["23040 m2 off 76 #2"]);
    assert!(player.is_playing() && player.audition().is_none());
}

#[test]
fn the_song_starts_with_its_own_tempo_and_master_volume_again() {
    let song = one_column(&[(0, "T96 V40")]);
    let mut player = Player::new(plan(&song), RATE);
    let mut tape = Tape::default();
    player.play();
    run(&mut player, &mut tape, 100, &[64]);
    player.stop(&mut tape);
    player.seek(1.0);
    tape.clear();
    player.play();
    assert_eq!(player.transport().tempo, 125.0);
    run(&mut player, &mut tape, 1, &[64]);
    assert_eq!(tape.lines(), ["100 m0 p1 = 125", "100 m0 p0 = 1"]);
}

#[test]
fn a_song_that_is_started_anew_while_it_plays_is_the_song_from_its_beginning() {
    let song = one_column(&[(0, "C-5"), (2, "T96 V40"), (4, "D-5 O40")]);
    // All that comes, but for the end of the note before, the numbers of the notes, and what is set back at the start.
    let start = |player: &mut Player, beat: f64| {
        player.play_song_from(beat);
        assert_eq!((player.transport().tempo, player.transport().position_beats), (125.0, beat.max(0.0)));
        let mut tape = Tape::default();
        run(player, &mut tape, 8 * ROW, &[512]);
        let lines = tape.lines().into_iter().filter(|line| !(line.starts_with("0 ") && line.contains(" = ")) && !line.contains(" off "));
        lines.map(|line| line.split(" #").next().unwrap().to_owned()).collect::<Vec<_>>()
    };
    let expected = [0.0, 0.5].map(|beat| start(&mut Player::new(plan(&song), RATE), beat));
    let mut player = Player::new(plan(&song), RATE);
    assert_eq!(start(&mut player, 0.0), expected[0]);
    // Past its end, in the middle, out of a pattern that plays by itself, and from no beat at all.
    run(&mut player, &mut Tape::default(), 30 * ROW, &[512]);
    assert_eq!(start(&mut player, 0.5), expected[1]);
    player.play_song_from(0.0);
    run(&mut player, &mut Tape::default(), 3 * ROW, &[512]);
    assert_eq!(start(&mut player, 0.0), expected[0]);
    player.play_pattern(song.patterns[0].id, 2, true);
    run(&mut player, &mut Tape::default(), ROW, &[512]);
    assert_eq!(start(&mut player, 0.0), expected[0]);
    assert_eq!(start(&mut player, f64::NAN), expected[0]);
}

#[test]
fn a_tempo_set_by_the_user_acts_at_once_and_stays() {
    let mut player = Player::new(plan(&one_column(&[(1, "C-5")])), RATE);
    let mut tape = Tape::default();
    player.play();
    run(&mut player, &mut tape, 2880, &[512]);
    // Half a row to go, twice as fast.
    player.set_param(at(MASTER, MASTER_TEMPO), 250.0, &mut tape);
    assert_eq!(player.transport().tempo, 250.0);
    run(&mut player, &mut tape, ROW, &[512]);
    assert_eq!(tape.lines(), ["2880 m0 p1 = 250", "4320 m1 on 60 1 #1"]);
    player.stop(&mut tape);
    player.play();
    assert_eq!(player.transport().tempo, 250.0);
    player.set_param(at(MASTER, MASTER_TEMPO), 1e9, &mut tape);
    assert_eq!(player.transport().tempo, 999.0);
}

#[test]
fn a_song_without_clips_and_one_at_its_end_play_on_in_silence() {
    let mut player = Player::new(plan(&Song::new()), RATE);
    let mut tape = Tape::default();
    player.play();
    assert_eq!(player.segment(100_000, &mut tape).frames, 100_000);
    assert_eq!((tape.events.len(), player.plan().length()), (0, 0.0));
}

#[test]
fn a_plan_knows_the_songs_length_and_that_of_its_patterns() {
    let mut song = one_column(&[]);
    let pattern = song.patterns[0].id;
    add_lane(&mut song, &[(pattern, 8.0, 3.5, 0), (pattern, 1.0, 2.0, 0)]);
    Arc::make_mut(&mut song.lanes[1]).muted = true;
    let plan = plan(&song);
    assert_eq!((plan.length(), plan.pattern_length(pattern), plan.tempo()), (11.5, Some(2.0), 125.0));
    assert_eq!(plan.pattern_length(PatternId(99)), None);
}

#[test]
fn ticks_and_rows_shorter_than_a_frame_do_not_hold_up_the_player() {
    let mut song = one_track(8, vec![notes(8, &[(0, "C-5 dFF D01"), (1, "D-5 D01"), (2, "E-5 Q11")])]);
    (song.tpl, song.lpb) = (255, 255);
    song.machine_mut(MASTER).unwrap().params[MASTER_TEMPO as usize].value = 999.0;
    let tape = play(&song, 1000);
    assert!(tape.lines().iter().filter(|line| line.contains(" on ")).count() > 3);
    assert!(LAST_NOTE_ID > 0);
}
