//! The sounds that a plugin brings, chosen from outside of its window.

mod common;

use common::*;
use hum_link::{Happened, Link, Play};
use hum_song::{Blob, Builder, MachineId, ParamTarget, Song, Transfer};
use std::sync::Arc;

fn gate_song(engine: &mut hum_engine::Engine) -> (Song, MachineId) {
    let mut b = Builder::new("Sounds", 120.0);
    let gate = add_gate(engine, &mut b, "Gate");
    (b.build(), gate)
}

#[test]
fn a_plugins_sounds_are_listed_and_the_one_that_is_loaded_gets_into_the_song() {
    let mut engine = engine();
    let (mut song, gate) = gate_song(&mut engine);
    let gain = ParamTarget { machine: gate, param: GAIN };
    assert_eq!(engine.sounds(gate), [], "nothing is there yet");
    engine.set_song(&Arc::new(song.clone()));
    let sounds = engine.sounds(gate);
    let names: Vec<_> = sounds.iter().map(|(group, name)| (&group[..], &name[..])).collect();
    assert_eq!(names, [("Levels", "Quiet"), ("Levels", "Loud"), ("Tones", "Bright"), ("Tones", "Broken")]);
    engine.load_sound(gate, 1).unwrap();
    assert_eq!(engine.param_now(gain), Some(2.0));
    assert_eq!(news(&mut engine), [Happened::StateChanged(gate)]);
    engine.capture(&mut song);
    let machine = song.machine(gate).unwrap();
    assert_eq!((machine.param(GAIN).unwrap().value, &machine.state), (2.0, &Some(Blob::from_bytes("fixture 2 1".into()))));
    // It cannot load every one, and says so. Then all stays as it is.
    for (machine, index) in [(gate, 3), (gate, 4), (song.master_id(), 0), (MachineId(99), 0)] {
        let why = engine.load_sound(machine, index).unwrap_err();
        assert!(why.len() > 10, "{why}");
    }
    assert_eq!(engine.sounds(song.master_id()), []);
    assert_eq!(engine.param_now(gain), Some(2.0));
}

#[test]
fn a_value_that_was_on_its_way_does_not_survive_the_sound_or_state_that_came_after_it() {
    let mut engine = engine();
    let (mut song, gate) = gate_song(&mut engine);
    let gain = ParamTarget { machine: gate, param: GAIN };
    engine.set_song(&Arc::new(song.clone()));
    // While the song plays nothing arrives before the next block.
    engine.play(Play::Song { from: 0.0 });
    let block = |engine: &mut hum_engine::Engine| assert!(engine.pull(&mut [0.0; 64], &mut [0.0; 64]));
    block(&mut engine);
    engine.set_param(gain, 0.25);
    engine.load_sound(gate, 0).unwrap();
    assert_eq!(engine.param_now(gain), Some(0.5));
    block(&mut engine);
    assert_eq!(engine.param_now(gain), Some(0.5));
    engine.set_param(gain, 0.25);
    song.machine_mut(gate).unwrap().state = Some(Blob::from_bytes("fixture 1.5 1".into()));
    song.set_param(gain, 1.5).unwrap();
    engine.set_song(&Arc::new(song.clone()));
    block(&mut engine);
    assert_eq!(engine.param_now(gain), Some(1.5));
}

#[test]
fn what_was_captured_is_not_sent_back_when_the_song_comes_with_it() {
    let mut engine = engine();
    let mut b = Builder::new("Sounds", 120.0);
    let gates = [add_gate(&mut engine, &mut b, "One"), add_gate(&mut engine, &mut b, "Two")];
    let [gain, voice] = [(gates[0], GAIN), (gates[1], VOICE)].map(|(machine, param)| ParamTarget { machine, param });
    b.song.connect_control(gain, voice, Transfer::identity()).unwrap();
    let mut song = b.build();
    engine.set_song(&Arc::new(song.clone()));
    engine.load_sound(gates[0], 1).unwrap();
    engine.capture(&mut song);
    engine.set_param(voice, 0.5);
    engine.set_song(&Arc::new(song));
    // Another value for the first gate would have moved it through the cable.
    assert_eq!(engine.param_now(voice), Some(0.5));
}
