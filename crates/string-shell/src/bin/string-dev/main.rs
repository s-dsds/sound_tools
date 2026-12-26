//! The editors in a standalone window, without a host. For development and screenshots.
//!
//! string-dev --kind upright|offbeat|wacka|roots|dubwise [--snapshot OUT.png] [--preset NAME]
//!   [--file PRESET] [--rig WIRES] [--presets DIR] [--list] [--set PARAM=VALUE]... [--play NOTES] [--bpm BPM]
//!   [--at SECONDS] [--wheel BEND] [--pretend CHORD] [--groove] [--page play|rig|groove|desk]
//!   [--open presets] [--do ACTS] [--live] [--cost] [--tell] [--in TRACK|FILE.wav] [--desk MOVES]
//!
//! `--rig "in > phaser > tape_echo*0.4 > out | in > out"` wires devices, by their keys, before anything is set;
//! `spring#2` is another of the same kind.
//!
//! `--preset "One Drop"` starts with a preset by name (any case; part of a name will do),
//! `--list` prints the presets and ends, `--set wah_pedal=0.5` sets a parameter by its key.
//!
//! `--play "45@0=2*80 57+60+64@2"` plays notes through a real engine: keys, the beat they start at
//! (0), the beats they are held (1), how hard in percent (80). The song runs at `--bpm` (100, and 76 with the
//! built-in song). The window shows how it looks `--at` seconds from the start (0.3), having watched all
//! that came before, with the pitch wheel at `--wheel` (0, -1 to 1); `--tell` prints it instead. `--pretend Am7`
//! shows made-up hands and strings instead. `--groove` puts a pattern in slot A and turns it on.
//!
//! An effect gets a sound instead of notes, over and over: `--in` names a track of a built-in song (mix, drums,
//! bass, skank, snare, click, noise) or a WAV of 48 kHz. `--desk "throw 1..2, drop 4..6, hand1 0..3 0..1"` is what
//! somebody does to it meanwhile, in seconds. As above, `--at` is when one looks, and `--live` lets it run.
//!
//! User presets are looked for in `--presets`, by default a folder under the system's temporary
//! folder, so trying things out never touches the real ones.
//!
//! `--page` picks the page to begin with (the first). `--do` plays a pretend user before the snapshot, one
//! thing a frame, separated by spaces: `400,300` moves the pointer there, `press`, `release`, `double`, `right`, `click` (press and
//! release), `wheel:1`, `shift:1`, `ctrl:1`, `middle:1`, `type:text`, `key:c`, `enter`, `escape`,
//! `delete`, `left`, `right-key`, `up`, `down`, `wait`. `--live` runs the engine in
//! real time but unheard instead, playing the notes over and over (or, with `--pretend`, made-up
//! strings that move), so the keyboard on screen plays and everything moves. `--cost` tells now and then
//! what the window costs.

mod cost;
#[path = "../../../../string-engine/examples/common/moves.rs"]
mod moves;
mod play;
#[path = "../../../../string-engine/examples/common/song.rs"]
mod song;
#[path = "../../../../string-engine/examples/common/wav.rs"]
mod wav;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use string_engine::{Kind, RenderNote};
use string_shell::core::Core;
use string_shell::editor::{Editor, Tab, HEIGHT, WIDTH};
use string_shell::looks;
use ui_kit::window::{Act, Snapshot};
use ui_kit::{open, Key, Pos, WindowOptions};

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
            "ctrl" => all.push(Act::Ctrl(value == "1")),
            "middle" => all.push(Act::Middle(value == "1")),
            "enter" => all.push(Act::Key(Key::Enter)),
            "delete" => all.push(Act::Key(Key::Delete)),
            "left" => all.push(Act::Key(Key::Left)),
            "right-key" => all.push(Act::Key(Key::Right)),
            "up" => all.push(Act::Key(Key::Up)),
            "down" => all.push(Act::Key(Key::Down)),
            "key" => all.extend(value.chars().map(|c| Act::Key(Key::Char(c)))),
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
    let (mut given, mut desk) = (None::<String>, String::new());
    let mut folder = std::env::temp_dir().join("string-dev-presets");
    let mut wires = None;
    let (mut sets, mut notes): (Vec<(String, f64)>, Vec<RenderNote>) = (Vec::new(), Vec::new());
    let (mut at, mut bpm, mut wheel, mut tell, mut timed) = (0.3, None, 0.0, false, false);
    let (
        mut page, mut opened, mut script, mut alive, mut chord, mut pattern,
    ) = (None, String::new(), Vec::new(), false, None::<String>, false);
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
            "--rig" => wires = Some(value("boxes and cables")),
            "--list" => list = true,
            "--set" => {
                let v = value("PARAM=VALUE");
                let (key, number) = v.split_once('=').expect("--set needs PARAM=VALUE");
                sets.push((key.to_owned(), number.parse().expect("--set needs a number")));
            }
            "--play" => notes = play::score(&value("notes")),
            "--pretend" => chord = Some(value("a chord name")),
            "--groove" => pattern = true,
            "--page" => {
                let name = value("a page").to_lowercase();
                page = Some(*Tab::ALL.iter().find(|t| t.name().to_lowercase() == name).unwrap_or_else(|| panic!("no page {name}")));
            }
            "--open" => opened = value("presets"),
            "--do" => script = acts(&value("what to do")),
            "--live" => alive = true,
            "--in" => given = Some(value("a track or a file")),
            "--desk" => desk = value("what happens at the desk"),
            "--cost" => timed = true,
            "--tell" => tell = true,
            "--wheel" => wheel = value("-1 to 1").parse().expect("--wheel needs a number"),
            "--at" => at = value("a time").parse().expect("--at needs seconds"),
            "--bpm" => bpm = Some(value("a tempo").parse().expect("--bpm needs a number")),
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
    if let Some(wires) = wires {
        core.edit_rig("Rig", |b| *b = play::wired(&wires));
    }
    if pattern {
        core.edit(|p| {
            p.set("groove_on", 1.0);
            p.grooves[0] = play::groove(kind);
        });
    }
    for (key, value) in sets {
        let index = core.params.index_of_key(&key).unwrap_or_else(|| panic!("no parameter {key}"));
        core.param_set(index, value);
    }
    // An effect with nothing going in is no sight, so while it runs it gets the song.
    let given = given.or_else(|| (kind.is_effect() && alive).then(|| "mix".to_owned())).filter(|_| kind.is_effect());
    let own = given.as_ref().is_some_and(|name| song::TRACKS.contains(&name.as_str()));
    let bpm = bpm.unwrap_or(if own { song::BPM } else { 100.0 });
    let mut tape = given.map(|name| play::Tape::new(&name, &desk).unwrap_or_else(|e| panic!("{e}")));
    let stop = Arc::new(AtomicBool::new(false));
    let (mut engine, mut told) = (None, Vec::new());
    match (&chord, alive) {
        (Some(chord), false) => {
            told = (1..=19).map(|k| play::pretend(kind, chord, f64::from(k) / play::REPORTS, pattern)).collect();
        }
        (None, false) if !notes.is_empty() || tape.is_some() => told = play::play(&core, &notes, tape.take(), bpm, at, wheel),
        (None, false) => {}
        (chord, true) => {
            let (core, stop, chord, tape) = (core.clone(), Arc::clone(&stop), chord.clone(), tape.take());
            engine = Some(std::thread::spawn(move || match chord {
                Some(chord) => {
                    let start = Instant::now();
                    while !stop.load(Ordering::Relaxed) {
                        core.store_telemetry(&play::pretend(kind, &chord, start.elapsed().as_secs_f64(), pattern));
                        std::thread::sleep(Duration::from_millis(11));
                    }
                }
                None => play::live(&core, &notes, tape, bpm, &stop),
            }));
        }
    }

    if tell {
        play::tell(&told, kind);
        core.shutdown();
        return;
    }

    let options = WindowOptions {
        title: kind.name().into(), width: WIDTH, height: HEIGHT, snapshot, script, ..WindowOptions::default()
    };
    let window = open(options, None, {
        let core = core.clone();
        move |waker| {
            core.set_waker(Some(Box::new(move || waker.wake())));
            let mut editor = Editor::new(core, looks::of(kind));
            if let Some(page) = page {
                editor.show(page);
            }
            editor.show_presets(opened == "presets");
            if !alive {
                editor.rehearse(&told, 1.0 / play::REPORTS as f32);
            }
            cost::Timed::new(editor, timed)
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
