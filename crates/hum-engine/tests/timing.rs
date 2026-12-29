//! When things are heard, to the sample. The fixture's second output is a tenth of the velocity while a note lasts.

mod common;

use common::*;
use hum_engine::Engine;
use hum_link::{Link, Play, Render, RunUp};
use hum_song::{Builder, EnvTarget, MachineKind, NoteRule, ParamTarget, Point, Shape, TrackSpec, MASTER_TEMPO};
use std::sync::Arc;

const NOTES: &str = "00: C-4 .. 7F \n 01: === \n 03: D-4 \n 04: === \n 07: C-4 \n 0A: === \n 0F: C-4";

/// A pattern of sixteen rows at four rows a beat, played twice.
fn gate_song(engine: &mut Engine, tempo: f64, text: &str) -> Builder {
    let mut b = Builder::new("Gate", tempo);
    let gate = add_gate(engine, &mut b, "Gate");
    let number = b.instrument(gate);
    let pattern = b.pattern("A", 16, &[TrackSpec::notes("Gate", number, 1)], text);
    b.play(pattern, 0.0);
    b.play(pattern, 4.0);
    b
}

/// The first frame that is not before a beat, at a steady tempo.
fn frame_of(beat: f64, tempo: f64, rate: f64) -> usize {
    (beat * 60.0 / tempo * rate - 1e-4).ceil() as usize
}

#[test]
fn notes_start_at_the_frame_of_their_row_at_any_tempo_and_rate() {
    let mut engine = engine();
    for (tempo, rate) in [(60.0, 48_000), (125.0, 48_000), (97.3, 44_100), (174.0, 44_100), (299.9, 96_000)] {
        let song = Arc::new(gate_song(&mut engine, tempo, NOTES).build());
        let [left, right] = hear(&mut engine, &Render { sample_rate: rate, ..everything(&song) });
        let rows = [0, 3, 7, 15, 19, 23, 31].map(|row| frame_of(f64::from(row) / 4.0, tempo, rate.into()));
        assert_eq!(onsets(&left), rows, "{tempo} at {rate}");
        assert_eq!(onsets(&right), rows);
        assert_eq!(left[rows[0]], 0.1, "the velocity");
        assert_eq!(left.len(), frame_of(8.0, tempo, rate.into()));
    }
}

#[test]
fn a_render_from_the_middle_has_the_notes_of_the_middle() {
    let mut engine = engine();
    let song = Arc::new(gate_song(&mut engine, 125.0, NOTES).build());
    let [left, _] = hear(&mut engine, &Render { from: 1.0, to: 6.0, ..everything(&song) });
    let rows = [3, 11, 15, 19].map(|row| frame_of(f64::from(row) / 4.0, 125.0, 48_000.0));
    assert_eq!(onsets(&left), rows);
    assert_eq!(left.len(), frame_of(5.0, 125.0, 48_000.0));
}

#[test]
fn a_new_tempo_in_the_middle_moves_the_notes_after_it_by_what_it_is_worth() {
    let mut engine = engine();
    // 78 in hex is 120, 96 is 150.
    let text = "00: C-4 .. 7F .. .. T78 \n 01: === \n 03: C-4 \n 04: === \n 08: C-4 .. .. .. .. T96 \n 09: === \n 0C: C-4";
    let song = Arc::new(gate_song(&mut engine, 120.0, text).build());
    let [left, _] = hear(&mut engine, &Render { to: 4.0, ..everything(&song) });
    // Rows of 6000 frames, from the eighth on 4800.
    assert_eq!(onsets(&left), [0, 3 * 6000, 8 * 6000, 8 * 6000 + 4 * 4800]);
    assert_eq!(left.len(), 8 * 6000 + 8 * 4800, "the end of the song moves with them");
}

#[test]
fn a_render_that_ends_where_the_tempo_changes_is_as_long_as_the_song_there() {
    let mut engine = engine();
    let text = "00: C-4 .. 7F .. .. T78 \n 01: === \n 08: C-4 .. .. .. .. T96";
    let song = Arc::new(gate_song(&mut engine, 120.0, text).build());
    for (to, frames) in [(1.75, 42_000), (2.0, 48_000), (2.0 + 1.0 / 64.0, 48_000 + 300), (2.25, 48_000 + 4_800)] {
        let [left, _] = hear(&mut engine, &Render { to, ..everything(&song) });
        assert_eq!(left.len(), frames, "to beat {to}");
    }
}

#[test]
fn a_tempo_that_glides_ends_the_render_where_the_song_says() {
    let mut engine = engine();
    let mut b = gate_song(&mut engine, 120.0, NOTES);
    let lane = b.song.lanes[0].id;
    let tempo = ParamTarget { machine: b.song.master_id(), param: MASTER_TEMPO };
    let glide = b.song.add_envelope(lane, EnvTarget::Param(tempo)).unwrap();
    for (at, value) in [(0.0, 0.1), (8.0, 0.4)] {
        b.song.add_envelope_point(glide, Point { at, value, shape: Shape::Line }).unwrap();
    }
    let song = Arc::new(b.build());
    let [left, _] = hear(&mut engine, &everything(&song));
    let expected = song.seconds_between(0.0, 8.0) * 48_000.0;
    assert!((left.len() as f64 - expected).abs() < 48.0, "{} frames instead of {expected}", left.len());
}

#[test]
fn a_pattern_alone_starts_at_its_top_and_repeats_for_as_long_as_is_asked() {
    let mut engine = engine();
    let mut b = gate_song(&mut engine, 125.0, NOTES);
    // Somewhere else in the song, so that the place in the song does not matter.
    let pattern = b.song.patterns[0].id;
    b.play(pattern, 100.0);
    let song = Arc::new(b.build());
    let [left, _] = hear(&mut engine, &Render { to: 6.0, ..of_pattern(&song, pattern) });
    let rows = [0, 3, 7, 15, 19, 23].map(|row| frame_of(f64::from(row) / 4.0, 125.0, 48_000.0));
    assert_eq!(onsets(&left), rows);
    assert_eq!(left.len(), frame_of(6.0, 125.0, 48_000.0));
}

#[test]
fn the_tail_lets_go_of_the_notes_and_lasts_as_long_as_asked() {
    let mut engine = engine();
    let song = Arc::new(gate_song(&mut engine, 125.0, "00: C-4 .. 7F").build());
    let [left, _] = hear(&mut engine, &Render { tail: 0.25, ..everything(&song) });
    let end = frame_of(8.0, 125.0, 48_000.0);
    assert_eq!(left.len(), end + 12_000);
    assert!(left[..end].iter().all(|sample| *sample == 0.1));
    assert!(left[end..].iter().all(|sample| *sample == 0.0), "the note ends with the song");
}

#[test]
fn a_loop_goes_round_without_a_gap() {
    let mut engine = engine();
    let mut b = gate_song(&mut engine, 97.3, NOTES);
    (b.song.loop_on, b.song.loop_start, b.song.loop_end) = (true, 1.0, 4.0);
    let song = Arc::new(b.build());
    engine.set_song(&song);
    engine.play(Play::Song { from: 1.0 });
    let [left, _] = pull(&mut engine, 48_000 * 6, &[512, 100, 7]);
    // Rows 7 and 15 of 16, with the first four gone; each round takes twelve rows. The one at row 15 sounds on
    // until the loop starts again, where its note ends. Counted as from the start of the song: beat 1 is a part of a frame
    // before the first one that is heard.
    let start = frame_of(1.0, 97.3, 48_000.0);
    let expected: Vec<usize> = (0..)
        .flat_map(|round| [7, 15].map(|row| frame_of(f64::from(12 * round + row) / 4.0, 97.3, 48_000.0) - start))
        .take_while(|frame| *frame < left.len())
        .collect();
    assert!(expected.len() > 5);
    assert_eq!(onsets(&left), expected);
    // Rendered from its start to its end it is as long as one round, so the file can be repeated.
    let round = hear(&mut engine, &Render { from: 1.0, to: 4.0, ..everything(&song) });
    assert_eq!(round[0].len(), frame_of(3.0, 97.3, 48_000.0));
}

#[test]
fn the_length_of_the_blocks_changes_nothing() {
    let mut engine = engine();
    let song = Arc::new(gate_song(&mut engine, 174.0, NOTES).build());
    engine.set_song(&song);
    let mut sounds = Vec::new();
    for blocks in [&[512][..], &[1], &[64, 3, 1000, 481], &[4096]] {
        engine.play(Play::Song { from: 0.0 });
        sounds.push(pull(&mut engine, 100_000, blocks)[0].clone());
        engine.stop();
    }
    assert!(onsets(&sounds[0]).len() > 3);
    assert!(sounds.iter().all(|sound| *sound == sounds[0]));
    let rendered = hear(&mut engine, &everything(&song));
    assert_eq!(rendered[0][..100_000], sounds[0], "nor does it matter whether it is a render");
}

#[test]
fn what_goes_through_late_plugins_is_heard_together_with_what_does_not() {
    let mut engine = engine();
    let mut b = gate_song(&mut engine, 125.0, NOTES);
    let gate = b.song.machines[1].id;
    let mut last = (gate, HELD);
    for n in 0..3 {
        let effect = add(&mut engine, &mut b, FIXTURE, &format!("Effect {n}"));
        b.song.connect_audio(last, (effect, 0)).unwrap();
        // Each is heard for itself as well.
        last = (effect, 0);
    }
    let song = Arc::new(b.build());
    let rows = [0, 3, 7, 15, 19, 23, 31].map(|row| frame_of(f64::from(row) / 4.0, 125.0, 48_000.0));
    let [left, _] = hear(&mut engine, &everything(&song));
    assert_eq!(onsets(&left), rows);
    let step = left.iter().find(|sample| **sample != 0.0 && (**sample - 0.4).abs() > 1e-6);
    assert_eq!(step, None, "all four begin and end at the same frame");
    // Live they come as much later as the engine says.
    engine.set_song(&song);
    assert_eq!(engine.latency() as usize, 4 * LATE);
    engine.play(Play::Song { from: 0.0 });
    assert_eq!(pull(&mut engine, left.len(), &[480])[0], left);
    // At a point on the way, too, a render begins where the song does.
    for (point, level) in [(hum_link::Point::Machine { machine: last.0, port: 0 }, 0.1), (to_master(&song, gate), 0.1)] {
        let [left, _] = hear(&mut engine, &Render { point, ..everything(&song) });
        assert_eq!((onsets(&left), left[0]), (rows.to_vec(), level));
    }
}

/// A hub plays a gate, and another one whose sound input gets the first through three late effects: as a ducker gets the
/// bass and the notes of the kick.
#[test]
fn notes_over_a_cable_wait_for_the_sound_that_reaches_their_machine() {
    let mut engine = engine();
    let mut b = Builder::new("Hub", 125.0);
    let hub = b.song.add_machine("Hub", MachineKind::NoteHub, (0, 0)).unwrap();
    let (near, far) = (add_gate(&mut engine, &mut b, "Near"), add_gate(&mut engine, &mut b, "Far"));
    let mut last = (near, HELD);
    for n in 0..3 {
        let effect = add(&mut engine, &mut b, FIXTURE, &format!("Effect {n}"));
        let out = b.song.cables_out_of(effect).next().unwrap().id;
        b.song.disconnect(out).unwrap();
        b.song.connect_audio(last, (effect, 0)).unwrap();
        last = (effect, 0);
    }
    b.song.connect_audio(last, (far, 0)).unwrap();
    for gate in [near, far] {
        b.song.connect_notes(hub, gate, NoteRule::default()).unwrap();
    }
    let track = [TrackSpec::notes("Hub", b.instrument(hub), 1)];
    let pattern = b.pattern("P", 16, &track, NOTES);
    b.play(pattern, 0.0);
    b.play(pattern, 4.0);
    let song = Arc::new(b.build());
    let rows = [0, 3, 7, 15, 19, 23, 31].map(|row| frame_of(f64::from(row) / 4.0, 125.0, 48_000.0));
    let [left, _] = hear(&mut engine, &everything(&song));
    assert_eq!(onsets(&left), rows);
    let step = left.iter().find(|sample| **sample != 0.0 && (**sample - 0.2).abs() > 1e-6);
    assert_eq!(step, None, "both begin and end at the same frame");
    engine.set_song(&song);
    for blocks in [&[480][..], &[1, 700, 33]] {
        engine.play(Play::Song { from: 0.0 });
        assert_eq!(pull(&mut engine, left.len(), blocks)[0], left);
        engine.stop();
        pull(&mut engine, 4_000, &[480]);
    }
}

/// The cable that brings a machine's sound to the master.
fn to_master(song: &hum_song::Song, from: hum_song::MachineId) -> hum_link::Point {
    song.cables.iter().find(|cable| cable.from == from && cable.to == song.master_id()).unwrap().id.into()
}

/// A gate that goes through late effects into a last one, which sounds the beat of the song plus one. At 120 quarter notes
/// a minute, and from beat 2 on at 150.
fn beat_song(engine: &mut Engine, effects: usize) -> Arc<hum_song::Song> {
    let mut b = gate_song(engine, 120.0, "00: C-4 .. 7F .. .. T78 \n 08: C-4 .. .. .. .. T96");
    let gate = b.song.machines[1].id;
    let way = b.song.cables_out_of(gate).next().unwrap().id;
    b.song.disconnect(way).unwrap();
    let chain: Vec<_> = (0..=effects).map(|n| add(engine, &mut b, FIXTURE, &format!("Effect {n}"))).collect();
    b.song.connect_audio((gate, HELD), (chain[0], 0)).unwrap();
    for pair in chain.windows(2) {
        let way = b.song.cables_out_of(pair[0]).next().unwrap().id;
        b.song.disconnect(way).unwrap();
        b.song.connect_audio(pair[0], pair[1]).unwrap();
    }
    // Told by the song, so that it begins with the first sound.
    let command = ParamTarget { machine: chain[effects], param: COMMAND };
    let lane = b.song.lanes[0].id;
    let line = b.song.add_envelope(lane, EnvTarget::Param(command)).unwrap();
    b.song.add_envelope_point(line, Point { at: 0.0, value: 23.0 / 63.0, shape: Shape::Hold }).unwrap();
    Arc::new(b.build())
}

/// In the first pattern of that song.
fn beat_at(frame: usize) -> f64 {
    if frame < 48_000 { frame as f64 / 24_000.0 } else { 2.0 + (frame - 48_000) as f64 / 19_200.0 }
}

#[track_caller]
fn assert_beats(sound: &[f32], beat: impl Fn(usize) -> f64) {
    let wrong = (0..sound.len()).find(|at| (f64::from(sound[*at]) - 1.0 - beat(*at)).abs() > 1e-4);
    assert_eq!(wrong.map(|at| (at, sound[at] - 1.0, beat(at))), None, "frame, told and true");
}

#[test]
fn what_a_machine_is_told_of_the_song_fits_the_sound_that_reaches_it() {
    let mut engine = engine();
    for effects in [0, 1, 3] {
        let song = beat_song(&mut engine, effects);
        let [left, _] = hear(&mut engine, &Render { to: 4.0, ..everything(&song) });
        assert_eq!(left.len(), 48_000 + 38_400);
        assert_beats(&left, beat_at);
        // From the middle of the song, too, and live in blocks of any length.
        let [middle, _] = hear(&mut engine, &Render { from: 1.0, to: 3.0, ..everything(&song) });
        assert_beats(&middle, |frame| beat_at(frame + 24_000));
        engine.set_song(&song);
        for blocks in [&[512][..], &[1, 700, 33]] {
            engine.play(Play::Song { from: 0.0 });
            assert_beats(&pull(&mut engine, 80_000, blocks)[0], beat_at);
            engine.stop();
            pull(&mut engine, 4_000, &[480]);
        }
    }
}

#[test]
fn a_late_machine_goes_round_a_loop_with_the_sound() {
    let mut engine = engine();
    let mut song = hum_song::Song::clone(&beat_song(&mut engine, 2));
    (song.loop_on, song.loop_start, song.loop_end) = (true, 0.0, 1.5);
    engine.set_song(&Arc::new(song));
    engine.play(Play::Song { from: 0.0 });
    let [left, _] = pull(&mut engine, 150_000, &[480, 1000]);
    assert_beats(&left, |frame| (frame % 36_000) as f64 / 24_000.0);
}

/// A note of two beats and one of five, at 60 beats a minute, in sixteen patterns of a bar.
fn long_song(engine: &mut Engine) -> Arc<hum_song::Song> {
    let mut b = Builder::new("Long", 60.0);
    let gate = add_gate(engine, &mut b, "Gate");
    let number = b.instrument(gate);
    let short = b.pattern("Short", 16, &[TrackSpec::notes("Gate", number, 1)], "00: C-4 .. 7F \n 08: ===");
    let long = b.pattern("Long", 32, &[TrackSpec::notes("Gate", number, 1)], "00: C-4 .. 40 \n 14: === \n 18: D-4 .. 7F");
    for (pattern, bar) in [(short, 0), (long, 1), (short, 3), (long, 4), (short, 6)] {
        b.play(pattern, f64::from(bar) * 4.0);
    }
    Arc::new(b.build())
}

#[test]
fn a_render_from_the_middle_with_a_run_up_is_a_piece_of_the_whole_one_and_a_note_that_is_held_there_sounds() {
    let mut engine = engine();
    let song = long_song(&mut engine);
    let whole = hear(&mut engine, &everything(&song));
    for from in [1.0, 5.0, 6.5, 9.0, 17.25, 21.0] {
        for run_up in [RunUp::Short, RunUp::From(0.0), RunUp::From(from - 0.5)] {
            let part = Render { from, run_up, to: 24.0, ..everything(&song) };
            let rendered = render(&mut engine, &part);
            let sound = rendered.sound.unwrap();
            let expected = &whole[0][(from * 48_000.0) as usize..24 * 48_000];
            assert_eq!(sound.channels()[0].len(), expected.len());
            assert!(sound.channels()[0] == expected, "from {from} with {run_up:?}, begun at {}", rendered.began);
        }
    }
    // Eight seconds, at the start of a bar.
    let began = |engine: &mut Engine, from| render(engine, &Render { from, run_up: RunUp::Short, to: 24.0, ..everything(&song) }).began;
    assert_eq!([5.0, 13.0, 22.0].map(|from| began(&mut engine, from)), [0.0, 4.0, 12.0]);
    let [cold, _] = hear(&mut engine, &Render { from: 5.0, ..everything(&song) });
    assert_eq!(onsets(&cold)[0], 48_000 * 5, "without one the held note is missing");
}

#[test]
fn late_plugins_and_a_tempo_that_changes_do_not_move_what_comes_after_a_run_up() {
    let mut engine = engine();
    let song = beat_song(&mut engine, 3);
    for (from, frame) in [(1.0, 24_000), (3.0, 48_000 + 19_200)] {
        for run_up in [RunUp::Short, RunUp::From(0.0), RunUp::From(from - 0.7)] {
            let [part, _] = hear(&mut engine, &Render { from, run_up, to: 3.5, ..everything(&song) });
            assert_beats(&part, |at| beat_at(at + frame));
        }
    }
}

#[test]
fn a_song_that_is_played_from_the_middle_has_the_notes_that_are_held_there() {
    let mut engine = engine();
    let song = long_song(&mut engine);
    engine.set_song(&song);
    let whole = hear(&mut engine, &everything(&song));
    let same = |engine: &mut Engine, from: f64| {
        let [left, _] = pull(engine, 48_000 * 4, &[512, 100]);
        assert!(left == whole[0][(from * 48_000.0) as usize..][..48_000 * 4], "from {from}");
    };
    engine.play(Play::Song { from: 6.5 });
    same(&mut engine, 6.5);
    // And when it plays and is moved.
    engine.seek(17.0);
    same(&mut engine, 17.0);
    assert_eq!(news(&mut engine), []);
}
