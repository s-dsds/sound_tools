//! The editor in a standalone window, without a host. For development and screenshots.
//!
//! layers-dev [--snapshot OUT.png] [--preset NAME] [--state FILE.json] [--file SAMPLE]... [--slice PARTS]
//!   [--set PARAM=VALUE]... [--layer N] [--tab volume|pan|pitch|filter|adsr] [--tool trim|loop|sustain|slices]
//!   [--files DIR] [--play KEY[,KEY...]] [--do ACTS] [--print]
//!
//! `--file` adds a layer (any file will do) to an empty instrument, or to the preset if there is one;
//! `--slice 16` cuts the last of them evenly from C-3 up. `--play 36` plays keys through a real engine
//! offline for a tenth of a second, so that playheads and meters show something.
//!
//! `--do` plays a pretend user before the snapshot, one thing a frame, separated by spaces: `400,300`
//! moves the pointer there, `press`, `release`, `double`, `right`, `click` (press and release),
//! `wheel:1`, `shift:1`, `alt:1`, `enter`, `escape`, `wait`. `--print` writes the state it leaves.

use layers::core::Core;
use layers::editor::{Editor, Tab, Tool, HEIGHT, WIDTH};
use layers::processor::Player;
use layers_engine::{presets, Layer, State};
use std::path::PathBuf;
use std::time::{Duration, Instant};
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
            "double" => all.extend([Act::Double, Act::Release]),
            "right" => all.push(Act::RightPress),
            "click" => all.extend([Act::Press, Act::Release, Act::Wait]),
            "wheel" => all.push(Act::Wheel(value.parse().expect("wheel:NUMBER"))),
            "shift" => all.push(Act::Shift(value == "1")),
            "alt" => all.push(Act::Alt(value == "1")),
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
    let (mut snapshot, mut state, mut files, mut slice) = (None, None, Vec::new(), None);
    let (mut sets, mut layer, mut tab, mut tool) = (Vec::new(), None, None, None);
    let (mut browse, mut keys, mut script, mut print) = (None, Vec::new(), Vec::new(), false);
    while let Some(arg) = args.next() {
        let mut value = |what: &str| args.next().unwrap_or_else(|| panic!("{arg} needs {what}"));
        match arg.as_str() {
            "--snapshot" => snapshot = Some(Snapshot { path: value("a path").into(), frame: 4 }),
            "--preset" => {
                let name = value("a name");
                state = Some(presets::named(&name).unwrap_or_else(|| panic!("no preset {name}")).state);
            }
            "--state" => {
                let bytes = std::fs::read(value("a file")).expect("cannot read the state");
                state = Some(State::from_json(&bytes).expect("not a state"));
            }
            "--file" => files.push(PathBuf::from(value("a file"))),
            "--slice" => slice = Some(value("a number of parts").parse::<usize>().expect("--slice needs a number")),
            "--set" => {
                let v = value("PARAM=VALUE");
                let (key, number) = v.split_once('=').expect("--set needs PARAM=VALUE");
                sets.push((key.to_owned(), number.parse::<f64>().expect("--set needs a number")));
            }
            "--layer" => layer = Some(value("a number").parse::<usize>().expect("layers are numbered from 1")),
            "--tab" => {
                tab = Some(match value("a tab").as_str() {
                    "volume" => Tab::Volume,
                    "pan" => Tab::Pan,
                    "pitch" => Tab::Pitch,
                    "filter" => Tab::Filter,
                    "adsr" => Tab::Quick,
                    other => panic!("no tab {other}"),
                });
            }
            "--tool" => {
                tool = Some(match value("a tool").as_str() {
                    "trim" => Tool::Trim,
                    "loop" => Tool::Loop,
                    "sustain" => Tool::Sustain,
                    "slices" => Tool::Slices,
                    other => panic!("no tool {other}"),
                });
            }
            "--files" => browse = Some(PathBuf::from(value("a folder"))),
            "--play" => keys.extend(value("keys").split(',').map(|k| k.trim().parse::<u8>().expect("keys are numbers from 0 to 127"))),
            "--do" => script = acts(&value("what to do")),
            "--print" => print = true,
            other => panic!("unknown argument {other}"),
        }
    }

    let empty = !files.is_empty();
    let core = Core::with_state(state.unwrap_or_else(|| if empty { State::default() } else { presets::presets().swap_remove(0).state }));
    for file in files {
        core.add_layer(Layer::file(std::path::absolute(&file).unwrap_or(file)));
    }
    let end = Instant::now() + Duration::from_secs(60);
    while core.is_loading() {
        assert!(Instant::now() < end, "the files took too long");
        std::thread::sleep(Duration::from_millis(5));
    }
    if let Some(parts) = slice {
        let last = core.instrument().layers.len() - 1;
        let sound = core.snapshot().samples[last].clone().expect("a sound to slice");
        core.edit_layer(last, |l| l.set_slices(&sample_kit::slice::grid(sound.frames(), parts), 36));
    }
    for (key, value) in sets {
        core.param_set(core.params.index_of_key(&key).unwrap_or_else(|| panic!("no parameter {key}")), value);
    }
    if let Some(layer) = layer {
        core.set_view(|v| v.layer = layer.saturating_sub(1));
    }
    if !keys.is_empty() {
        let mut player = Player::new(&core, 48_000.0, 256);
        keys.iter().for_each(|k| core.press_pointer(*k, 1.0));
        player.receive(&core);
        player.render(4800, |_, _, _| {});
        core.telemetry.store(*player.engine.telemetry());
    }

    let options = WindowOptions { title: "Layers".into(), width: WIDTH, height: HEIGHT, snapshot, script, ..WindowOptions::default() };
    let window = open(options, None, {
        let core = core.clone();
        move |waker| {
            core.set_waker(Some(Box::new(move || waker.wake())));
            let mut editor = Editor::new(core);
            tab.into_iter().for_each(|t| editor.show_tab(t));
            tool.into_iter().for_each(|t| editor.show_tool(t));
            if let Some(folder) = &browse {
                editor.show_files(Some(folder), None);
            }
            editor
        }
    })
    .expect("cannot open window");
    window.run_until_closed().expect("window failed");
    if print {
        println!("{}", String::from_utf8_lossy(&core.save_state()));
    }
    core.shutdown();
}
