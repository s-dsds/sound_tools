//! Opens the editor outside a host, for development and for pictures. It makes no sound.
//!
//!     raver-dev [--sound NAME] [--set KEY=VALUE]... [--play KEY,KEY...] [--ms N] [--envelope N]
//!               [--list] [--folder FOLDER] [--do "X,Y press X,Y release ..."] [--snapshot FILE.png]
//!
//! `--play` holds keys for `--ms` milliseconds through an engine and shows what it reported.
//! `--do` moves the mouse: places, press, release, click, double, wheel:N, shift:1, wait.

use raver::core::Core;
use raver::editor::{Editor, HEIGHT, WIDTH};
use raver::processor::Player;
use std::path::PathBuf;
use ui_kit::window::{Act, Snapshot};
use ui_kit::{open, Pos, WindowOptions};

const SAMPLE_RATE: f64 = 48_000.0;

/// Holds `keys` for a while through an engine and leaves its last report in the core.
fn play(core: &Core, keys: &[u8], ms: f64) {
    const PART: usize = 240;
    let mut player = Player::new(core, SAMPLE_RATE);
    for &key in keys {
        player.midi([0x90, key, 115]);
    }
    let (mut l, mut r) = ([0.0f32; PART], [0.0f32; PART]);
    for _ in 0..((ms / 1000.0 * SAMPLE_RATE) as usize / PART).max(1) {
        player.render(core, &mut l, &mut r, 0);
    }
    core.store_telemetry(&player.engine.telemetry());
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
    let (mut snapshot, mut sound, mut list, mut script) = (None, None, false, Vec::new());
    let mut folder = std::env::temp_dir().join("raver-dev-sounds");
    let (mut sets, mut keys, mut ms, mut envelope) = (Vec::new(), Vec::new(), 180.0, 0);
    while let Some(arg) = args.next() {
        let mut value = |what: &str| args.next().unwrap_or_else(|| panic!("{arg} needs {what}"));
        match arg.as_str() {
            "--snapshot" => snapshot = Some(Snapshot { path: value("a path").into(), frame: 4 }),
            "--sound" => sound = Some(value("a name")),
            "--folder" => folder = PathBuf::from(value("a folder")),
            "--list" => list = true,
            "--set" => {
                let v = value("KEY=VALUE");
                let (key, number) = v.split_once('=').expect("--set needs KEY=VALUE");
                sets.push((key.to_owned(), number.parse::<f64>().expect("--set needs a number")));
            }
            "--play" => keys.extend(value("keys").split(',').map(|k| k.trim().parse::<u8>().expect("keys are numbers from 0 to 127"))),
            "--ms" => ms = value("a time").parse().expect("--ms needs a number"),
            "--envelope" => envelope = value("1, 2 or 3").parse::<usize>().expect("--envelope needs a number") - 1,
            "--do" => script = acts(&value("what to do")),
            other => panic!("unknown argument {other}"),
        }
    }

    let core = Core::with_folder(Some(folder));
    if let Some(name) = sound {
        let wanted = name.to_lowercase();
        let sounds = core.sounds();
        let found = sounds.iter().find(|s| s.name.to_lowercase().contains(&wanted)).unwrap_or_else(|| panic!("no sound {name}"));
        core.load_sound(&found.id).expect("cannot load the sound");
    }
    for (key, value) in sets {
        let index = core.params.index_of_key(&key).unwrap_or_else(|| panic!("no parameter {key}"));
        core.param_set(index, value);
    }
    if !keys.is_empty() {
        play(&core, &keys, ms);
    }
    let options = WindowOptions { title: "Raver".into(), width: WIDTH, height: HEIGHT, snapshot, script, ..WindowOptions::default() };
    let window = open(options, None, {
        let core = core.clone();
        move |waker| {
            core.set_waker(Some(Box::new(move || waker.wake())));
            let mut editor = Editor::new(core);
            editor.show_envelope(envelope);
            if list {
                editor.show_sounds();
            }
            editor.hold_report();
            editor
        }
    })
    .expect("cannot open window");
    window.run_until_closed().expect("window failed");
    core.shutdown();
}
