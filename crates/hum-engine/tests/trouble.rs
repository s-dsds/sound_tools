//! Plugins that crash, fail and change under the engine's hands.

mod common;

use common::*;
use hum_engine::{Engine, Plugins};
use hum_link::{Happened, Link};
use hum_song::{Builder, MachineId, ParamTarget, Song};
use plugin_host::ChildScan;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// Commands that the fixture takes as the value of its parameter 99.
const RESTART: f64 = 3.0;
const MORE_PORTS: f64 = 12.0;
const FAIL: f64 = 14.0;

fn command(engine: &mut Engine, machine: MachineId, value: f64) {
    engine.set_param(ParamTarget { machine, param: 99 }, value);
}

/// Two gates that hold a note by hand.
fn two_gates(engine: &mut Engine) -> (Song, [MachineId; 2]) {
    let mut b = Builder::new("Trouble", 120.0);
    let gates = [add_gate(engine, &mut b, "One"), add_gate(engine, &mut b, "Two")];
    gates.iter().for_each(|gate| _ = b.instrument(*gate));
    let song = b.build();
    engine.set_song(&Arc::new(song.clone()));
    (song, gates)
}

/// The program that looks into plugin files, and the file of a plugin that works.
fn child() -> (ChildScan, PathBuf) {
    let file = plugins().files.into_iter().find(|file| file.ends_with("libplugin_fixture.so")).unwrap();
    let scan = ChildScan { program: file.with_file_name("render"), args: vec!["--scan".into()], timeout: Duration::from_secs(60) };
    (scan, file)
}

#[test]
fn a_plugin_that_crashes_as_it_is_looked_at_takes_nothing_along_and_the_list_is_there_at_the_next_start() {
    let (folder, cache) = (Folder::new(), Folder::new());
    let (scan, fixture) = child();
    std::fs::copy(&fixture, folder.file("fine.clap")).unwrap();
    std::fs::copy(&fixture, folder.file("crash.clap")).unwrap();
    let catalog = cache.file("plugins.json");
    let from = Plugins { folders: vec![folder.0.clone()], files: Vec::new(), scan: Some(scan), catalog: Some(catalog), ..plugins() };
    let mut first = Engine::new(from.clone(), RATE);
    assert_eq!(first.plugins(), []);
    assert_eq!(first.rescan(), Ok(1));
    assert!(matches!(&news(&mut first)[..], [Happened::Message(why)] if why.contains("crash.clap")));
    let found = first.plugins();
    assert_eq!((found.len(), &found[0].id[..], found[0].instrument), (1, FIXTURE, true));
    // Nothing is looked for now, and all is known.
    let nobody = ChildScan { program: "/nowhere/at/all".into(), ..from.scan.clone().unwrap() };
    let mut second = Engine::new(Plugins { scan: Some(nobody), ..from }, RATE);
    assert_eq!(second.plugins(), found);
    assert_eq!(second.template("clap", FIXTURE).unwrap().plugin.path, folder.file("fine.clap").to_str().unwrap());
}

#[test]
fn a_song_that_names_the_file_of_its_plugin_needs_no_search() {
    let (scan, fixture) = child();
    let song = two_gates(&mut engine()).0;
    let elsewhere = Plugins { files: Vec::new(), scan: Some(scan), ..plugins() };
    let path = |song: &Song| match &song.machines[1].kind {
        hum_song::MachineKind::Plugin(plugin) => plugin.path.clone(),
        _ => unreachable!(),
    };
    let with_path = |to: &str| {
        let mut song = song.clone();
        for machine in song.machines.iter_mut().skip(1) {
            let hum_song::MachineKind::Plugin(plugin) = &mut Arc::make_mut(machine).kind else { unreachable!() };
            plugin.path = to.to_owned();
        }
        song
    };
    let there = with_path(fixture.to_str().unwrap());
    assert!(path(&there).ends_with("libplugin_fixture.so"));
    let mut engine = Engine::new(elsewhere.clone(), RATE);
    engine.set_song(&Arc::new(there));
    assert_eq!(news(&mut engine), []);
    // A file that is something else now does not count, nor does one that would crash.
    let folder = Folder::new();
    let crash = folder.file("crash.clap");
    std::fs::copy(&fixture, &crash).unwrap();
    for file in [concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"), crash.to_str().unwrap()] {
        let mut engine = Engine::new(elsewhere.clone(), RATE);
        engine.set_song(&Arc::new(with_path(file)));
        assert_eq!(news(&mut engine).len(), 2);
    }
}

#[test]
fn a_plugin_that_fails_while_it_plays_is_silent_and_reported_and_the_others_play_on() {
    let mut engine = engine();
    let (_, gates) = two_gates(&mut engine);
    engine.note_on(1, 60, 1.0);
    engine.note_on(2, 60, 1.0);
    assert_eq!(pull(&mut engine, 600, &[600])[0][599], 0.2);
    command(&mut engine, gates[0], FAIL);
    let news = news(&mut engine);
    assert!(matches!(&news[..], [Happened::MachineFailed { machine, .. }, Happened::Message(_)] if *machine == gates[0]), "{news:?}");
    let sound = pull(&mut engine, 2_000, &[500]);
    assert!(sound[0].iter().all(|sample| *sample >= 0.1), "the second one plays");
}

#[test]
fn a_plugin_that_is_later_after_a_restart_is_waited_for_from_then_on() {
    let mut engine = engine();
    let (_, gates) = two_gates(&mut engine);
    assert_eq!(engine.latency() as usize, LATE);
    engine.note_on(2, 60, 1.0);
    pull(&mut engine, 600, &[600]);
    // It says that it is late by 64 frames now. That is not true, but the other one waits.
    command(&mut engine, gates[0], RESTART);
    assert_eq!(engine.latency() as usize, 2 * LATE);
    pull(&mut engine, 2_000, &[500]);
    engine.note_off(2, 60);
    let mut left = [1.0; 200];
    engine.pull(&mut left, &mut [0.0; 200]);
    assert_eq!((left[2 * LATE - 1], left[2 * LATE]), (0.1, 0.0));
}

#[test]
fn a_plugin_that_gets_another_output_is_captured_with_it_and_it_can_be_cabled() {
    let mut engine = engine();
    let (mut song, gates) = two_gates(&mut engine);
    command(&mut engine, gates[0], MORE_PORTS);
    // It asks for a restart, and says after it what there is.
    let news = news(&mut engine);
    assert!(news.contains(&Happened::ShapeChanged(gates[0])), "{news:?}");
    engine.capture(&mut song);
    let ports = &song.machine(gates[0]).unwrap().ports.audio_out;
    assert_eq!(ports.len(), 4, "{ports:?}");
    let master = song.master_id();
    song.connect_audio((gates[0], 3), master).unwrap();
    engine.set_song(&Arc::new(song));
    pull(&mut engine, 2_000, &[500]);
    assert_eq!(pull(&mut engine, 100, &[100])[0][99], 0.5, "this one gives 0.5 all the time");
}
