//! Parameters that the song moves, and those that a hand moves.

mod common;

use common::*;
use hum_link::{Link, Play, Point, Render};
use hum_song::{Builder, EnvTarget, MachineKind, NoteRule, ParamTarget, Point as At, Shape, TrackSpec, Transfer};
use std::sync::Arc;

const BEAT: usize = 24_000;

/// A gate that holds one note for four beats at 120 quarter notes a minute. Its voice, from 0 to 3, scales it.
struct Held {
    b: Builder,
    gate: hum_song::MachineId,
}

fn held(engine: &mut hum_engine::Engine) -> Held {
    let mut b = Builder::new("Held", 120.0);
    let gate = add_gate(engine, &mut b, "Gate");
    let number = b.instrument(gate);
    let pattern = b.pattern("A", 16, &[TrackSpec::notes("Gate", number, 1)], "00: C-4 .. 7F");
    b.play(pattern, 0.0);
    Held { b, gate }
}

fn near(found: f32, expected: f32) {
    assert!((found - expected).abs() < 1e-3, "{found} instead of {expected}");
}

#[test]
fn a_value_column_moves_the_plugins_parameter_at_the_frame_of_its_row() {
    let mut engine = engine();
    let mut b = Builder::new("Values", 120.0);
    let effect = add(&mut engine, &mut b, FIXTURE, "Effect");
    let gate = add_gate(&mut engine, &mut b, "Gate");
    let cable = b.song.cables_out_of(gate).next().unwrap().id;
    b.song.disconnect(cable).unwrap();
    b.song.connect_audio((gate, HELD), (effect, 0)).unwrap();
    let number = b.instrument(gate);
    let tracks = [TrackSpec::notes("Gate", number, 1).value(effect, GAIN)];
    // The gain goes from 0 to 2, so that 80 in hex is a little more than 1, and FF is 2.
    let pattern = b.pattern("A", 16, &tracks, "00: C-4 .. 7F  FF \n 04: ...  00 \n 09: ...  80");
    b.play(pattern, 0.0);
    let song = Arc::new(b.build());
    let [left, _] = hear(&mut engine, &everything(&song));
    near(left[0], 0.2);
    near(left[BEAT - 1], 0.2);
    assert_eq!(left[BEAT], 0.0, "at the frame of the row");
    assert_eq!(left[BEAT * 9 / 4 - 1], 0.0);
    near(left[BEAT * 9 / 4], 0.1 * 2.0 * 128.0 / 255.0);
    // The same can be read back from the plugin that plays live.
    engine.set_song(&song);
    engine.play(Play::Song { from: 0.0 });
    let target = ParamTarget { machine: effect, param: GAIN };
    let (mut left, mut right) = (vec![0.0; BEAT / 2], vec![0.0; BEAT / 2]);
    let mut read = Vec::new();
    for _ in 0..5 {
        engine.pull(&mut left, &mut right);
        read.push(engine.param_now(target).unwrap() as f32);
    }
    for (found, expected) in read.into_iter().zip([2.0, 2.0, 0.0, 0.0, 256.0 / 255.0]) {
        near(found, expected);
    }
}

#[test]
fn an_envelope_moves_the_plugins_parameter_along_its_line() {
    let mut engine = engine();
    let Held { mut b, gate } = held(&mut engine);
    let lane = b.song.lanes[0].id;
    let target = ParamTarget { machine: gate, param: GAIN };
    let effect = add(&mut engine, &mut b, FIXTURE, "Effect");
    let cable = b.song.cables_out_of(gate).next().unwrap().id;
    b.song.disconnect(cable).unwrap();
    b.song.connect_audio((gate, HELD), (effect, 0)).unwrap();
    let envelope = b.song.add_envelope(lane, EnvTarget::Param(ParamTarget { machine: effect, ..target })).unwrap();
    for (at, value) in [(0.0, 0.0), (2.0, 1.0), (4.0, 0.5)] {
        b.song.add_envelope_point(envelope, At { at, value, shape: Shape::Line }).unwrap();
    }
    let [left, _] = hear(&mut engine, &everything(&Arc::new(b.build())));
    for (beat, gain) in [(0.0, 0.0), (0.5, 0.5), (1.0, 1.0), (1.5, 1.5), (3.0, 1.5), (3.9, 1.05)] {
        near(left[(beat * BEAT as f64) as usize], 0.1 * gain);
    }
}

#[test]
fn an_envelope_draws_the_gain_of_a_cable_without_steps() {
    let mut engine = engine();
    let Held { mut b, gate } = held(&mut engine);
    let lane = b.song.lanes[0].id;
    let cable = b.song.cables_out_of(gate).next().unwrap().id;
    let envelope = b.song.add_envelope(lane, EnvTarget::CableGain(cable)).unwrap();
    // Half is unity: the gain is four times the square of the value.
    for (at, value) in [(0.0, 0.0), (2.0, 0.5), (4.0, 0.5)] {
        b.song.add_envelope_point(envelope, At { at, value, shape: Shape::Line }).unwrap();
    }
    let song = Arc::new(b.build());
    for point in [Point::Master, Point::Cable(cable)] {
        let [left, _] = hear(&mut engine, &Render { point, ..everything(&song) });
        for beat in [0.0, 0.5, 1.0, 1.5, 2.0, 3.5] {
            let value = (beat / 4.0f64).min(0.5);
            near(left[(beat * BEAT as f64) as usize], (0.4 * value * value) as f32);
        }
        let step = left.windows(2).map(|pair| (pair[1] - pair[0]).abs()).fold(0.0, f32::max);
        assert!(step < 1e-5, "the greatest step is {step}");
    }
    // A pattern alone does not heed the song's envelopes: the cable has its own gain.
    let pattern = song.patterns[0].id;
    let [left, _] = hear(&mut engine, &of_pattern(&song, pattern));
    assert_eq!(left[BEAT], 0.1);
}

/// A macro whose first knob moves the voice of the gate through a curve that turns it round.
fn with_knob(engine: &mut hum_engine::Engine) -> (Builder, ParamTarget, ParamTarget) {
    let Held { mut b, gate } = held(engine);
    let knobs = b.song.add_machine("Knobs", MachineKind::Macro, (0, 0)).unwrap();
    let (knob, voice) = (ParamTarget { machine: knobs, param: 0 }, ParamTarget { machine: gate, param: VOICE });
    b.song.connect_control(knob, voice, Transfer::range(1.0, 0.0)).unwrap();
    (b, knob, voice)
}

#[test]
fn a_control_cable_moves_its_target_through_its_curve() {
    let mut engine = engine();
    let (mut b, knob, _) = with_knob(&mut engine);
    let lane = b.song.lanes[0].id;
    let envelope = b.song.add_envelope(lane, EnvTarget::Param(knob)).unwrap();
    for (at, value) in [(0.0, 1.0), (1.0, 0.0), (2.0, 0.6666667)] {
        b.song.add_envelope_point(envelope, At { at, value, shape: Shape::Hold }).unwrap();
    }
    let [left, _] = hear(&mut engine, &everything(&Arc::new(b.build())));
    for (beat, voice) in [(0.0, 0.0), (0.9, 0.0), (1.0, 3.0), (1.9, 3.0), (2.0, 1.0), (3.9, 1.0)] {
        near(left[(beat * BEAT as f64) as usize], 0.1 * voice);
    }
}

#[test]
fn a_knob_moved_by_hand_moves_what_hangs_on_it() {
    let mut engine = engine();
    let (b, knob, voice) = with_knob(&mut engine);
    engine.set_song(&Arc::new(b.build()));
    assert_eq!(engine.param_now(voice), Some(1.0));
    engine.set_param(knob, 0.0);
    assert_eq!((engine.param_now(knob), engine.param_now(voice)), (Some(0.0), Some(3.0)));
    engine.set_param(knob, 1.0);
    assert_eq!((engine.param_now(knob), engine.param_now(voice)), (Some(1.0), Some(0.0)));
    engine.set_param(voice, 2.0);
    assert_eq!((engine.param_now(knob), engine.param_now(voice)), (Some(1.0), Some(2.0)));
}

#[test]
fn the_song_can_be_played_by_hand() {
    let mut engine = engine();
    let Held { b, gate } = held(&mut engine);
    engine.set_song(&Arc::new(b.build()));
    let (mut left, mut right) = ([0.0; 700], [0.0; 700]);
    engine.note_on(1, 60, 0.5);
    engine.pull(&mut left, &mut right);
    assert_eq!((left[LATE - 1], left[LATE], left[699]), (0.0, 0.05, 0.05));
    assert_eq!(engine.level(Point::Machine { machine: gate, port: HELD }), (0.05, 0.05));
    engine.note_off(1, 60);
    engine.pull(&mut left, &mut right);
    assert_eq!((left[LATE - 1], left[LATE], left[699]), (0.05, 0.0, 0.0));
    engine.note_on(1, 60, 0.5);
    engine.hush();
    engine.pull(&mut left, &mut right);
    assert_eq!(left[699], 0.0);
    // An instrument that is not there.
    engine.note_on(99, 60, 0.5);
    engine.note_off(99, 60);
}

#[test]
fn notes_are_seen_on_as_many_cables_as_one_looks_at_one_after_the_other() {
    let mut engine = engine();
    let mut b = Builder::new("Seen", 120.0);
    let hub = b.song.add_machine("Hub", MachineKind::NoteHub, (0, 0)).unwrap();
    let number = b.instrument(hub);
    let gates: Vec<_> = (0..70).map(|n| add_gate(&mut engine, &mut b, &format!("Gate {n}"))).collect();
    let cables: Vec<_> = gates.iter().map(|gate| b.song.connect_notes(hub, *gate, NoteRule::default()).unwrap()).collect();
    engine.set_song(&Arc::new(b.build()));
    for cable in cables {
        let mut seen = Vec::new();
        engine.notes_seen(cable, &mut seen);
        assert_eq!(seen, [], "nobody looked before");
        engine.note_on(number, 60, 0.5);
        engine.pull(&mut [0.0; 64], &mut [0.0; 64]);
        engine.note_off(number, 60);
        engine.pull(&mut [0.0; 64], &mut [0.0; 64]);
        engine.notes_seen(cable, &mut seen);
        let seen: Vec<_> = seen.iter().map(|note| (note.key, note.velocity)).collect();
        assert_eq!(seen, [(60, 0.5), (60, 0.0)]);
    }
}

#[test]
fn a_value_that_waits_for_late_sound_has_arrived_before_it_is_asked_for() {
    let mut engine = engine();
    let mut b = Builder::new("Late", 120.0);
    // Together they are late by some blocks.
    let effects: Vec<_> = (0..80).map(|n| add(&mut engine, &mut b, FIXTURE, &format!("Effect {n}"))).collect();
    for pair in effects.windows(2) {
        b.through(pair[0], pair[1]);
    }
    // Of a value that a cable brings only the plugin can tell.
    let knobs = b.song.add_machine("Knobs", MachineKind::Macro, (0, 0)).unwrap();
    let (knob, gain) = (ParamTarget { machine: knobs, param: 0 }, ParamTarget { machine: effects[79], param: GAIN });
    b.song.connect_control(knob, gain, Transfer::identity()).unwrap();
    let mut song = b.build();
    engine.set_song(&Arc::new(song.clone()));
    assert_eq!(engine.latency() as usize, 80 * LATE);
    engine.set_param(knob, 0.25);
    assert_eq!(engine.param_now(gain), Some(0.5));
    engine.set_param(knob, 0.75);
    engine.capture(&mut song);
    assert_eq!(song.machine(gain.machine).unwrap().param(GAIN).unwrap().value, 1.5);
}

#[test]
fn a_song_that_moves_a_parameter_starts_with_its_own_value_every_time() {
    let mut engine = engine();
    let Held { mut b, gate } = held(&mut engine);
    let voice = ParamTarget { machine: gate, param: VOICE };
    let number = b.song.instruments[0].number;
    let tracks = [TrackSpec::notes("Gate", number, 1).value(gate, VOICE)];
    // The voice goes from 0 to 3 and stands at 1.
    let still = b.song.clone();
    let moving = b.pattern("B", 4, &tracks, "00: C-4 .. 7F \n 02: ...  FF");
    b.play(moving, 0.0);
    engine.set_song(&Arc::new(b.song.clone()));
    let first = |engine: &mut hum_engine::Engine, what| {
        engine.play(what);
        let [left, _] = pull(engine, BEAT, &[512]);
        engine.stop();
        assert_eq!(engine.param_now(voice), Some(3.0), "it is left where it was");
        (left[0], left[BEAT - 1])
    };
    let song = Play::Song { from: 0.0 };
    let expected = first(&mut engine, song);
    near(expected.1 - expected.0, 0.2);
    assert_eq!(first(&mut engine, song), expected);
    let alone = Play::Pattern { pattern: moving, from_row: 0, looped: true };
    let expected = first(&mut engine, alone);
    near(expected.0, 0.1);
    assert_eq!(first(&mut engine, alone), expected);
    // Nor does it matter how one gets to a place.
    engine.play(song);
    pull(&mut engine, BEAT, &[512]);
    engine.seek(2.0);
    engine.pull(&mut [0.0; 512], &mut [0.0; 512]);
    assert_eq!(engine.param_now(voice), Some(3.0), "as the pattern before left it");
    engine.seek(0.0);
    pull(&mut engine, BEAT, &[512]);
    // Once nothing in the song moves it any more it is where the song says.
    engine.set_song(&Arc::new(still));
    engine.stop();
    assert_eq!(engine.param_now(voice), Some(1.0));
}

#[test]
fn a_song_that_is_played_again_while_it_plays_begins_with_its_own_tempo_and_volume() {
    let mut engine = engine();
    let mut b = Builder::new("Again", 120.0);
    let gate = add_gate(&mut engine, &mut b, "Gate");
    let number = b.instrument(gate);
    // From row 2 on it is faster and quieter, and stays so to the end and beyond.
    let pattern = b.pattern("A", 8, &[TrackSpec::notes("Gate", number, 1)], "00: C-4 .. 7F \n 02: ... .. .. .. .. TFA V20");
    b.play(pattern, 0.0);
    engine.set_song(&Arc::new(b.build()));
    let song = Play::Song { from: 0.0 };
    engine.play(song);
    let first = pull(&mut engine, 3 * BEAT, &[512]);
    assert!(engine.status().tempo > 200.0 && peak(&first[0][BEAT..]) < 0.5 * first[0][0], "the commands did something");
    engine.play(song);
    let again = pull(&mut engine, 3 * BEAT, &[512]);
    // But for the first 5 ms, in which the volume goes up again.
    assert_same(&first.map(|side| side[240..].to_vec()), &again.map(|side| side[240..].to_vec()));
    engine.play(song);
    engine.pull(&mut [0.0; 64], &mut [0.0; 64]);
    assert_eq!(engine.status().tempo, 120.0);
}

#[test]
fn a_value_set_by_hand_while_a_plugin_is_away_for_a_restart_reaches_it_when_it_is_back() {
    // At this rate a machine is turned down before it is taken out in 40 frames, and the values for one that gets its
    // sound late wait for longer than that.
    let mut engine = hum_engine::Engine::new(plugins(), 8_000);
    let mut b = Builder::new("Away", 120.0);
    let gate = add_gate(&mut engine, &mut b, "Gate");
    let effect = add(&mut engine, &mut b, FIXTURE, "Effect");
    let cable = b.song.cables_out_of(gate).next().unwrap().id;
    b.song.disconnect(cable).unwrap();
    b.song.connect_audio((gate, HELD), (effect, 0)).unwrap();
    let mut song = b.build();
    engine.set_song(&Arc::new(song.clone()));
    let restart = |machine| ParamTarget { machine, param: COMMAND };
    engine.set_param(restart(gate), 3.0);
    let mut playback = engine.hand_out().unwrap();
    let mut play = |frames: usize| playback.process(&mut vec![0.0; frames], &mut vec![0.0; frames]);
    engine.set_param(restart(effect), 3.0);
    (0..4).for_each(|_| play(48));
    let mut news = news(&mut engine);
    assert_eq!(news, []);
    // It is on its way out now, and the value comes to an empty place.
    let voice = ParamTarget { machine: effect, param: VOICE };
    engine.set_param(voice, 2.0);
    (0..8).for_each(|_| play(48));
    for _ in 0..8 {
        engine.happened(&mut news);
        play(48);
    }
    engine.happened(&mut news);
    assert_eq!((engine.param_now(voice), news), (Some(2.0), vec![]));
    engine.capture(&mut song);
    assert_eq!(song.machine(effect).unwrap().param(VOICE).unwrap().value, 2.0);
    engine.take_back(playback);
}
