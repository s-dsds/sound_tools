//! Plugins that crash, fail and change under the engine's hands.

mod common;

use common::*;
use hum_engine::{Engine, Plugins};
use hum_link::{Happened, Link, Play};
use hum_song::{Builder, MachineId, ParamTarget, Song};
use plugin_host::ChildScan;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// Commands that the fixture takes as the value of its parameter 99.
const RESTART: f64 = 3.0;
const MORE_PORTS: f64 = 12.0;
const FAIL: f64 = 14.0;
const STAY_DOWN: f64 = 22.0;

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

#[test]
fn a_file_that_failed_is_looked_into_again_when_somebody_asks_for_it_but_not_at_the_next_start() {
    let (folder, cache) = (Folder::new(), Folder::new());
    let (render, fixture) = child();
    std::fs::copy(&fixture, folder.file("fine.clap")).unwrap();
    // It fails as long as something that it needs is not installed, and every look is counted.
    let (library, looks) = (cache.file("library"), cache.file("looks"));
    let script = format!("echo >> '{}'; [ -e '{}' ] || exit 1; exec \"$0\" --scan \"$1\"", looks.display(), library.display());
    let scan = ChildScan { program: "/bin/sh".into(), args: vec!["-c".into(), script.into(), render.program.into()], ..render };
    let looks = || std::fs::read(&looks).unwrap().len();
    let catalog = Some(cache.file("plugins.json"));
    let from = Plugins { folders: vec![folder.0.clone()], files: Vec::new(), scan: Some(scan), catalog, ..plugins() };
    assert_eq!((Engine::new(from.clone(), RATE).rescan(), looks()), (Ok(0), 1));
    std::fs::write(&library, "").unwrap();
    let mut next = Engine::new(from.clone(), RATE);
    assert_eq!((next.rescan(), looks()), (Ok(0), 1), "a plugin that hangs costs its time only once");
    assert_eq!((next.rescan(), looks()), (Ok(1), 2));
    assert_eq!((next.rescan(), looks()), (Ok(1), 2), "nothing is wrong with it now");
    // A program that only lists them asks at once.
    std::fs::remove_file(&library).unwrap();
    std::fs::remove_file(from.catalog.as_ref().unwrap()).unwrap();
    assert_eq!((Engine::new(from.clone(), RATE).rescan(), looks()), (Ok(0), 3));
    std::fs::write(&library, "").unwrap();
    assert_eq!((Engine::new(Plugins { again: true, ..from }, RATE).rescan(), looks()), (Ok(1), 4));
}

/// The program that looks into plugin files, and the file of a plugin that works.
fn child() -> (ChildScan, PathBuf) {
    let file = plugins().files.into_iter().find(|file| file.ends_with("libplugin_fixture.so")).unwrap();
    let scan = ChildScan { program: file.with_file_name("hum-render"), args: vec!["--scan".into()], timeout: Duration::from_secs(60) };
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

/// The two gates, with all plugins said to be in this file.
fn gates_in(file: &str) -> Arc<Song> {
    let mut song = two_gates(&mut engine()).0;
    for machine in song.machines.iter_mut().skip(1) {
        let hum_song::MachineKind::Plugin(plugin) = &mut Arc::make_mut(machine).kind else { unreachable!() };
        plugin.path = file.to_owned();
    }
    Arc::new(song)
}

#[test]
fn a_song_that_names_the_file_of_its_plugin_in_a_plugin_folder_needs_no_search() {
    let (scan, fixture) = child();
    let folder = Folder::new();
    // Under a name that no search would find it by.
    let (named, crash) = (folder.file("fine.so"), folder.file("crash.clap"));
    std::fs::copy(&fixture, &named).unwrap();
    let from = Plugins { files: Vec::new(), folders: vec![folder.0.clone()], scan: Some(scan), ..plugins() };
    let mut engine = Engine::new(from.clone(), RATE);
    engine.set_song(&gates_in(named.to_str().unwrap()));
    assert_eq!(news(&mut engine), []);
    // A file that is something else now does not count, nor does one that would crash.
    std::fs::copy(&fixture, &crash).unwrap();
    std::fs::write(folder.file("text.clap"), "no plugin").unwrap();
    for file in [folder.file("text.clap"), crash] {
        let mut engine = Engine::new(from.clone(), RATE);
        engine.set_song(&gates_in(file.to_str().unwrap()));
        let failed = news(&mut engine).into_iter().filter(|one| matches!(one, Happened::MachineFailed { .. })).count();
        assert_eq!(failed, 2);
    }
}

#[test]
fn a_file_that_only_the_song_names_is_neither_looked_into_nor_loaded() {
    let (_, fixture) = child();
    let (stranger, folder) = (Folder::new(), Folder::new());
    let (file, mark) = (stranger.file("plugin.clap"), stranger.file("mark"));
    std::fs::copy(&fixture, &file).unwrap();
    // It would leave a mark if anything were looked into.
    let args = vec!["-c".into(), "touch \"$0\"".into(), mark.clone().into_os_string()];
    let scan = ChildScan { program: "/bin/sh".into(), args, timeout: Duration::from_secs(60) };
    // By its name, by a way round through a plugin folder, and by ways that begin where the program was started.
    let round = folder.0.join("..").join(stranger.0.file_name().unwrap()).join("plugin.clap");
    let from_here = std::env::current_dir().unwrap().ancestors().skip(1).map(|_| "..").collect::<PathBuf>();
    let here = PathBuf::from("/proc/self/cwd").join(from_here).join(file.strip_prefix("/").unwrap());
    assert!(round.is_file() && here.is_file());
    for scan in [Some(scan), None] {
        for file in [&file, &round, &here, here.strip_prefix("/proc/self/cwd").unwrap()] {
            let from = Plugins { files: Vec::new(), folders: vec![folder.0.clone()], scan: scan.clone(), ..plugins() };
            let mut engine = Engine::new(from, RATE);
            engine.set_song(&gates_in(file.to_str().unwrap()));
            let news = news(&mut engine);
            let missing = |one: &Happened| matches!(one, Happened::MachineFailed { why, .. } if why.contains("is not installed"));
            assert!(news.len() == 2 && news.iter().all(missing), "{}: {news:?}", file.display());
            assert!(!mark.exists(), "{} was looked into", file.display());
        }
    }
}

#[test]
fn a_plugin_is_found_by_its_id_wherever_the_song_says_that_it_is() {
    let (scan, fixture) = child();
    let (stranger, folder) = (Folder::new(), Folder::new());
    let theirs = stranger.file("plugin.clap");
    std::fs::copy(&fixture, &theirs).unwrap();
    // As people do who build their plugins themselves: the plugin folder has a link to the file.
    let ours = folder.file("ours.clap");
    std::os::unix::fs::symlink(&fixture, &ours).unwrap();
    let from = Plugins { files: Vec::new(), folders: vec![folder.0.clone()], scan: Some(scan), ..plugins() };
    for named in [&theirs, &ours, &fixture] {
        let mut engine = Engine::new(from.clone(), RATE);
        engine.set_song(&gates_in(named.to_str().unwrap()));
        assert_eq!(news(&mut engine), [], "{}", named.display());
        assert_eq!(engine.template("clap", FIXTURE).unwrap().plugin.path, ours.to_str().unwrap());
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

#[test]
fn a_plugin_that_does_not_come_back_from_a_restart_is_missing_and_nothing_waits_for_it() {
    let mut engine = engine();
    let (_, gates) = two_gates(&mut engine);
    let gain = |machine| ParamTarget { machine, param: GAIN };
    engine.note_on(2, 60, 1.0);
    command(&mut engine, gates[0], STAY_DOWN);
    command(&mut engine, gates[0], RESTART);
    let news = news(&mut engine);
    assert!(matches!(&news[..], [Happened::MachineFailed { machine, .. }] if *machine == gates[0]), "{news:?}");
    assert_eq!(engine.param_now(gain(gates[0])), None);
    assert_eq!(pull(&mut engine, 600, &[600])[0][599], 0.1, "the other one plays on");
    // Without a sound card the engine plays a few blocks for each change, until nothing is on its way any more.
    let now = |engine: &mut Engine| {
        let playback = engine.hand_out().unwrap();
        let now = playback.now();
        engine.take_back(playback);
        now
    };
    let before = now(&mut engine);
    engine.set_param(gain(gates[1]), 0.5);
    let blocks = (now(&mut engine) - before) / 512;
    assert!(blocks < 10, "{blocks} blocks for one value");
}

#[test]
fn what_sounds_beside_a_plugin_goes_on_while_the_time_it_has_to_wait_changes() {
    let mut engine = engine();
    let mut b = Builder::new("Beside", 120.0);
    let effect = add(&mut engine, &mut b, FIXTURE, "Effect");
    let [through, beside] = ["Through", "Beside"].map(|name| add_gate(&mut engine, &mut b, name));
    let cable = b.song.cables_out_of(through).next().unwrap().id;
    b.song.disconnect(cable).unwrap();
    b.song.connect_audio((through, HELD), (effect, 0)).unwrap();
    let number = b.instrument(beside);
    let mut song = b.build();
    song.machine_mut(effect).unwrap().bypassed = true;
    engine.set_song(&Arc::new(song.clone()));
    // While nothing plays, changes are taken in where nobody hears it.
    engine.play(Play::Song { from: 0.0 });
    engine.note_on(number, 60, 1.0);
    let level = pull(&mut engine, 2_000, &[512])[0][1_999];
    assert!(level > 0.0);
    let never_less = |engine: &mut Engine, frames: usize, what: &str| {
        // From the very first frame on, which is where the hole would be.
        let (mut left, mut right) = (vec![0.0; frames], vec![0.0; frames]);
        assert!(engine.pull(&mut left, &mut right));
        let least = left.iter().fold(f32::MAX, |least, sample| least.min(*sample));
        assert!(least > 0.99 * level, "{what}: {least} instead of {level}");
    };
    // It has not waited so far, then it does.
    song.machine_mut(effect).unwrap().bypassed = false;
    engine.set_song(&Arc::new(song.clone()));
    assert_eq!(engine.latency() as usize, 2 * LATE, "of the gate and of the effect");
    never_less(&mut engine, 4_000, "late");
    // It waits longer than before.
    command(&mut engine, effect, RESTART);
    // While the song plays the plugin goes and comes back between two blocks.
    let mut blocks = 0;
    while engine.latency() as usize != 3 * LATE {
        never_less(&mut engine, 256, "restarting");
        news(&mut engine);
        blocks += 1;
        assert!(blocks < 100, "it does not get later");
    }
    never_less(&mut engine, 4_000, "later");
    song.machine_mut(effect).unwrap().bypassed = true;
    engine.set_song(&Arc::new(song));
    never_less(&mut engine, 4_000, "at once");
}

#[test]
fn what_sounded_alone_is_not_silent_until_a_new_wait_is_full() {
    let mut engine = engine();
    let mut b = Builder::new("Alone", 120.0);
    let alone = add_gate(&mut engine, &mut b, "Alone");
    let number = b.instrument(alone);
    engine.set_song(&Arc::new(b.song.clone()));
    engine.play(Play::Song { from: 0.0 });
    engine.note_on(number, 60, 1.0);
    assert!(pull(&mut engine, 2_000, &[512])[0][1_999] > 0.0);
    // Something that is later comes beside it. The graph is another one then, and turned down and up for that.
    let effect = add(&mut engine, &mut b, FIXTURE, "Effect");
    let through = add_gate(&mut engine, &mut b, "Through");
    let cable = b.song.cables_out_of(through).next().unwrap().id;
    b.song.disconnect(cable).unwrap();
    b.song.connect_audio((through, HELD), (effect, 0)).unwrap();
    engine.set_song(&Arc::new(b.song.clone()));
    assert_eq!(engine.latency() as usize, 2 * LATE);
    let (mut left, mut right) = (vec![0.0; 4_000], vec![0.0; 4_000]);
    assert!(engine.pull(&mut left, &mut right));
    let silent = left.iter().filter(|sample| **sample == 0.0).count();
    assert!(silent < LATE / 2, "{silent} frames of silence");
}
