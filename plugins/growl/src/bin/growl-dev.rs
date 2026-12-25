//! The editor in a standalone window, without a host. For development and screenshots.
//!
//! growl-dev [--snapshot OUT.png] [--patch NAME] [--file PRESET.growl] [--presets DIR] [--list]
//!   [--set PARAM=VALUE]... [--import OSC=FILE] [--play KEY[,KEY...]] [--beats N] [--bpm BPM]
//!   [--page sound|effects|matrix] [--tab wobble|steps|lfo1..4|env1..3|chaos]
//!   [--open presets|save|tables|import] [--do ACTS] [--live]
//!
//! `--patch "Yoi Growl"` starts with a preset by name (any case; part of a name will do),
//! `--list` prints the presets and ends, `--set osc1_pos=0.5` sets a parameter by its key,
//! `--import 1=vocal.wav` makes a wavetable for oscillator 1, `--play 29` holds keys through a
//! real engine offline for `--beats` beats (default 2.4) of a song at `--bpm` (default 140), so
//! playheads, rings, meters and the scope show something.
//!
//! User presets are looked for in `--presets`, by default a folder under the system's temporary
//! folder, so trying things out never touches the real ones.
//!
//! `--page`, `--tab` and `--open` choose what is on screen. `--do` plays a pretend user before the
//! snapshot, one thing a frame, separated by spaces: `400,300` moves the pointer there, `press`,
//! `release`, `double`, `right`, `click` (press and release), `wheel:1`, `shift:1`, `alt:1`,
//! `type:text`, `enter`, `wait`. `--live` runs a silent engine in real time instead, so the
//! keyboard on screen plays and everything moves.
//!
//! With `--snapshot` the window saves its fourth frame as a PNG and closes; the wavetables it
//! shows are built before it opens, so they are in the picture.

use bass_engine::params::OSC;
use bass_engine::patch::OSCS;
use growl::core::Core;
use growl::editor::{Editor, Page, Tab, HEIGHT, WIDTH};
use growl::processor::Player;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use ui_kit::window::{Act, Snapshot};
use ui_kit::{open, Key, Pos, WindowOptions};

const SAMPLE_RATE: f64 = 48_000.0;
const PATIENCE: Duration = Duration::from_secs(60);

fn wait(what: &str, mut done: impl FnMut() -> bool) {
    let end = Instant::now() + PATIENCE;
    while !done() {
        assert!(Instant::now() < end, "{what} took too long");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Holds `keys` for `beats` beats through an engine and leaves its last report in the core.
fn play(core: &Core, keys: &[u8], beats: f64, bpm: f64) {
    const PART: usize = 256;
    let mut player = Player::new(core, SAMPLE_RATE, PART);
    for &key in keys {
        player.key_on(core, key, 0.9);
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
    keys.iter().for_each(|&key| core.press_key(key, 0.9));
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

fn tab(name: &str) -> Tab {
    let find = |t: &&Tab| t.source().name().replace(' ', "").eq_ignore_ascii_case(name);
    *Tab::ALL.iter().find(find).unwrap_or_else(|| panic!("no tab {name}"))
}

fn main() {
    let mut args = std::env::args().skip(1);
    let (mut snapshot, mut patch, mut file, mut list) = (None, None, None, false);
    let mut folder = std::env::temp_dir().join("growl-dev-presets");
    let (mut sets, mut imports, mut keys) = (Vec::new(), Vec::new(), Vec::new());
    let (mut beats, mut bpm) = (2.4, 140.0);
    let (mut page, mut shown_tab, mut opened, mut script, mut alive) = (Page::Sound, Tab::Wobble, String::new(), Vec::new(), false);
    while let Some(arg) = args.next() {
        let mut value = |what: &str| args.next().unwrap_or_else(|| panic!("{arg} needs {what}"));
        match arg.as_str() {
            "--snapshot" => snapshot = Some(Snapshot { path: value("a path").into(), frame: 4 }),
            "--patch" => patch = Some(value("a preset name")),
            "--file" => file = Some(PathBuf::from(value("a file"))),
            "--presets" => folder = PathBuf::from(value("a folder")),
            "--list" => list = true,
            "--set" => {
                let v = value("PARAM=VALUE");
                let (key, number) = v.split_once('=').expect("--set needs PARAM=VALUE");
                sets.push((key.to_owned(), number.parse::<f64>().expect("--set needs a number")));
            }
            "--import" => {
                let v = value("OSC=FILE");
                let (osc, file) = v.split_once('=').expect("--import needs OSC=FILE");
                let osc: usize = osc.parse().expect("oscillators are numbered 1 to 3");
                assert!((1..=OSCS).contains(&osc), "oscillators are numbered 1 to 3");
                imports.push((osc - 1, PathBuf::from(file)));
            }
            "--play" => keys.extend(value("keys").split(',').map(|k| k.trim().parse::<u8>().expect("keys are numbers from 0 to 127"))),
            "--page" => {
                page = match value("a page").as_str() {
                    "sound" => Page::Sound,
                    "effects" => Page::Effects,
                    "matrix" => Page::Matrix,
                    other => panic!("no page {other}"),
                }
            }
            "--tab" => shown_tab = tab(&value("a tab")),
            "--open" => opened = value("presets, save, tables or import"),
            "--do" => script = acts(&value("what to do")),
            "--live" => alive = true,
            "--beats" => beats = value("a number").parse().expect("--beats needs a number"),
            "--bpm" => bpm = value("a tempo").parse().expect("--bpm needs a number"),
            other => panic!("unknown argument {other}"),
        }
    }

    let core = Core::with_folder(Some(folder));
    wait("reading the presets", || !core.is_scanning());
    if list {
        for p in core.presets().iter() {
            println!("{} / {}{}", p.category, p.name, if p.is_user() { " (user)" } else { "" });
        }
        core.shutdown();
        return;
    }
    if let Some(name) = patch {
        let wanted = name.to_lowercase();
        let presets = core.presets();
        let found = presets.iter().find(|p| p.name.to_lowercase() == wanted).or_else(|| presets.iter().find(|p| p.name.to_lowercase().contains(&wanted)));
        let found = found.unwrap_or_else(|| panic!("no preset {name}; --list shows them"));
        core.load_preset(&found.id).expect("cannot load the preset");
    }
    if let Some(file) = file {
        core.load_file(Path::new(&file)).expect("cannot load the file");
    }
    for (osc, file) in imports {
        core.import_table(osc, &file);
        wait("the import", || core.task().is_none());
        if let Some(notice) = core.take_notice() {
            eprintln!("{}", notice.text);
        }
    }
    for (key, value) in sets {
        let index = core.params.index_of_key(&key).unwrap_or_else(|| panic!("no parameter {key}"));
        core.param_set(index, value);
    }
    core.settle();
    wait("building the wavetables", || (0..OSCS).filter(|&i| core.params.get(OSC.at(i, 0)) >= 0.5 || i == 0).all(|i| core.wavetable(i).is_some()));
    if !keys.is_empty() && !alive {
        play(&core, &keys, beats, bpm);
    }
    let stop = Arc::new(AtomicBool::new(false));
    let engine = alive.then(|| {
        let (core, stop) = (core.clone(), Arc::clone(&stop));
        std::thread::spawn(move || live(&core, &keys, bpm, &stop))
    });

    let hold = !alive;
    let options = WindowOptions { title: "Growl".into(), width: WIDTH, height: HEIGHT, snapshot, script, ..WindowOptions::default() };
    let window = open(options, None, {
        let core = core.clone();
        move |waker| {
            core.set_waker(Some(Box::new(move || waker.wake())));
            let mut editor = Editor::new(core);
            editor.show_page(page);
            editor.show_tab(shown_tab);
            match opened.as_str() {
                "presets" => editor.show_presets(false),
                "save" => editor.show_presets(true),
                "tables" => editor.show_tables(0),
                "import" => editor.show_import(0),
                _ => {}
            }
            if hold {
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
