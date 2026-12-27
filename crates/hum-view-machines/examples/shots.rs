//! Renders the view in several states into PNG files, to look at: `cargo run --example shots -- FOLDER`.

#[path = "../tests/common/mod.rs"]
mod common;

use hum_link::Point;
use hum_screen::input::{Key, Mods};
use hum_song::{CableKind, MachineId, ParamTarget};
use hum_ui::Harness;
use hum_view_machines::MachinesView;
use std::path::PathBuf;

fn harness(width: i32, height: i32) -> Harness<MachinesView> {
    let mut h = common::with_notes(width, height, common::busy());
    let song = h.song().clone();
    let fake = h.fake();
    for (i, machine) in song.machines.iter().enumerate() {
        let level = [0.8, 0.3, 0.5, 0.9, 0.12, 0.6, 0.25, 0.02][i % 8];
        fake.levels.insert(Point::Machine { machine: machine.id, port: 0 }, (level, level * 0.8));
    }
    for (i, cable) in song.cables.iter().enumerate() {
        let level = [0.7, 0.05, 0.4, 0.95, 0.2, 0.01][i % 6];
        fake.levels.insert(Point::Cable(cable.id), (level, level));
    }
    // A decaying chord, a little wider on the right.
    fake.wave = (0..8192)
        .map(|i| {
            let t = i as f32 / 48_000.0;
            let tone = |f: f32, a: f32| (t * f * std::f32::consts::TAU).sin() * a;
            let noise = ((i * 7919 % 1013) as f32 / 506.0 - 1.0) * 0.03;
            let mid = tone(110.0, 0.35) + tone(220.0, 0.15) + tone(331.0, 0.12) + tone(1760.0, 0.06) + noise;
            [mid + tone(441.0, 0.1), mid - tone(441.0, 0.12) + tone(887.0, 0.05)]
        })
        .collect();
    h
}

fn machine(h: &Harness<MachinesView>, name: &str) -> MachineId {
    h.song().machines.iter().find(|m| m.name == name).expect("it is in the song").id
}

fn select(h: &mut Harness<MachinesView>, name: &str) {
    h.session.machine = Some(machine(h, name));
    h.session.cable = None;
}

fn select_cable(h: &mut Harness<MachinesView>, from: &str, to: &str) {
    let (from, to) = (machine(h, from), machine(h, to));
    h.session.machine = Some(from);
    h.session.cable = h.song().cables.iter().find(|c| c.from == from && c.to == to).map(|c| c.id);
}

/// Some seconds of drawing with a level that goes up and down.
fn run(h: &mut Harness<MachinesView>, frames: usize) {
    let wave = h.fake().wave.clone();
    for frame in 0..frames {
        h.now += 1.0 / 30.0;
        let swell = 0.25 + 0.75 * (1.0 - (frame % 23) as f32 / 23.0).powi(2);
        h.fake().wave = wave.iter().skip(frame * 1600 % 4096).take(3200).map(|f| [f[0] * swell, f[1] * swell]).collect();
        h.draw();
    }
    h.fake().wave = wave;
}

fn main() {
    let folder = PathBuf::from(std::env::args().nth(1).expect("a folder to write into"));
    let shot = |h: &mut Harness<MachinesView>, name: &str| {
        let file = folder.join(format!("{name}.png"));
        h.save_png(&file).expect("the folder can be written");
        println!("{}", file.display());
    };

    let mut h = harness(1600, 1000);
    select(&mut h, "Growl");
    let growl = machine(&h, "Growl");
    h.fake().live.insert(ParamTarget { machine: growl, param: 4 }, 0.31);
    shot(&mut h, "1-machine");

    select_cable(&mut h, "Glue", "Master");
    run(&mut h, 200);
    shot(&mut h, "2-sound-cable");

    // A chord on the keys, just struck, on every note cable.
    let notes: Vec<_> = h.song().cables.iter().filter(|c| matches!(c.kind, CableKind::Notes { .. })).map(|c| c.id).collect();
    let play = |h: &mut Harness<MachinesView>| {
        for (i, key) in [48, 55, 51, 60, 63, 55, 58, 48, 51, 55].into_iter().enumerate() {
            for cable in &notes {
                common::passes(*cable, key, 0.4 + 0.06 * i as f32);
            }
            run(h, 11);
            if i < 7 {
                for cable in &notes {
                    common::passes(*cable, key, 0.0);
                }
            }
        }
    };
    play(&mut h);

    select_cable(&mut h, "Macro", "Stab");
    let knobs = ParamTarget { machine: machine(&h, "Macro"), param: 0 };
    for frame in 0..300 {
        let t = f64::from(frame) / 30.0;
        h.fake().live.insert(knobs, (0.5 + 0.45 * (t * 0.9).sin()) * if t < 7.0 { 1.0 } else { 0.0 } + if t < 7.0 { 0.0 } else { 0.75 });
        h.now += 1.0 / 30.0;
        h.draw();
    }
    h.press(Key::Tab);
    for _ in 0..3 {
        h.press(Key::Down);
    }
    h.press(Key::Down);
    h.press(Key::Right);
    shot(&mut h, "3-control-cable");
    h.press(Key::Tab);

    select_cable(&mut h, "Split", "Growl");
    play(&mut h);
    shot(&mut h, "4-note-cable");

    select(&mut h, "Macro");
    h.press(Key::Tab);
    shot(&mut h, "5-macro");
    h.press(Key::Tab);

    select(&mut h, "Master");
    shot(&mut h, "6-master-as-mixer");

    h.press(Key::Insert);
    h.type_text("e");
    shot(&mut h, "7-add");
    h.press(Key::Esc);
    h.press(Key::Esc);
    h.press(Key::Esc);
    shot(&mut h, "8-menu");
    h.press(Key::Esc);

    select(&mut h, "Break");
    h.press_with(Mods::ALT, Key::Char('c'));
    h.press(Key::Right);
    shot(&mut h, "9-connecting");
    h.press(Key::Enter);
    h.press(Key::Esc);

    h.press_with(Mods::ALT, Key::Char('z'));
    let song = {
        let mut song = h.song().clone();
        let (kick, crusher) = (machine(&h, "Kick"), machine(&h, "Crusher"));
        song.machine_mut(kick).unwrap().muted = true;
        song.machine_mut(crusher).unwrap().bypassed = true;
        for cable in song.cables.iter_mut().filter(|c| c.from == kick) {
            cable.muted = true;
        }
        song
    };
    h.ws.replace(song.clone(), None);
    shot(&mut h, "10-small-boxes");
    h.press_with(Mods::ALT, Key::Char('z'));
    h.press(Key::Home);
    shot(&mut h, "11-muted-and-bypassed");

    let mut h = harness(1280, 720);
    select_cable(&mut h, "Break", "Crusher");
    run(&mut h, 120);
    assert!(matches!(h.song().cables[5].kind, CableKind::Audio { .. }));
    shot(&mut h, "12-at-1280-by-720");
}
