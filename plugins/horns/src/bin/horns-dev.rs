//! The editor in a standalone window, without a host. For development and screenshots.
//!
//! horns-dev [--snapshot OUT.png] [--patch NAME] [--player 0|1|2] [--set PARAM=VALUE]...
//!   [--play KEY[,KEY...]] [--seconds N] [--do ACTS] [--live] [--list]
//!
//! `--patch "Long Fall"` starts with a preset by name (part of a name will do), `--list` prints
//! them, `--player 1` shows the trombone, `--set hand=0.5` sets a parameter by its key,
//! `--play 60,64` holds keys through a real engine offline for `--seconds` (default 0.6), so bells
//! and meters show something. `--live` runs a silent engine in real time instead, so the keyboard
//! on screen plays and everything moves.
//!
//! `--do` plays a pretend user before the snapshot, one thing a frame, separated by spaces:
//! `400,300` moves the pointer there, `press`, `release`, `double`, `right`, `click` (press and
//! release), `wheel:1`, `shift:1`, `alt:1`, `type:text`, `enter`, `wait`.
//!
//! With `--snapshot` the window saves its fourth frame as a PNG and closes. Presets one saves go
//! to a folder under the system's temporary folder, never among the real ones.

use horns::core::Core;
use horns::editor::{Editor, HEIGHT, WIDTH};
use horns::processor::Player;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use ui_kit::window::{Act, Snapshot};
use ui_kit::{open, Key, Pos, WindowOptions};

const SAMPLE_RATE: f64 = 48_000.0;
const PART: usize = 480;

/// Holds `keys` for a while through an engine and leaves its last report in the core.
fn play(core: &Core, keys: &[u8], seconds: f64) {
    let mut player = Player::new(core, SAMPLE_RATE);
    keys.iter().for_each(|key| player.key_on(*key, 0.9));
    let (mut l, mut r) = ([0.0f32; PART], [0.0f32; PART]);
    for _ in 0..((seconds * SAMPLE_RATE) as usize / PART).max(1) {
        player.render(core, &mut l, &mut r);
    }
    core.store_telemetry(&player.engine.telemetry());
}

/// Runs an engine in real time, without sound, until `stop`.
fn live(core: &Core, stop: &AtomicBool) {
    let mut player = Player::new(core, SAMPLE_RATE);
    let (mut l, mut r) = ([0.0f32; PART], [0.0f32; PART]);
    let start = Instant::now();
    let mut frames = 0usize;
    while !stop.load(Ordering::Relaxed) {
        player.render(core, &mut l, &mut r);
        core.store_telemetry(&player.engine.telemetry());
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
            "right" => all.push(Act::RightPress),
            "click" => all.extend([Act::Press, Act::Release, Act::Wait]),
            "wheel" => all.push(Act::Wheel(value.parse().expect("wheel:NUMBER"))),
            "shift" => all.push(Act::Shift(value == "1")),
            "alt" => all.push(Act::Alt(value == "1")),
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
    let (mut snapshot, mut patch, mut who, mut list, mut alive) = (None, None, None, false, false);
    let (mut sets, mut keys, mut script, mut seconds) = (Vec::new(), Vec::<u8>::new(), Vec::new(), 0.6);
    while let Some(arg) = args.next() {
        let mut value = |what: &str| args.next().unwrap_or_else(|| panic!("{arg} needs {what}"));
        match arg.as_str() {
            "--snapshot" => snapshot = Some(Snapshot { path: value("a path").into(), frame: 4 }),
            "--patch" => patch = Some(value("a preset name").to_lowercase()),
            "--player" => who = Some(value("0, 1 or 2").parse().expect("--player needs 0, 1 or 2")),
            "--set" => {
                let v = value("PARAM=VALUE");
                let (key, number) = v.split_once('=').expect("--set needs PARAM=VALUE");
                sets.push((key.to_owned(), number.parse::<f64>().expect("--set needs a number")));
            }
            "--play" => keys.extend(value("keys").split(',').map(|k| k.trim().parse::<u8>().expect("keys are numbers from 0 to 127"))),
            "--seconds" => seconds = value("a number").parse().expect("--seconds needs a number"),
            "--do" => script = acts(&value("what to do")),
            "--live" => alive = true,
            "--list" => list = true,
            other => panic!("unknown argument {other}"),
        }
    }
    let core = Core::with_folder(Some(std::env::temp_dir().join("horns-dev-presets")));
    let presets = core.presets();
    if list {
        presets.iter().for_each(|p| println!("{} / {}", p.category, p.name));
        return;
    }
    if let Some(name) = patch {
        let exact = presets.iter().find(|p| p.name.to_lowercase() == name);
        let found = exact.or_else(|| presets.iter().find(|p| p.name.to_lowercase().contains(&name)));
        core.load_preset(&found.unwrap_or_else(|| panic!("no preset {name}; --list shows them")).id).expect("cannot load the preset");
    }
    for (key, value) in sets {
        core.param_set(horns_engine::params::index_of(&key).unwrap_or_else(|| panic!("no parameter {key}")), value);
    }
    if !keys.is_empty() {
        play(&core, &keys, seconds);
    }
    let stop = Arc::new(AtomicBool::new(false));
    let engine = alive.then(|| {
        let (core, stop) = (core.clone(), Arc::clone(&stop));
        std::thread::spawn(move || live(&core, &stop))
    });
    let options = WindowOptions { title: "Horns".into(), width: WIDTH, height: HEIGHT, snapshot, script, ..WindowOptions::default() };
    let window = open(options, None, {
        let core = core.clone();
        move |waker| {
            core.set_waker(Some(Box::new(move || waker.wake())));
            let mut editor = Editor::new(core);
            if let Some(who) = who {
                editor.choose(who);
            }
            if !alive && !keys.is_empty() {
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
}
