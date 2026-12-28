//! What plugins hold gets into the song and its file and back out, and what is missing is kept.

mod common;

use common::*;
use hum_engine::Engine;
use hum_link::{Happened, Link, Render};
use hum_song::{Blob, Builder, MachineId, ParamTarget, Ports, Song, TrackSpec};
use std::sync::Arc;

/// Commands that the fixture takes, see `fixture_commands.rs` of plugin-host.
const TURN: f64 = 2.0;
const METER_UP: f64 = 20.0;
const NO_SAVE: f64 = 21.0;

fn note_song(b: &mut Builder, machine: MachineId) {
    let number = b.instrument(machine);
    let pattern = b.pattern("A", 8, &[TrackSpec::notes("Notes", number, 1)], "00: C-3 .. 7F \n 04: === \n 06: G-3");
    b.play(pattern, 0.0);
}

#[test]
fn a_song_sounds_the_same_after_its_plugins_were_captured_saved_and_loaded() {
    let folder = Folder::new();
    let mut engine = engine();
    let mut b = Builder::new("Kept", 125.0);
    let growl = add(&mut engine, &mut b, "com.dsds.growl", "Growl");
    let echo = add(&mut engine, &mut b, "com.dsds.repeater", "Repeater");
    b.through(growl, echo);
    note_song(&mut b, growl);
    let mut song = b.build();
    engine.set_song(&Arc::new(song.clone()));
    // Some knobs moved by hand, as in the plugins' windows.
    for machine in [growl, echo] {
        let params = song.machine(machine).unwrap().params.clone();
        for param in params.iter().filter(|param| param.automatable && !param.stepped).step_by(5) {
            engine.set_param(ParamTarget { machine, param: param.id }, param.min + 0.6 * (param.max - param.min));
        }
    }
    engine.capture(&mut song);
    assert!(song.machine(growl).unwrap().state.is_some());
    let what = Render { tail: 0.5, ..everything(&Arc::new(song.clone())) };
    let heard = hear(&mut engine, &what);
    assert!(peak(&heard[0]) > 0.01);

    let file = folder.file("song.hum");
    hum_song::save(&song, &file).unwrap();
    let loaded = hum_song::load(&file).unwrap().song;
    assert_eq!(loaded.machines, song.machines);
    let mut other = common::engine();
    let again = hear(&mut other, &Render { song: Arc::new(loaded.clone()), ..what });
    assert_same(&heard, &again);
    // Nothing moves on the way through a second engine either.
    let mut twice = loaded.clone();
    other.set_song(&Arc::new(loaded.clone()));
    other.capture(&mut twice);
    for (before, after) in loaded.machines.iter().zip(&twice.machines) {
        assert_eq!(before.params, after.params);
    }
}

#[test]
fn capturing_twice_changes_nothing_the_second_time() {
    let mut engine = engine();
    let mut b = Builder::new("Twice", 125.0);
    let synth = add(&mut engine, &mut b, "com.dsds.growl", "Growl");
    let mut song = b.build();
    engine.set_song(&Arc::new(song.clone()));
    engine.capture(&mut song);
    let first = song.clone();
    engine.set_song(&Arc::new(first.clone()));
    engine.capture(&mut song);
    assert!(Arc::ptr_eq(&first.machines[1], &song.machines[1]), "the machine is left as it is");
    assert_eq!(first.machines[1].id, synth);
}

#[test]
fn a_parameter_that_the_song_moves_is_kept_as_the_song_has_it() {
    let mut engine = engine();
    let mut b = Builder::new("Moved", 125.0);
    let gate = add_gate(&mut engine, &mut b, "Gate");
    let number = b.instrument(gate);
    let tracks = [TrackSpec::notes("Gate", number, 1).value(gate, GAIN)];
    let pattern = b.pattern("A", 4, &tracks, "00: C-4 .. 7F  FF");
    b.play(pattern, 0.0);
    let mut song = b.build();
    engine.set_song(&Arc::new(song.clone()));
    engine.play(hum_link::Play::Song { from: 0.0 });
    engine.pull(&mut [0.0; 100], &mut [0.0; 100]);
    assert_eq!(engine.param_now(ParamTarget { machine: gate, param: GAIN }), Some(2.0));
    engine.capture(&mut song);
    assert_eq!(song.machine(gate).unwrap().param(GAIN).unwrap().value, 1.0);
}

/// A plugin that is nowhere, with a state and a value of its own, beside a gate.
fn with_missing(engine: &mut hum_engine::Engine) -> (Builder, MachineId) {
    let mut b = Builder::new("Missing", 125.0);
    let gate = add_gate(engine, &mut b, "Gate");
    let name = |name: &str| vec![name.to_owned()];
    let ports = Ports { audio_in: name("In"), audio_out: name("Out"), note_in: name("Notes"), note_out: name("Notes") };
    let missing = b.plugin("Gone", "nowhere.gone", ports, vec![hum_song::Param::unit(7, "Knob")]);
    b.song.machine_mut(missing).unwrap().state = Some(Blob::from_bytes(vec![1, 2, 3]));
    let numbers = [b.instrument(gate), b.instrument(missing)];
    let tracks = [TrackSpec::notes("Gate", numbers[0], 1), TrackSpec::notes("Gone", numbers[1], 1).value(missing, 7)];
    let pattern = b.pattern("A", 4, &tracks, "00: C-4 .. 7F | C-4 .. 7F  FF");
    b.play(pattern, 0.0);
    (b, missing)
}

#[test]
fn a_song_with_a_missing_plugin_plays_the_rest_says_so_and_keeps_what_it_knows_of_it() {
    let mut engine = engine();
    let (b, missing) = with_missing(&mut engine);
    let song = b.build();
    let failed = |news: &[Happened]| {
        let of = news.iter().filter(|happened| matches!(happened, Happened::MachineFailed { machine, .. } if *machine == missing));
        assert_eq!((of.count(), news.len()), (1, 1), "{news:?}");
        let [Happened::MachineFailed { why, .. }] = news else { unreachable!() };
        assert!(why.contains("Gone"), "{why}");
    };
    let rendered = hear(&mut engine, &everything(&Arc::new(song.clone())));
    assert_eq!(rendered[0][100], 0.1);
    failed(&news(&mut engine));
    engine.set_song(&Arc::new(song.clone()));
    failed(&news(&mut engine));
    let target = ParamTarget { machine: missing, param: 7 };
    engine.set_param(target, 0.5);
    let mut captured = song.clone();
    engine.capture(&mut captured);
    assert_eq!(captured.machine(missing), song.machine(missing));
    let folder = Folder::new();
    let file = folder.file("song.hum");
    hum_song::save(&captured, &file).unwrap();
    assert_eq!(hum_song::load(&file).unwrap().song.machine(missing), song.machine(missing));
    // Edits of the rest of the song do not bring it up again.
    captured.title = "Another".to_owned();
    engine.set_song(&Arc::new(captured));
    assert_eq!(news(&mut engine), []);
}

#[test]
fn a_state_that_the_plugin_refuses_makes_a_stand_in_and_stays_in_the_song() {
    let mut engine = engine();
    let mut b = Builder::new("Refused", 125.0);
    let gate = add_gate(&mut engine, &mut b, "Gate");
    note_song(&mut b, gate);
    let good = b.song.clone();
    b.song.machine_mut(gate).unwrap().state = Some(Blob::from_bytes("no state of mine".into()));
    let mut song = b.build();
    assert_eq!(peak(&hear(&mut engine, &everything(&Arc::new(song.clone())))[0]), 0.0);
    assert!(matches!(news(&mut engine)[..], [Happened::MachineFailed { machine, .. }] if machine == gate));
    // The same when it comes while the plugin is there, and undo brings the plugin back.
    engine.set_song(&Arc::new(good.clone()));
    engine.set_song(&Arc::new(song.clone()));
    assert!(matches!(news(&mut engine)[..], [Happened::MachineFailed { machine, .. }] if machine == gate));
    let before = song.clone();
    engine.capture(&mut song);
    assert_eq!(song, before);
    engine.set_song(&Arc::new(good));
    assert_eq!(engine.param_now(ParamTarget { machine: gate, param: GAIN }), Some(1.0));
}

#[test]
fn a_plugin_that_was_missing_is_loaded_once_it_is_found() {
    let folder = Folder::new();
    let mut plugins = plugins();
    let there = plugins.files.iter().find(|file| file.ends_with("libplugin_fixture.so")).unwrap().clone();
    let song = {
        let mut engine = engine();
        let mut b = Builder::new("Later", 125.0);
        let gate = add_gate(&mut engine, &mut b, "Gate");
        note_song(&mut b, gate);
        b.build()
    };
    let later = folder.file("later.clap");
    plugins.files = Vec::new();
    plugins.folders = vec![folder.0.clone()];
    let mut engine = hum_engine::Engine::new(plugins, RATE);
    engine.set_song(&Arc::new(song.clone()));
    assert_eq!(news(&mut engine).len(), 1);
    std::fs::copy(there, later).unwrap();
    assert_eq!(engine.rescan(), Ok(1));
    assert_eq!(engine.plugins()[0].id, FIXTURE);
    let gate = song.machines[1].id;
    assert_eq!(engine.param_now(ParamTarget { machine: gate, param: GAIN }), Some(1.0));
    assert_eq!(news(&mut engine), []);
}

/// A gate that has been captured, so that the engine has nothing left to ask of it.
fn captured_gate(engine: &mut Engine) -> (Song, MachineId) {
    let mut b = Builder::new("Kept", 125.0);
    let gate = add_gate(engine, &mut b, "Gate");
    let mut song = b.build();
    engine.set_song(&Arc::new(song.clone()));
    engine.capture(&mut song);
    engine.set_song(&Arc::new(song.clone()));
    (song, gate)
}

fn state(song: &Song, machine: MachineId) -> &str {
    std::str::from_utf8(song.machine(machine).unwrap().state.as_ref().unwrap().as_bytes()).unwrap()
}

#[test]
fn a_value_that_a_plugin_reports_makes_its_state_due_for_saving() {
    let mut engine = engine();
    let (mut song, gate) = captured_gate(&mut engine);
    let command = ParamTarget { machine: gate, param: COMMAND };
    // Its meter does not: it moves all the time. Nor does a value from here, which the song has anyway.
    engine.set_param(ParamTarget { machine: gate, param: VOICE }, 2.0);
    engine.set_param(command, METER_UP);
    assert_eq!(news(&mut engine), []);
    engine.capture(&mut song);
    assert_eq!(state(&song, gate), "fixture 1 1");
    engine.set_param(command, TURN);
    let news = news(&mut engine);
    assert!(!news.is_empty() && !news.contains(&Happened::StateChanged(gate)), "no more than the move is news: {news:?}");
    engine.capture(&mut song);
    assert_eq!(state(&song, gate), "fixture 0.25 2");
}

#[test]
fn a_plugin_that_cannot_save_its_state_is_named_once_and_asked_again() {
    let mut engine = engine();
    let (mut song, gate) = captured_gate(&mut engine);
    let command = ParamTarget { machine: gate, param: COMMAND };
    engine.set_param(ParamTarget { machine: gate, param: GAIN }, 0.5);
    engine.set_param(command, NO_SAVE);
    assert_eq!(news(&mut engine), [Happened::StateChanged(gate)]);
    engine.capture(&mut song);
    assert_eq!((state(&song, gate), engine.not_captured()), ("fixture 1 1", vec![gate]));
    // The plugin may log an error of its own besides, under its own name.
    let told = |engine: &mut Engine| {
        news(engine).iter().filter(|news| matches!(news, Happened::Message(text) if text.starts_with("Gate: "))).count()
    };
    assert_eq!(told(&mut engine), 1);
    engine.capture(&mut song);
    assert_eq!((told(&mut engine), engine.not_captured()), (0, vec![gate]), "told once, and still due");
    // It says nothing when it can do it again.
    engine.set_param(command, NO_SAVE);
    assert_eq!(news(&mut engine), []);
    engine.capture(&mut song);
    assert_eq!((state(&song, gate), engine.not_captured()), ("fixture 0.5 1", vec![]));
}

#[test]
fn a_plugin_that_has_no_state_to_save_is_nothing_to_speak_of() {
    let folder = Folder::new();
    let mut plugins = plugins();
    let there = plugins.files.iter().find(|file| file.ends_with("libplugin_fixture.so")).unwrap().clone();
    let file = folder.file("stateless.clap");
    std::fs::copy(there, &file).unwrap();
    plugins.files = vec![file];
    let mut engine = Engine::new(plugins, RATE);
    let mut b = Builder::new("Stateless", 125.0);
    let gate = add_gate(&mut engine, &mut b, "Gate");
    let mut song = b.build();
    engine.set_song(&Arc::new(song.clone()));
    engine.capture(&mut song);
    assert_eq!(song.machine(gate).unwrap().state, None);
    assert_eq!((news(&mut engine), engine.not_captured()), (vec![], vec![]));
}
