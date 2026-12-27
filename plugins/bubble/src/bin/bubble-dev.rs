//! The editor in a standalone window, without a host. For development and screenshots.
//!
//! bubble-dev [--snapshot OUT.png] [--patch NAME] [--list] [--set PARAM=VALUE]... [--play KEY[,KEY...]]
//!   [--presets DIR] [--open] [--do ACTS] [--live]
//!
//! `--patch` starts with a preset (any case; part of a name will do), `--set bar_8=8` sets a
//! parameter by its key, `--play 60,64` holds keys through a real engine for a while so that
//! rotors, keys and meters show something, `--open` shows the preset browser. User presets are
//! looked for in `--presets`, by default a folder under the system's temporary folder. `--do`
//! plays a pretend user before the snapshot, one thing a frame: `400,300` moves the pointer,
//! `press`, `release`, `click`, `wheel:1`, `shift:1`, `type:text`, `wait`. `--live` runs a silent
//! engine in real time.

use bubble::core::Core;
use bubble::editor::{Editor, HEIGHT, WIDTH};
use bubble::processor::Player;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use ui_kit::window::{Act, Snapshot};
use ui_kit::{open, Pos, WindowOptions};

const SAMPLE_RATE: f64 = 48_000.0;
const PART: usize = 480;

/// Runs an engine, holding `keys`: for `seconds` at once, or without them in real time until `stop`.
fn run(core: &Core, keys: &[u8], seconds: Option<f64>, stop: &AtomicBool) {
    let mut player = Player::new(core, SAMPLE_RATE);
    let (mut l, mut r) = ([0.0f32; PART], [0.0f32; PART]);
    // Only now: the player starts with nothing held.
    keys.iter().for_each(|&key| core.press_key(key, 0.9));
    let start = Instant::now();
    let mut frames = 0usize;
    while !stop.load(Ordering::Relaxed) && seconds.is_none_or(|s| (frames as f64) < s * SAMPLE_RATE) {
        player.receive(core);
        player.render(core, &mut l, &mut r);
        frames += PART;
        if seconds.is_none() {
            let due = start + Duration::from_secs_f64(frames as f64 / SAMPLE_RATE);
            std::thread::sleep(due.saturating_duration_since(Instant::now()));
        }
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
            "click" => all.extend([Act::Press, Act::Release, Act::Wait]),
            "wheel" => all.push(Act::Wheel(value.parse().expect("wheel:NUMBER"))),
            "shift" => all.push(Act::Shift(value == "1")),
            "type" => all.push(Act::Type(value.replace('_', " "))),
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
    let (mut snapshot, mut patch, mut list, mut browse, mut alive) = (None, None, false, false, false);
    let mut folder = std::env::temp_dir().join("bubble-dev-presets");
    let (mut sets, mut keys, mut script) = (Vec::new(), Vec::new(), Vec::new());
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
            "--play" => {
                let key = |k: &str| k.trim().parse::<u8>().expect("keys are numbers from 0 to 127");
                keys.extend(value("keys").split(',').map(key));
            }
            "--open" => browse = true,
            "--do" => script = acts(&value("what to do")),
            "--live" => alive = true,
            other => panic!("unknown argument {other}"),
        }
    }

    let core = Core::with_folder(Some(folder));
    if list {
        core.presets().iter().for_each(|p| println!("{} / {}", p.category, p.name));
        return;
    }
    if let Some(name) = patch {
        let list = core.presets();
        let exact = list.iter().find(|p| p.name.to_lowercase() == name);
        let found = exact.or_else(|| list.iter().find(|p| p.name.to_lowercase().contains(&name)));
        let found = found.unwrap_or_else(|| panic!("no preset {name}; --list shows them"));
        core.load_preset(&found.id).expect("cannot load the preset");
    }
    for (key, value) in sets {
        let index = core.params.index_of_key(&key).unwrap_or_else(|| panic!("no parameter {key}"));
        core.param_set(index, value);
    }
    let stop = Arc::new(AtomicBool::new(false));
    if !keys.is_empty() && !alive {
        run(&core, &keys, Some(1.3), &stop);
    }
    let engine = alive.then(|| {
        let (core, stop) = (core.clone(), Arc::clone(&stop));
        std::thread::spawn(move || run(&core, &keys, None, &stop))
    });

    let options = WindowOptions { title: "Bubble".into(), width: WIDTH, height: HEIGHT, snapshot, script, ..Default::default() };
    let window = open(options, None, {
        let core = core.clone();
        move |waker| {
            core.set_waker(Some(Box::new(move || waker.wake())));
            let mut editor = Editor::new(core);
            if browse {
                editor.show_presets();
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
