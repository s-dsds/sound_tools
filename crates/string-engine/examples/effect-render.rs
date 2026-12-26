//! A sound file through Dubwise.
//!
//! effect-render PRESET IN.wav|TRACK OUT.wav [--bpm BPM] [--tail SECONDS] [--do "throw 4..5, drop 8..12"]
//!   [--set KEY=VALUE]... [--picture]
//! effect-render --list
//!
//! PRESET is the name of a factory sound (any case; part of it will do) or a preset file. Instead of a file a
//! track of our own goes in: mix, drums, bass, skank, snare, click, noise. `--do`: throw, drop, hold, kick,
//! hand1, hand2 or the key of any parameter, with seconds as `from..to`, and values if it is no pad: `hand1
//! 2..4 0..1`. `--tail`: how long it goes on after the end of the file (4).

mod common;
#[path = "common/moves.rs"]
mod moves;
#[path = "common/song.rs"]
mod song;
#[path = "common/wav.rs"]
mod wav;

use std::path::Path;
use string_engine::{factory_patches, render, Kind, Patch};

fn preset(name: &str) -> Result<Patch, String> {
    if Path::new(name).is_file() {
        let bytes = std::fs::read(name).map_err(|e| format!("{name}: {e}"))?;
        return Patch::from_json(Kind::Dubwise, &bytes).map_err(|e| format!("{name}: {e:?}"));
    }
    let (all, wanted) = (factory_patches(Kind::Dubwise), name.to_lowercase());
    let named = |fits: &dyn Fn(&str) -> bool| all.iter().find(|p| fits(&p.name.to_lowercase())).cloned();
    named(&|n| n == wanted).or_else(|| named(&|n| n.contains(&wanted))).ok_or_else(|| format!("no preset {name}; --list shows them"))
}

fn run() -> Result<(), String> {
    let (mut names, mut args) = (Vec::new(), std::env::args().skip(1));
    let (mut bpm, mut tail, mut what, mut sets, mut picture) = (song::BPM, 4.0, Vec::new(), Vec::new(), false);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{arg} needs a value"));
        let number = |v: String| v.parse::<f64>().map_err(|_| format!("{v:?} is not a number"));
        match arg.as_str() {
            "--list" => {
                factory_patches(Kind::Dubwise).iter().for_each(|p| println!("{} / {}", p.category, p.name));
                return Ok(());
            }
            "--bpm" => bpm = number(value()?)?,
            "--tail" => tail = number(value()?)?,
            "--do" => what = moves::read(&value()?)?,
            "--set" => sets.push(value()?),
            "--picture" => picture = true,
            _ => names.push(arg),
        }
    }
    let [name, input, output] = &names[..] else {
        return Err("effect-render PRESET IN.wav|TRACK OUT.wav; --list shows the presets".into());
    };
    let mut patch = preset(name)?;
    for set in sets {
        let (key, v) = set.split_once('=').ok_or("--set needs KEY=VALUE")?;
        patch.set(key, v.parse().map_err(|_| format!("{v:?} is not a number"))?);
    }
    let (sound, sr) = match song::track(input, common::SR, 32.0 * 60.0 / song::BPM) {
        Some(sound) => (sound, common::SR),
        None => wav::read(Path::new(input))?,
    };
    let seconds = sound[0].len() as f64 / sr + tail.max(0.0);
    let out = render::effect(&patch, sr, [&sound[0], &sound[1]], bpm, &what, seconds);
    wav::write(Path::new(output), &out, sr)?;
    if picture {
        common::picture(Path::new(output), 12_000);
    }
    let db = |x: &[Vec<f32>; 2]| common::db(common::peak(&x[0]).max(common::peak(&x[1])));
    println!("{}: {seconds:.1} s, peak {:.1} dB, {:.1} dB before", patch.name, db(&out), db(&sound));
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
