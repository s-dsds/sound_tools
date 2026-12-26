//! Plays short phrases on the four instruments and writes WAVs and, with ffmpeg on the PATH,
//! spectrograms.
//! `cargo run --release -p string-engine --example instrument-render -- <directory> [name part ...] [key=value ...]`

mod common;
use common::*;
use std::path::Path;
use string_engine::{factory_patches, render, Kind, Patch, RenderNote};

/// A phrase: name, patch, notes, tempo, seconds, and up to how many Hz the picture goes.
type Phrase = (String, Patch, Vec<RenderNote>, f64, f64, u32);

fn n(beat: f64, beats: f64, key: u8, velocity: f32) -> RenderNote {
    RenderNote::new(beat, beats, key, velocity)
}

/// What everybody plays first.
fn first(kind: Kind) -> Vec<Phrase> {
    let name = |what: &str| format!("{}-{what}", kind.key());
    let init = Patch::init(kind);
    let top = if kind.is_guitar() { 8000 } else { 4000 };
    let keys = keys(kind);
    let mut all = Vec::new();

    // One key or chord held, as it comes out of the box.
    all.push((name("held"), init.clone(), notes(keys, 0.5, 4.0, 0.8), 120.0, 3.5, top));

    // Every style once, a second and a half each.
    let mut styles = Vec::new();
    for (i, _, key) in style_keys(kind) {
        let at = 0.5 + 3.0 * i as f64;
        styles.push(n(at - 0.1, 2.4, key, 1.0));
        styles.extend(notes(keys, at, 2.0, 0.8));
    }
    all.push((name("styles"), init.clone(), styles, 120.0, 19.0, top));

    // Dynamics: from as soft as it goes to as hard, touch and all.
    let soft_to_hard = (0..9).flat_map(|i| notes(keys, 0.5 + 1.5 * f64::from(i), 1.1, 0.12 + 0.11 * i as f32)).collect();
    all.push((name("dynamics"), init.clone(), soft_to_hard, 120.0, 8.0, top));

    // A scale of single notes.
    let root = if kind.is_guitar() { 57 } else { 33 };
    let scale = [0, 3, 5, 7, 10, 12, 10, 7, 5, 3, 0].iter().enumerate();
    let scale = scale.map(|(i, k)| n(0.5 + 0.5 * i as f64, 0.48, root + k, if i % 2 == 0 { 0.85 } else { 0.68 })).collect();
    all.push((name("scale"), init, scale, 110.0, 4.5, top));

    // The first patches with their patterns, over two chords.
    for (i, patch) in factory_patches(kind).iter().enumerate().take(3) {
        if patch.grooves[0].is_empty() {
            continue;
        }
        let bpm = match kind {
            Kind::Upright => 130.0,
            Kind::Offbeat => 76.0,
            Kind::Wacka => 104.0,
            Kind::Roots | Kind::Dubwise => 72.0,
        };
        let mut line = notes(keys, 0.0, 7.9, 0.8);
        let up: Vec<u8> = keys.iter().map(|k| k + 5).collect();
        line.extend(notes(&up, 8.0, 7.9, 0.8));
        all.push((name(&format!("groove{}", i + 1)), patch.clone(), line, bpm, 16.0 * 60.0 / bpm + 2.0, top));
    }
    all
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(dir) = args.first().map(Path::new) else {
        eprintln!("which directory?");
        return;
    };
    std::fs::create_dir_all(dir).expect("make the directory");
    let only: Vec<&String> = args[1..].iter().filter(|a| !a.contains('=')).collect();
    let phrases = Kind::INSTRUMENTS.into_iter().flat_map(first);
    let phrases = phrases.filter(|p| only.is_empty() || only.iter().any(|o| p.0.contains(o.as_str())));
    std::thread::scope(|scope| {
        for (name, mut patch, notes, bpm, seconds, top) in phrases {
            for (key, value) in args.iter().filter_map(|a| a.split_once('=')) {
                patch.set(key, value.parse().expect("a number"));
            }
            scope.spawn(move || {
                let x = render(&patch, SR, &notes, bpm, seconds);
                let wav = dir.join(format!("{name}.wav"));
                write_wav(&wav, &x);
                picture(&wav, top);
                println!("{name:20} peak {:6.1} dB, loudest 0.4 s {:6.1} LUFS", db(peak(&x[0]).max(peak(&x[1]))), loudness(&x));
            });
        }
    });
}
