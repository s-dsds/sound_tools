//! A song that is edited while the engine has it.

mod common;

use common::*;
use hum_engine::Engine;
use hum_link::{Happened, Link, Play, Point};
use hum_song::{Builder, MachineId, Note, ParamTarget, Song, TrackSpec};
use std::sync::Arc;

const ROW: usize = 6_000;

/// Two gates at 120 quarter notes a minute, four rows a beat. The first plays a note on every fourth row, for two rows;
/// the second holds one.
fn song(engine: &mut Engine) -> (Builder, [MachineId; 2]) {
    let mut b = Builder::new("Song", 120.0);
    let gates = [add_gate(engine, &mut b, "One"), add_gate(engine, &mut b, "Two")];
    let numbers = gates.map(|gate| b.instrument(gate));
    let tracks = [TrackSpec::notes("One", numbers[0], 1), TrackSpec::notes("Two", numbers[1], 1)];
    let text = "00: C-4 .. 7F | C-4 .. 40 \n 02: === \n 04: C-4 \n 06: === \n 08: C-4 \n 0A: === \n 0C: C-4 \n 0E: ===";
    let pattern = b.pattern("A", 16, &tracks, text);
    b.play(pattern, 0.0);
    b.play(pattern, 4.0);
    (b, gates)
}

/// The next frames as they come, which is a little later than the song is there.
fn go_on(engine: &mut Engine, frames: usize) -> Vec<f32> {
    let (mut left, mut right) = (vec![0.0; frames], vec![0.0; frames]);
    for (left, right) in left.chunks_mut(300).zip(right.chunks_mut(300)) {
        assert!(engine.pull(left, right));
    }
    left
}

const HELD_LEVEL: f32 = 0.1 * 64.0 / 127.0;

fn assert_level(found: f32, expected: f32) {
    assert!((found - expected).abs() < 1e-5, "{found} instead of {expected}");
}

#[test]
fn a_note_added_while_the_song_plays_is_heard_and_nothing_else_changes() {
    let mut engine = engine();
    let (mut b, _) = song(&mut engine);
    engine.set_song(&Arc::new(b.song.clone()));
    engine.play(Play::Song { from: 0.0 });
    let before = go_on(&mut engine, 5 * ROW);
    let pattern = b.song.patterns[0].id;
    b.song
        .edit_pattern(pattern, |pattern| {
            let hum_song::Column::Notes(notes) = &mut pattern.tracks[0].columns[0] else { unreachable!() };
            notes.cells[7].note = Note::Key(60);
            Ok(())
        })
        .unwrap();
    engine.set_song(&Arc::new(b.song.clone()));
    let after = go_on(&mut engine, 5 * ROW);
    // Rows 0 to 1 and 4 before, 5, 7, 8 and 9 after; the second gate holds its note all the time.
    let at = |row: usize| if row < 5 { before[row * ROW + 3_000] } else { after[(row - 5) * ROW + 3_000] };
    for (row, sounds) in [true, true, false, false, true, true, false, true, true, true].into_iter().enumerate() {
        assert_level(at(row), HELD_LEVEL + if sounds { 0.1 } else { 0.0 });
    }
    assert_level(after[0], HELD_LEVEL + 0.1);
}

#[test]
fn a_machine_that_is_removed_leaves_and_one_that_is_added_plays() {
    let mut engine = engine();
    let (mut b, gates) = song(&mut engine);
    engine.set_song(&Arc::new(b.song.clone()));
    engine.play(Play::Song { from: 0.0 });
    go_on(&mut engine, ROW);
    let with_both = b.song.clone();
    b.song.remove_machine(gates[1]).unwrap();
    engine.set_song(&Arc::new(b.song.clone()));
    let left = go_on(&mut engine, 3 * ROW);
    assert_level(left[2 * ROW], 0.0);
    assert_eq!(engine.param_now(ParamTarget { machine: gates[1], param: GAIN }), None);
    // Undo.
    engine.set_song(&Arc::new(with_both));
    let left = go_on(&mut engine, 14 * ROW);
    assert_level(left[ROW / 2], 0.1);
    assert_level(left[12 * ROW + ROW / 2], 0.1 + HELD_LEVEL);
    assert_eq!(news(&mut engine), []);
}

#[test]
fn a_machine_that_sounds_does_not_notice_that_others_come_and_go() {
    let mut engine = engine();
    let (mut b, gates) = song(&mut engine);
    // Only the second gate is heard. It holds its note from the start on.
    let first = b.song.cables_out_of(gates[0]).next().unwrap().id;
    b.song.set_cable_gain(first, 0.0).unwrap();
    engine.set_song(&Arc::new(b.song.clone()));
    engine.play(Play::Song { from: 0.0 });
    let mut sound = go_on(&mut engine, 1_000).split_off(LATE);
    let mut then = |engine: &mut Engine, song: &Song| {
        engine.set_song(&Arc::new(song.clone()));
        sound.extend(go_on(engine, 1_300));
    };
    // A silent one comes, with a cable and without, takes the place of another, and goes; a real synthesiser too.
    let silent = add(&mut engine, &mut b, FIXTURE, "Silent");
    then(&mut engine, &b.song);
    b.song.remove_machine(gates[0]).unwrap();
    then(&mut engine, &b.song);
    let growl = add(&mut engine, &mut b, "com.dsds.growl", "Growl");
    then(&mut engine, &b.song);
    let echo = add(&mut engine, &mut b, "com.dsds.dubwise", "Dubwise");
    b.through(growl, echo);
    then(&mut engine, &b.song);
    b.song.remove_machine(growl).unwrap();
    b.song.remove_machine(silent).unwrap();
    then(&mut engine, &b.song);
    assert!(sound.iter().all(|sample| *sample == sound[0]), "a gap or a click");
    assert_level(sound[0], HELD_LEVEL);
    assert_eq!(news(&mut engine), []);
}

#[test]
fn a_cable_that_is_edited_while_the_song_plays_is_heard_at_once() {
    let mut engine = engine();
    let (mut b, gates) = song(&mut engine);
    engine.set_song(&Arc::new(b.song.clone()));
    engine.play(Play::Song { from: 0.0 });
    go_on(&mut engine, 2 * ROW);
    let cable = b.song.cables_out_of(gates[1]).next().unwrap().id;
    b.song.set_cable_gain(cable, 2.0).unwrap();
    engine.set_song(&Arc::new(b.song.clone()));
    assert_level(go_on(&mut engine, ROW)[ROW - 1], 2.0 * HELD_LEVEL);
    b.song.mute_cable(cable, true).unwrap();
    engine.set_song(&Arc::new(b.song.clone()));
    assert_level(go_on(&mut engine, ROW)[ROW - 1], 0.0);
}

#[test]
fn an_edited_value_reaches_the_plugin_and_what_the_plugin_has_already_is_not_sent_again() {
    let mut engine = engine();
    let (mut b, gates) = song(&mut engine);
    let voice = ParamTarget { machine: gates[1], param: VOICE };
    engine.set_song(&Arc::new(b.song.clone()));
    assert_eq!(engine.param_now(voice), Some(1.0));
    b.song.set_param(voice, 2.0).unwrap();
    engine.set_song(&Arc::new(b.song.clone()));
    assert_eq!(engine.param_now(voice), Some(2.0));
    // Moved by hand to 3, and then the edit of the song that says so and one that has nothing to do with it.
    engine.set_param(voice, 3.0);
    b.song.set_param(voice, 3.0).unwrap();
    engine.set_song(&Arc::new(b.song.clone()));
    engine.set_param(voice, 0.0);
    b.song.move_machine(gates[1], (5, 5)).unwrap();
    engine.set_song(&Arc::new(b.song.clone()));
    assert_eq!(engine.param_now(voice), Some(0.0), "an edit of something else leaves it where the hand put it");
}

#[test]
fn a_state_that_comes_from_outside_is_loaded_and_one_that_was_captured_is_not() {
    let mut engine = engine();
    let (mut b, gates) = song(&mut engine);
    let gain = ParamTarget { machine: gates[0], param: GAIN };
    let without_state = b.song.clone();
    engine.set_song(&Arc::new(b.song.clone()));
    let state = hum_song::Blob::from_bytes("fixture 1.5 2".into());
    b.song.machine_mut(gates[0]).unwrap().state = Some(state.clone());
    b.song.set_param(gain, 1.5).unwrap();
    b.song.set_param(ParamTarget { param: VOICE, ..gain }, 2.0).unwrap();
    engine.set_song(&Arc::new(b.song.clone()));
    assert_eq!(engine.param_now(gain), Some(1.5));
    let mut captured = b.song.clone();
    engine.capture(&mut captured);
    assert_eq!(captured.machine(gates[0]).unwrap().state, Some(state));
    engine.set_param(gain, 0.25);
    engine.set_song(&Arc::new(captured.clone()));
    assert_eq!(engine.param_now(gain), Some(0.25), "the song holds what the plugin gave");
    // Undo to the time before it had a state: as it was made, with the values of the song.
    engine.set_song(&Arc::new(without_state));
    assert_eq!(engine.param_now(gain), Some(1.0));
    engine.set_song(&Arc::new(captured));
    assert_eq!(engine.param_now(gain), Some(1.5));
}

#[test]
fn a_new_tempo_is_that_of_the_song_that_plays() {
    let mut engine = engine();
    let (mut b, _) = song(&mut engine);
    engine.set_song(&Arc::new(b.song.clone()));
    assert_eq!(engine.status().tempo, 120.0);
    let tempo = ParamTarget { machine: b.song.master_id(), param: hum_song::MASTER_TEMPO };
    engine.play(Play::Song { from: 0.0 });
    go_on(&mut engine, ROW);
    b.song.set_param(tempo, 240.0).unwrap();
    engine.set_song(&Arc::new(b.song.clone()));
    let left = go_on(&mut engine, 4 * ROW);
    // Three rows of half the length are left until the next note.
    assert_level(left[LATE + 3 * ROW / 2 - 1], HELD_LEVEL);
    assert_level(left[LATE + 3 * ROW / 2], HELD_LEVEL + 0.1);
    let status = engine.status();
    assert_eq!((status.playing, status.running, status.tempo), (true, false, 240.0));
    assert!((status.beat - (0.25 + 2.0)).abs() < 1e-3, "{}", status.beat);
}

#[test]
fn an_edit_between_two_renders_changes_only_what_it_is_about() {
    let mut engine = engine();
    let (mut b, gates) = song(&mut engine);
    let before = Arc::new(b.song.clone());
    let voice = ParamTarget { machine: gates[1], param: VOICE };
    b.song.set_param(voice, 2.0).unwrap();
    let after = Arc::new(b.build());
    let at = |machine| Point::Machine { machine, port: HELD };
    let mut hear_at = |song: &Arc<Song>, point| hear(&mut engine, &hum_link::Render { point, ..everything(song) });
    assert_same(&hear_at(&before, at(gates[0])), &hear_at(&after, at(gates[0])));
    let [one, two] = [&before, &after].map(|song| hear_at(song, at(gates[1])));
    assert!(one[0].iter().zip(&two[0]).all(|(one, two)| 2.0 * one == *two));
}

#[test]
fn the_song_that_plays_does_not_notice_a_render() {
    let mut engine = engine();
    let (b, _) = song(&mut engine);
    let song = Arc::new(b.build());
    engine.set_song(&song);
    engine.play(Play::Song { from: 0.0 });
    let mut sound = go_on(&mut engine, 5 * ROW);
    let rendered = hear(&mut engine, &everything(&song));
    sound.extend(go_on(&mut engine, 5 * ROW));
    assert_eq!(sound[LATE..], rendered[0][..10 * ROW - LATE]);
}

#[test]
fn stop_ends_the_notes_and_seek_moves_the_place() {
    let mut engine = engine();
    let (b, _) = song(&mut engine);
    engine.set_song(&Arc::new(b.build()));
    engine.play(Play::Song { from: 0.0 });
    go_on(&mut engine, ROW);
    engine.stop();
    assert_eq!(engine.status().playing, false);
    assert_level(go_on(&mut engine, 100)[99], 0.0);
    engine.seek(6.5);
    assert_eq!(engine.status().beat, 6.5);
    let place = engine.status().beat;
    go_on(&mut engine, ROW);
    assert_eq!(engine.status().beat, place, "a song that is stopped stands still");
}

#[test]
fn what_a_plugin_reports_is_passed_on_and_a_restart_keeps_it_playing() {
    let mut engine = engine();
    let (b, gates) = song(&mut engine);
    engine.set_song(&Arc::new(b.build()));
    let gain = ParamTarget { machine: gates[0], param: GAIN };
    // The fixture turns its own gain, as a hand would in its window.
    let command = ParamTarget { machine: gates[0], param: 99 };
    engine.set_param(command, 2.0);
    let held = |held| Happened::ParamHeld { target: gain, held };
    assert_eq!(news(&mut engine), [held(true), Happened::ParamMoved { target: gain, plain: 0.25 }, held(false)]);
    assert_eq!(engine.param_now(gain), Some(0.25));
    // It wants to be restarted, then its names change.
    engine.set_param(command, 3.0);
    engine.note_on(1, 60, 1.0);
    assert_level(go_on(&mut engine, 2_000)[1_999], 0.1);
    engine.set_param(command, 1.0);
    let after = news(&mut engine);
    assert_eq!(after, [Happened::StateChanged(gates[0]), Happened::ShapeChanged(gates[0])]);
}

#[test]
fn a_meter_that_a_plugin_reports_is_neither_news_nor_a_change_of_the_song() {
    let mut engine = engine();
    let (b, gates) = song(&mut engine);
    let mut song = b.build();
    engine.set_song(&Arc::new(song.clone()));
    engine.capture(&mut song);
    engine.set_song(&Arc::new(song.clone()));
    let [command, meter] = [COMMAND, METER].map(|param| ParamTarget { machine: gates[0], param });
    engine.set_param(command, 20.0);
    assert_eq!(engine.param_now(meter), Some(0.25), "it did move");
    assert_eq!(news(&mut engine), []);
    // The command is a parameter as well, and goes back so that only the meter is another one.
    engine.set_param(command, 0.0);
    let mut captured = song.clone();
    engine.capture(&mut captured);
    assert_eq!(captured, song, "the song keeps the value that it had");
}

#[test]
fn a_restart_that_a_plugin_asks_for_as_its_state_is_loaded_is_not_forgotten() {
    let mut engine = engine();
    let (mut b, gates) = song(&mut engine);
    engine.set_song(&Arc::new(b.song.clone()));
    assert_eq!(engine.latency() as usize, LATE);
    let mut playback = engine.hand_out().unwrap();
    let mut play = || playback.process(&mut [0.0; 512], &mut [0.0; 512]);
    // It wants to be later by another 32 frames, and nobody has heard of it when the state of another song comes.
    engine.set_param(ParamTarget { machine: gates[0], param: COMMAND }, 3.0);
    play();
    b.song.machine_mut(gates[0]).unwrap().state = Some(hum_song::Blob::from_bytes("fixture 1.5 2".into()));
    engine.set_song(&Arc::new(b.song.clone()));
    for _ in 0..5 {
        assert_eq!(news(&mut engine), []);
        play();
    }
    assert_eq!(engine.latency() as usize, 2 * LATE);
    engine.take_back(playback);
}
