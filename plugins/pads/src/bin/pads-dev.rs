//! The editor in a standalone window, without a host. For development and screenshots.
//!
//! pads-dev [--snapshot OUT.png] [--empty] [--sample N=FILE]... [--select N] [--hit N[,N...]]
//!   [--set PARAM=VALUE]... [--rename N=NAME]...
//!
//! Pads are numbered 1 to 64 (bank A is 1 to 16). `--empty` starts from an empty kit instead of
//! the factory one, `--sample 5=/path/kick.wav` puts a file on pad 5 (as if dropped there; a
//! folder puts its files on pad 5 onwards), `--select` shows a pad and its bank, `--hit` plays
//! pads through a real engine offline so they light up, `--set volume=-6` sets a parameter by its
//! key, `--rename 3=Name` renames a pad. With `--snapshot` the window saves its fourth frame as a
//! PNG and closes.

use pads::core::Core;
use pads::doc::{DropAs, Document};
use pads::editor::{Editor, HEIGHT, WIDTH};
use pads::processor::Player;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use ui_kit::window::Snapshot;
use ui_kit::{open, WindowOptions};

const SAMPLE_RATE: f64 = 48_000.0;

/// A pad number as the editor shows it (1 to 64), as an index.
fn pad_index(text: &str) -> usize {
    let n: usize = text.trim().parse().expect("pads are numbered 1 to 64");
    assert!((1..=pads_engine::PADS).contains(&n), "pads are numbered 1 to 64");
    n - 1
}

fn main() {
    let mut args = std::env::args().skip(1);
    let (mut snapshot, mut empty, mut select) = (None, false, None);
    let (mut samples, mut hits, mut sets, mut names) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    while let Some(arg) = args.next() {
        let mut value = |what: &str| args.next().unwrap_or_else(|| panic!("{arg} needs {what}"));
        match arg.as_str() {
            "--snapshot" => snapshot = Some(Snapshot { path: value("a path").into(), frame: 4 }),
            "--empty" => empty = true,
            "--select" => select = Some(pad_index(&value("a pad number"))),
            "--hit" => hits.extend(value("pad numbers").split(',').map(pad_index)),
            "--sample" => {
                let v = value("N=FILE");
                let (pad, file) = v.split_once('=').expect("--sample needs N=FILE");
                samples.push((pad_index(pad), PathBuf::from(file)));
            }
            "--set" => {
                let v = value("PARAM=VALUE");
                let (key, number) = v.split_once('=').expect("--set needs PARAM=VALUE");
                sets.push((key.to_owned(), number.parse::<f64>().expect("--set needs a number")));
            }
            "--rename" => {
                let v = value("N=NAME");
                let (pad, name) = v.split_once('=').expect("--rename needs N=NAME");
                names.push((pad_index(pad), name.to_owned()));
            }
            other => panic!("unknown argument {other}"),
        }
    }

    let core = if empty { Core::with_document(Document::empty()) } else { Core::new() };
    for (key, value) in sets {
        let index = core.params.index_of_key(&key).unwrap_or_else(|| panic!("no parameter {key}"));
        core.params.set(index, value);
    }
    for (pad, file) in &samples {
        let file = std::path::absolute(file).unwrap_or_else(|_| file.clone());
        if core.drop_files(*pad, &[file.clone()], DropAs::Pads) == 0 {
            eprintln!("{} is not an audio file (or the pad is full)", file.display());
        }
    }
    for (pad, name) in names {
        core.edit(|doc| doc.rename_pad(pad, &name));
    }
    let deadline = Instant::now() + Duration::from_secs(20);
    while core.is_loading() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    if let Some(pad) = select.or(samples.first().map(|s| s.0)) {
        core.set_view(|view| view.selected_pad = pad);
    }
    if !hits.is_empty() {
        // No audio thread here: render the hits offline, as one would, and report them.
        let mut player = Player::new(&core, SAMPLE_RATE, 256);
        for &pad in &hits {
            core.press_pad(pad, 1.0);
        }
        player.receive(&core);
        player.render(&core, 1024, |_, _, _| {});
        core.store_telemetry(player.engine.telemetry());
    }

    let options = WindowOptions { title: "Pads".into(), width: WIDTH, height: HEIGHT, snapshot, ..WindowOptions::default() };
    let window = open(options, None, {
        let core = core.clone();
        move |waker| {
            core.set_waker(Some(Box::new(move || waker.wake())));
            Editor::new(core)
        }
    })
    .expect("cannot open window");
    window.run_until_closed().expect("window failed");
    core.shutdown();
}
