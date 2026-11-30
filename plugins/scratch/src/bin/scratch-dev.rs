//! The editor in a standalone window, without a host or audio. For development and screenshots.
//!
//! scratch-dev [--sample FILE] [--snapshot OUT.png] [--browser] [--settings] [--move N] [--cue SECONDS]...
//!   [--zoom START SPAN] [--select N] [--depth V] [--cut V] [--weight V] [--speed V]

use scratch::core::Core;
use scratch::doc::Cue;
use scratch::editor::{Editor, HEIGHT, WIDTH};
use scratch_engine::Telemetry;
use std::time::{Duration, Instant};
use ui_kit::window::Snapshot;
use ui_kit::{open, WindowOptions};

fn main() {
    let mut args = std::env::args().skip(1);
    let (mut sample, mut snapshot, mut cues, mut playing, mut settings) = (None, None, Vec::new(), None, false);
    let (mut zoom, mut knobs, mut select) = (None, Vec::new(), None);
    while let Some(arg) = args.next() {
        let mut value = || args.next().unwrap_or_else(|| panic!("{arg} needs a value"));
        match arg.as_str() {
            "--sample" => sample = Some(value()),
            "--snapshot" => snapshot = Some(Snapshot { path: value().into(), frame: 4 }),
            "--cue" => cues.push(value().parse::<f64>().expect("--cue takes seconds")),
            "--move" => playing = Some(value().parse::<usize>().expect("--move takes an index")),
            "--zoom" => zoom = Some((value().parse::<f64>().expect("start"), value().parse::<f64>().expect("span"))),
            "--select" => select = Some(value().parse::<usize>().expect("--select takes an index")),
            "--depth" => knobs.push((scratch::params::DEPTH, value().parse::<f64>().expect("number"))),
            "--cut" => knobs.push((scratch::params::CUT, value().parse::<f64>().expect("number"))),
            "--weight" => knobs.push((scratch::params::WEIGHT, value().parse::<f64>().expect("number"))),
            "--speed" => knobs.push((scratch::params::SPEED, value().parse::<f64>().expect("number"))),
            "--settings" => settings = true,
            other => panic!("unknown argument {other}"),
        }
    }

    let core = Core::new();
    for (index, value) in knobs {
        core.params.set(index, value);
    }
    if let Some(path) = sample {
        core.load_sample(std::path::Path::new(&path));
        let deadline = Instant::now() + Duration::from_secs(30);
        while matches!(core.status(), scratch::core::SampleStatus::Loading(_)) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    if !cues.is_empty() {
        core.edit(|d| d.cues = cues.iter().map(|&seconds| Cue { seconds, name: String::new() }).collect());
    }
    if let Some(index) = playing {
        // No audio thread here; fake what one would report so the playheads show.
        let position = cues.first().copied().unwrap_or(0.0) + 0.08;
        core.telemetry.store(&Telemetry { position, speed: 0.0, active_move: Some(index), phase: 0.37, fader: 1.0, cue: 0 });
    }

    let options = WindowOptions { title: "Scratch".into(), width: WIDTH, height: HEIGHT, snapshot, ..WindowOptions::default() };
    let window = open(options, None, {
        let core = core.clone();
        move |waker| {
            core.set_waker(Some(Box::new(move || waker.wake())));
            let mut editor = Editor::new(core);
            if let Some((start, span)) = zoom {
                editor.pin_view(start, span);
            }
            if let Some(index) = select {
                editor.select_move(index);
            }
            if settings {
                editor.show_settings();
            }
            editor
        }
    })
    .expect("cannot open window");
    window.run_until_closed().expect("window failed");
    core.shutdown();
}
