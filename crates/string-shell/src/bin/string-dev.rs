//! The editors in a standalone window, without a host. For development and screenshots.
//!
//! string-dev --kind upright|offbeat|wacka|roots [--snapshot OUT.png] [--preset NAME]
//!   [--file PRESET] [--presets DIR] [--list] [--set PARAM=VALUE]... [--play KEY[,KEY...]]
//!   [--beats N] [--bpm BPM] [--pretend CHORD] [--groove] [--page N] [--open presets|save]
//!   [--do ACTS] [--live]
//!
//! `--preset "One Drop"` starts with a preset by name (any case; part of a name will do),
//! `--list` prints the presets and ends, `--set wah_pedal=0.5` sets a parameter by its key,
//! `--play 45,52` holds keys through a real engine offline for `--beats` beats (default 0.4) of a
//! song at `--bpm` (default 100), so strings, fingers, meters and the scope show something.
//! `--pretend Am7` shows made-up hands and strings instead, for looking at the drawing without an
//! engine. `--groove` puts a pattern in slot A and turns it on.
//!
//! User presets are looked for in `--presets`, by default a folder under the system's temporary
//! folder, so trying things out never touches the real ones.
//!
//! `--do` plays a pretend user before the snapshot, one thing a frame, separated by spaces:
//! `400,300` moves the pointer there, `press`, `release`, `double`, `right`, `click` (press and
//! release), `wheel:1`, `shift:1`, `type:text`, `enter`, `escape`, `wait`. `--live` runs a silent
//! engine in real time instead (or, with `--pretend`, made-up strings that move), so the keyboard
//! on screen plays and everything moves.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use string_engine::patch::{Degree, Groove, Part, Step, Stroke};
use string_engine::{Kind, Telemetry};
use string_shell::core::Core;
use string_shell::editor::{Editor, HEIGHT, WIDTH};
use string_shell::looks;
use string_shell::processor::Player;
use ui_kit::window::{Act, Snapshot};
use ui_kit::{open, Key, Pos, WindowOptions};

const SAMPLE_RATE: f64 = 48_000.0;

/// Holds `keys` for `beats` beats through an engine and leaves its last report in the core.
fn play(core: &Core, keys: &[u8], beats: f64, bpm: f64) {
    const PART: usize = 256;
    let mut player = Player::new(core, SAMPLE_RATE, PART);
    for &key in keys {
        player.key_on(core, key, 0.8);
    }
    let (mut l, mut r) = ([0.0f32; PART], [0.0f32; PART]);
    let parts = (beats * 60.0 / bpm * SAMPLE_RATE) as usize / PART;
    for part in 0..parts.max(1) {
        // As the player does, but at a tempo of our own: there is no host here.
        player.engine.transport(bpm, Some((part * PART) as f64 / SAMPLE_RATE * bpm / 60.0));
        player.engine.process(&mut l, &mut r);
    }
    core.transport.set_bpm(bpm, false);
    core.store_telemetry(&player.engine.telemetry());
}

/// Runs an engine in real time, without sound, until `stop`, holding `keys` down.
fn live(core: &Core, keys: &[u8], bpm: f64, stop: &AtomicBool) {
    const PART: usize = 480;
    let mut player = Player::new(core, SAMPLE_RATE, PART);
    let (mut l, mut r) = ([0.0f32; PART], [0.0f32; PART]);
    // Only now: the player starts with nothing held.
    keys.iter().for_each(|&key| core.press_key(key, 0.8));
    let start = Instant::now();
    let mut frames = 0usize;
    while !stop.load(Ordering::Relaxed) {
        player.receive(core);
        player.engine.transport(bpm, Some(frames as f64 / SAMPLE_RATE * bpm / 60.0));
        player.engine.process(&mut l, &mut r);
        core.store_telemetry(&player.engine.telemetry());
        frames += PART;
        let due = start + Duration::from_secs_f64(frames as f64 / SAMPLE_RATE);
        std::thread::sleep(due.saturating_duration_since(Instant::now()));
    }
}

/// Hands and strings as an engine might report them `t` seconds into a bar of eighths.
fn pretend(kind: Kind, chord: &str, t: f64, running: bool) -> Telemetry {
    let mut tel = Telemetry::default();
    let shape: &[Option<f32>] = match kind {
        Kind::Upright => &[None, Some(7.0), None, None],
        Kind::Roots => &[Some(5.0), None, None, None],
        Kind::Offbeat => &[None, None, Some(7.0), Some(5.0), Some(5.0), Some(5.0)],
        Kind::Wacka => &[None, Some(7.0), Some(6.0), Some(7.0), Some(7.0), Some(7.0)],
    };
    let stroke = (t / 0.3) as u8;
    let since = t % 0.3;
    for (i, fret) in shape.iter().enumerate() {
        let string = &mut tel.strings[i];
        string.held = fret.is_some();
        string.fret = fret.unwrap_or(0.0);
        string.level = if fret.is_some() { (0.8 - 0.05 * i as f32) * (-3.0 * since).exp() as f32 } else { 0.0 };
        string.damped = if fret.is_some() { 0.1 } else { 0.9 };
        string.hits = stroke.wrapping_add(1);
    }
    tel.place = 0.75;
    tel.strokes = stroke.wrapping_add(1);
    tel.up = stroke % 2 == 1;
    tel.style = if kind.is_guitar() { 0 } else { 2 };
    chord.bytes().take(15).enumerate().for_each(|(i, b)| tel.chord[i] = b);
    tel.groove = running.then_some((0, (t / 0.15) as u8 % 16));
    tel.wah = 0.5 + 0.45 * (t * 8.0).sin() as f32;
    tel.squeeze = -4.0;
    let loud = (-2.0 * since).exp() as f32;
    tel.peak = [0.42 * loud, 0.38 * loud];
    for (i, v) in tel.scope.iter_mut().enumerate() {
        let x = i as f32 / 256.0 * std::f32::consts::TAU;
        *v = loud * 0.6 * (x.sin() + 0.5 * (2.0 * x + 0.4).sin() + 0.25 * (5.0 * x + t as f32).sin());
    }
    tel
}

/// A pattern of the sort the instrument is there for.
fn groove(kind: Kind) -> Groove {
    let style = |key: &str| kind.style_named(key).unwrap() as u8;
    let mut g = Groove::empty();
    let mut put = |at: usize, name: &str, velocity: f32, length: f32| {
        g.steps[at] = Step { on: true, style: style(name), velocity, length, ..Step::OFF };
    };
    match kind {
        Kind::Upright => {
            [
                (0, "finger", 0.85, 1.8), (3, "ghost", 0.4, 0.5), (4, "finger", 0.7, 1.9), (7, "rake", 0.5, 0.8),
                (8, "dig", 0.95, 2.0), (11, "ghost", 0.35, 0.5), (12, "slide", 0.8, 2.5), (15, "mute", 0.6, 0.6),
            ]
                .into_iter()
                .for_each(|(a, n, v, l)| put(a, n, v, l));
            g.steps[4].degree = Degree::Fifth;
            g.steps[8].degree = Degree::Octave;
            g.steps[12].degree = Degree::Seventh;
            g.steps[15].degree = Degree::Below;
            g.set_name("Late set");
        }
        Kind::Offbeat => {
            [
                (2, "chop", 0.85, 0.6), (6, "chop", 0.8, 0.6), (9, "scratch", 0.3, 0.4), (10, "chop", 0.9, 0.6),
                (13, "scratch", 0.35, 0.4), (14, "double", 0.85, 1.5),
            ]
                .into_iter()
                .for_each(|(a, n, v, l)| put(a, n, v, l));
            g.steps[10].part = Part::High;
            g.steps[14].stroke = Stroke::Up;
            g.set_name("Skank");
        }
        Kind::Wacka => {
            for i in 0..16 {
                let (name, v) = match i {
                    0 | 6 | 10 => ("stab", 0.9),
                    4 | 12 => ("chuck", 0.8),
                    7 => ("hammer", 0.7),
                    2 | 9 | 14 => continue,
                    _ => ("scratch", 0.35),
                };
                put(i, name, v, 0.7);
            }
            for (i, s) in g.steps.iter_mut().enumerate() {
                s.wah = 0.5 + 0.4 * (i as f32 * 0.8).sin();
            }
            g.steps[10].part = Part::High;
            g.set_name("Theme from nowhere");
        }
        Kind::Roots => {
            [
                (0, "finger", 0.9, 2.6), (3, "ghost", 0.35, 0.5), (6, "finger", 0.8, 1.8), (8, "mute", 0.85, 1.4),
                (10, "mute", 0.7, 1.0), (12, "slide", 0.85, 3.0),
            ]
                .into_iter()
                .for_each(|(a, n, v, l)| put(a, n, v, l));
            g.steps[6].degree = Degree::Fifth;
            g.steps[8].degree = Degree::Octave;
            g.steps[10].degree = Degree::Seventh;
            g.steps[12].degree = Degree::LowFifth;
            g.set_name("One drop");
        }
    }
    g
}

/// What the words after `--do` mean.
fn acts(text: &str) -> Vec<Act> {
    let mut all = Vec::new();
    for word in text.split_whitespace() {
        let (what, value) = word.split_once(':').unwrap_or((word, "1"));
        match what {
            "press" => all.push(Act::Press),
            "release" => all.push(Act::Release),
            "double" => all.push(Act::Double),
            "right" => all.push(Act::RightPress),
            "click" => all.extend([Act::Press, Act::Release, Act::Wait]),
            "wheel" => all.push(Act::Wheel(value.parse().expect("wheel:NUMBER"))),
            "shift" => all.push(Act::Shift(value == "1")),
            "type" => all.push(Act::Type(value.replace('_', " "))),
            "enter" => all.push(Act::Key(Key::Enter)),
            "escape" => all.push(Act::Key(Key::Escape)),
            "wait" => all.push(Act::Wait),
            _ => {
                let (x, y) = word.split_once(',').unwrap_or_else(|| panic!("do not know how to {word}"));
                all.push(Act::Move(Pos::new(x.parse().expect("X,Y"), y.parse().expect("X,Y"))));
            }
        }
    }
    all
}

fn main() {
    let mut args = std::env::args().skip(1);
    let (mut kind, mut snapshot, mut preset, mut file, mut list) = (Kind::Upright, None, None, None, false);
    let mut folder = std::env::temp_dir().join("string-dev-presets");
    let (mut sets, mut keys): (Vec<(String, f64)>, Vec<u8>) = (Vec::new(), Vec::new());
    let (mut beats, mut bpm) = (0.4, 100.0);
    let (
        mut page, mut opened, mut script, mut alive, mut chord, mut pattern,
    ) = (0usize, String::new(), Vec::new(), false, None::<String>, false);
    while let Some(arg) = args.next() {
        let mut value = |what: &str| args.next().unwrap_or_else(|| panic!("{arg} needs {what}"));
        match arg.as_str() {
            "--kind" => {
                let name = value("an instrument");
                kind = *Kind::ALL.iter().find(|k| k.key() == name).unwrap_or_else(|| panic!("no instrument {name}"));
            }
            "--snapshot" => snapshot = Some(Snapshot { path: value("a path").into(), frame: 4 }),
            "--preset" => preset = Some(value("a preset name")),
            "--file" => file = Some(PathBuf::from(value("a file"))),
            "--presets" => folder = PathBuf::from(value("a folder")),
            "--list" => list = true,
            "--set" => {
                let v = value("PARAM=VALUE");
                let (key, number) = v.split_once('=').expect("--set needs PARAM=VALUE");
                sets.push((key.to_owned(), number.parse().expect("--set needs a number")));
            }
            "--play" => keys.extend(value("keys").split(',').map(|k| k.trim().parse::<u8>().expect("keys are numbers from 0 to 127"))),
            "--pretend" => chord = Some(value("a chord name")),
            "--groove" => pattern = true,
            "--page" => page = value("a page").parse().expect("pages are numbered from 0"),
            "--open" => opened = value("presets or save"),
            "--do" => script = acts(&value("what to do")),
            "--live" => alive = true,
            "--beats" => beats = value("a number").parse().expect("--beats needs a number"),
            "--bpm" => bpm = value("a tempo").parse().expect("--bpm needs a number"),
            other => panic!("unknown argument {other}"),
        }
    }

    let core = Core::with_folder(kind, Some(folder));
    while core.is_scanning() {
        std::thread::sleep(Duration::from_millis(5));
    }
    if list {
        for p in core.presets().iter() {
            println!("{} / {}{}", p.category, p.name, if p.is_user() { " (user)" } else { "" });
        }
        core.shutdown();
        return;
    }
    if let Some(name) = preset {
        let wanted = name.to_lowercase();
        let presets = core.presets();
        let named = |fits: &dyn Fn(&str) -> bool| presets.iter().find(|p| fits(&p.name.to_lowercase()));
        let found = named(&|name| name == wanted).or_else(|| named(&|name| name.contains(&wanted)));
        let found = found.unwrap_or_else(|| panic!("no preset {name}; --list shows them"));
        core.load_preset(&found.id).expect("cannot load the preset");
    }
    if let Some(file) = file {
        core.load_file(Path::new(&file)).expect("cannot load the file");
    }
    if pattern {
        core.edit(|p| {
            p.set("groove_on", 1.0);
            p.grooves[0] = groove(kind);
        });
    }
    for (key, value) in sets {
        let index = core.params.index_of_key(&key).unwrap_or_else(|| panic!("no parameter {key}"));
        core.param_set(index, value);
    }
    let stop = Arc::new(AtomicBool::new(false));
    let mut engine = None;
    match (&chord, alive) {
        (Some(chord), false) => core.store_telemetry(&pretend(kind, chord, 0.63, pattern)),
        (None, false) if !keys.is_empty() => play(&core, &keys, beats, bpm),
        (None, false) => {}
        (chord, true) => {
            let (core, stop, chord) = (core.clone(), Arc::clone(&stop), chord.clone());
            engine = Some(std::thread::spawn(move || match chord {
                Some(chord) => {
                    let start = Instant::now();
                    while !stop.load(Ordering::Relaxed) {
                        core.store_telemetry(&pretend(kind, &chord, start.elapsed().as_secs_f64(), pattern));
                        std::thread::sleep(Duration::from_millis(11));
                    }
                }
                None => live(&core, &keys, bpm, &stop),
            }));
        }
    }

    let options = WindowOptions {
        title: kind.name().into(), width: WIDTH, height: HEIGHT, snapshot, script, ..WindowOptions::default()
    };
    let window = open(options, None, {
        let core = core.clone();
        move |waker| {
            core.set_waker(Some(Box::new(move || waker.wake())));
            let mut editor = Editor::new(core, looks::of(kind));
            editor.show_page(page);
            match opened.as_str() {
                "presets" => editor.show_presets(false),
                "save" => editor.show_presets(true),
                _ => {}
            }
            if !alive {
                editor.hold_report();
            }
            editor
        }
    })
    .expect("cannot open window");
    window.run_until_closed().expect("window failed");
    stop.store(true, Ordering::Relaxed);
    if let Some(engine) = engine {
        engine.join().expect("the engine panicked");
    }
    core.shutdown();
}
