//! The editor in a standalone window, without a host. For development and screenshots.
//!
//! pads-dev [--snapshot OUT.png] [--empty] [--sample N=FILE]... [--select N] [--hit N[,N...]]
//!   [--set PARAM=VALUE]... [--rename N=NAME]... [--add-sample N=FILE]... [--add-drum N=SOUND]...
//!   [--layer-set N/L/KEY=VALUE]... [--mute N/L]... [--layer L] [--grid PARTS] [--zoom FROM:TO]
//!   [--browser [DIR]] [--kit-save] [--settings] [--kits] [--menu N]
//!
//! Pads are numbered 1 to 64 (bank A is 1 to 16), layers 1 to 8. `--empty` starts from an empty
//! kit instead of the factory one, `--sample 5=/path/kick.wav` puts a file on pad 5 (as if
//! dropped there; a folder puts its files on pad 5 onwards), `--select` shows a pad and its bank,
//! `--hit` plays pads through a real engine offline so they light up, `--set volume=-6` sets a
//! parameter by its key, `--rename 3=Name` renames a pad.
//!
//! For the editor's states: `--add-sample` and `--add-drum 1="Deep kick"` add a layer (a factory
//! sound by name), `--layer-set 1/2/vel_lo=64` sets a layer parameter, `--mute 1/2` mutes one,
//! `--layer 2` shows the selected pad's second layer, `--grid 16` slices on a grid instead of
//! at transients, `--zoom 0:96000` shows those frames of the sample, `--browser` opens the
//! browser (in DIR), `--kit-save` the browser to save the kit, `--settings` the settings, `--kits` the ready-made kits,
//! `--menu 3` pad 3's menu.
//!
//! With `--snapshot` the window saves its fourth frame as a PNG and closes; before it opens, the
//! samples, the synth drawing and the transients it shows are made, so they are in the picture.

use pads::core::Core;
use pads::doc::{DropAs, Document, LayerDoc, SourceDoc};
use pads::editor::{Editor, SliceMode, HEIGHT, WIDTH};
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

/// "N/L" as a pad and a layer slot.
fn pad_layer(text: &str) -> (usize, usize) {
    let (pad, layer) = text.split_once('/').expect("N/L: a pad and a layer");
    let layer: usize = layer.trim().parse().expect("layers are numbered 1 to 8");
    assert!((1..=pads_engine::LAYERS).contains(&layer), "layers are numbered 1 to 8");
    (pad_index(pad), layer - 1)
}

/// What the window shows once open.
#[derive(Default)]
struct Show {
    layer: Option<usize>,
    slicing: Option<SliceMode>,
    zoom: Option<(f64, f64)>,
    browser: bool,
    kit_save: bool,
    settings: bool,
    kits: bool,
    menu: Option<usize>,
}

fn main() {
    let mut args = std::env::args().skip(1).peekable();
    let (mut snapshot, mut empty, mut select) = (None, false, None);
    let (mut samples, mut hits, mut sets, mut names) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let (mut layer_files, mut drums, mut layer_sets, mut mutes) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut show = Show::default();
    let mut browse_dir = None;
    while let Some(arg) = args.next() {
        if arg == "--browser" {
            show.browser = true;
            if args.peek().is_some_and(|a| !a.starts_with("--")) {
                browse_dir = args.next().map(PathBuf::from);
            }
            continue;
        }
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
            "--add-sample" => {
                let v = value("N=FILE");
                let (pad, file) = v.split_once('=').expect("--add-sample needs N=FILE");
                layer_files.push((pad_index(pad), PathBuf::from(file)));
            }
            "--add-drum" => {
                let v = value("N=SOUND");
                let (pad, name) = v.split_once('=').expect("--add-drum needs N=SOUND");
                let sound = drum_synth::factory_sounds().into_iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).unwrap_or_else(|| panic!("no factory sound {name}"));
                drums.push((pad_index(pad), sound.1));
            }
            "--layer-set" => {
                let v = value("N/L/KEY=VALUE");
                let (target, number) = v.split_once('=').expect("--layer-set needs N/L/KEY=VALUE");
                let (pad_layer_text, key) = target.rsplit_once('/').expect("--layer-set needs N/L/KEY=VALUE");
                layer_sets.push((pad_layer(pad_layer_text), key.to_owned(), number.parse::<f32>().expect("--layer-set needs a number")));
            }
            "--mute" => mutes.push(pad_layer(&value("N/L"))),
            "--layer" => {
                let n: usize = value("a layer number").parse().expect("layers are numbered 1 to 8");
                show.layer = Some(n.clamp(1, pads_engine::LAYERS) - 1);
            }
            "--grid" => show.slicing = Some(SliceMode::Grid(value("a number of parts").parse().expect("--grid needs a number"))),
            "--zoom" => {
                let v = value("FROM:TO");
                let (from, to) = v.split_once(':').expect("--zoom needs FROM:TO");
                show.zoom = Some((from.parse().expect("--zoom needs frames"), to.parse().expect("--zoom needs frames")));
            }
            "--settings" => show.settings = true,
            "--kits" => show.kits = true,
            "--kit-save" => show.kit_save = true,
            "--menu" => show.menu = Some(pad_index(&value("a pad number"))),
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
    for (pad, file) in &layer_files {
        let file = std::path::absolute(file).unwrap_or_else(|_| file.clone());
        if core.drop_files(*pad, &[file.clone()], DropAs::Layers) == 0 {
            eprintln!("{} is not an audio file (or the pad is full)", file.display());
        }
    }
    for (pad, sound) in drums {
        if core.edit(|doc| doc.add_layer(pad, LayerDoc::synth(sound))).is_none() {
            eprintln!("pad {} is full", pad + 1);
        }
    }
    for ((pad, layer), key, number) in layer_sets {
        if !core.edit(|doc| doc.layer_mut(pad, layer).is_some_and(|l| l.set(&key, number))) {
            eprintln!("pad {} has no layer {} or no parameter {key}", pad + 1, layer + 1);
        }
    }
    for (pad, layer) in mutes {
        core.edit(|doc| doc.layer_mut(pad, layer).map(|l| l.mute = true));
    }
    for (pad, name) in names {
        core.edit(|doc| doc.rename_pad(pad, &name));
    }
    let deadline = Instant::now() + Duration::from_secs(20);
    while core.is_loading() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    let selected = select.or(samples.first().map(|s| s.0)).or(layer_files.first().map(|s| s.0));
    if let Some(pad) = selected {
        core.set_view(|view| view.selected_pad = pad);
    }
    if let Some(dir) = browse_dir {
        let dir = std::path::absolute(&dir).unwrap_or(dir);
        core.set_view(|view| view.browser_dir = Some(dir));
    }
    // What the selected layer shows is made in the background: have it ready for the picture.
    let doc = core.doc();
    let pad = doc.view.selected_pad;
    let shown = show.layer.filter(|&l| doc.pads[pad].layers[l].is_some()).or_else(|| doc.pads[pad].layers.iter().position(Option::is_some));
    let source = shown.and_then(|l| doc.pads[pad].layers[l].as_ref()).map(|l| l.source.clone());
    while Instant::now() < deadline {
        let ready = match &source {
            Some(SourceDoc::Synth(sound)) => core.synth_preview(sound).is_some(),
            Some(SourceDoc::Sample { path, .. }) if show.slicing.is_none() => core.transients(path, 0.5).is_some() || core.sample_status(path).is_some_and(|s| !s.is_ready()),
            _ => true,
        };
        if ready {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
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
            let mut editor = Editor::new(core);
            if let Some(layer) = show.layer {
                editor.select_layer(layer);
            }
            if let Some(mode) = show.slicing {
                editor.set_slicing(mode);
            }
            if let Some((from, to)) = show.zoom {
                editor.zoom_sample(from, to);
            }
            if show.browser {
                editor.show_browser();
            }
            if show.kit_save {
                editor.show_kit_save();
            }
            if show.kits {
                editor.show_kits();
            }
            if show.settings {
                editor.show_settings();
            }
            if let Some(pad) = show.menu {
                editor.open_pad_menu(pad);
            }
            editor
        }
    })
    .expect("cannot open window");
    window.run_until_closed().expect("window failed");
    core.shutdown();
}
