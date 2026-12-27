//! The editor in a standalone window, without a host. For development and screenshots.
//!
//! keys-dev [--snapshot OUT.png] [--patch NAME] [--presets DIR] [--list] [--set PARAM=VALUE]...
//!   [--play KEY[,KEY...]] [--seconds N] [--open presets|save] [--do ACTS] [--live]
//!
//! `--patch "Dub Chord"` starts with a preset by name (any case; part of a name will do), `--list` prints
//! the presets and ends, `--set tine_gap=0.2` sets a parameter by its key, `--play 57` holds keys through a
//! real engine offline for `--seconds` (default 0.3), so the picture shows something moving.
//!
//! User presets are looked for in `--presets`, by default a folder under the system's temporary folder, so
//! trying things out never touches the real ones.
//!
//! `--do` plays a pretend user before the snapshot, one thing a frame, separated by spaces: `400,300` moves
//! the pointer there, `press`, `release`, `double`, `click` (press and release), `wheel:1`, `shift:1`,
//! `type:text`, `enter`, `wait`. `--live` runs a silent engine in real time instead, so the keyboard on
//! screen plays and everything moves.
//!
//! With `--snapshot` the window saves its fourth frame as a PNG and closes.

use keys::core::Core;
use keys::editor::{Editor, HEIGHT, WIDTH};
use keys::processor::Player;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use ui_kit::window::{Act, Snapshot};
use ui_kit::{open, Key, Pos, WindowOptions};

const SAMPLE_RATE: f64 = 48_000.0;

/// Holds `keys` through an engine and leaves its last report in the core.
fn play(core: &Core, keys: &[u8], seconds: f64) {
    const PART: usize = 256;
    let mut player = Player::new(core, SAMPLE_RATE, PART);
    keys.iter().for_each(|key| player.key_on(*key, 0.8, None));
    let (mut l, mut r) = ([0.0f32; PART], [0.0f32; PART]);
    for _ in 0..((seconds * SAMPLE_RATE) as usize / PART).max(1) {
        player.engine.process(&mut l, &mut r);
    }
    core.store_telemetry(&player.engine.telemetry());
}

/// Runs an engine in real time, without sound, until `stop`, holding `keys` down.
fn live(core: &Core, keys: &[u8], stop: &AtomicBool) {
    const PART: usize = 480;
    let mut player = Player::new(core, SAMPLE_RATE, PART);
    let (mut l, mut r) = ([0.0f32; PART], [0.0f32; PART]);
    // Only now: the player starts with nothing held.
    keys.iter().for_each(|key| core.press_key(*key, 0.8));
    let start = Instant::now();
    let mut frames = 0usize;
    while !stop.load(Ordering::Relaxed) {
        player.receive(core);
        player.render(core, &mut l, &mut r);
        frames += PART;
        let due = start + Duration::from_secs_f64(frames as f64 / SAMPLE_RATE);
        std::thread::sleep(due.saturating_duration_since(Instant::now()));
    }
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
            "click" => all.extend([Act::Press, Act::Release, Act::Wait]),
            "wheel" => all.push(Act::Wheel(value.parse().expect("wheel:NUMBER"))),
            "shift" => all.push(Act::Shift(value == "1")),
            "type" => all.push(Act::Type(value.replace('_', " "))),
            "enter" => all.push(Act::Key(Key::Enter)),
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
    let (mut snapshot, mut patch, mut list, mut seconds) = (None, None, false, 0.3);
    let mut folder = std::env::temp_dir().join("keys-dev-presets");
    let (mut sets, mut held) = (Vec::new(), Vec::new());
    let (mut opened, mut script, mut alive) = (String::new(), Vec::new(), false);
    while let Some(arg) = args.next() {
        let mut value = |what: &str| args.next().unwrap_or_else(|| panic!("{arg} needs {what}"));
        match arg.as_str() {
            "--snapshot" => snapshot = Some(Snapshot { path: value("a path").into(), frame: 4 }),
            "--patch" => patch = Some(value("a preset name").to_lowercase()),
            "--presets" => folder = PathBuf::from(value("a folder")),
            "--list" => list = true,
            "--set" => {
                let v = value("PARAM=VALUE");
                let (key, number) = v.split_once('=').expect("--set needs PARAM=VALUE");
                sets.push((key.to_owned(), number.parse::<f64>().expect("--set needs a number")));
            }
            "--play" => held.extend(value("keys").split(',').map(|k| k.trim().parse::<u8>().expect("keys are numbers from 0 to 127"))),
            "--open" => opened = value("presets or save"),
            "--do" => script = acts(&value("what to do")),
            "--live" => alive = true,
            "--seconds" => seconds = value("a number").parse().expect("--seconds needs a number"),
            other => panic!("unknown argument {other}"),
        }
    }

    let core = Core::with_folder(Some(folder));
    if list {
        for p in core.presets().iter() {
            println!("{} / {}", p.category, p.name);
        }
        core.shutdown();
        return;
    }
    if let Some(name) = patch {
        let presets = core.presets();
        let found = presets.iter().find(|p| p.name.to_lowercase() == name).or_else(|| presets.iter().find(|p| p.name.to_lowercase().contains(&name)));
        core.load_preset(&found.unwrap_or_else(|| panic!("no preset {name}; --list shows them")).id).expect("cannot load the preset");
    }
    for (key, value) in sets {
        let index = core.params.index_of_key(&key).unwrap_or_else(|| panic!("no parameter {key}"));
        core.param_set(index, value);
    }
    if !held.is_empty() && !alive {
        play(&core, &held, seconds);
    }
    let stop = Arc::new(AtomicBool::new(false));
    let engine = alive.then(|| {
        let (core, stop) = (core.clone(), Arc::clone(&stop));
        std::thread::spawn(move || live(&core, &held, &stop))
    });
    let options = WindowOptions { title: "Keys".into(), width: WIDTH, height: HEIGHT, snapshot, script, ..WindowOptions::default() };
    let window = open(options, None, {
        let core = core.clone();
        move |waker| {
            core.set_waker(Some(Box::new(move || waker.wake())));
            let mut editor = Editor::new(core);
            if !opened.is_empty() {
                editor.show_presets(opened == "save");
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
