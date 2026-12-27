//! Renders factory patches playing their phrases, or one patch playing notes, to WAV files
//! (32-bit float, stereo, 48 kHz).
//!
//! `cargo run --release -p horns-engine --example horns-render -- OUT.wav [--patch FILE|NAME]
//! [--bpm N] [--notes C4:0:1,E4:1:1:0.8:Fall]`: one patch. A note is KEY:BEAT:BEATS, with
//! :VELOCITY and :ARTICULATION if wanted; without notes the patch plays its phrase.
//!
//! `-- FOLDER --all`: every factory patch. `-- --list`: their names. `-- --measure`: how loud each
//! plays its phrase, and what to put into its `level`.

use dsp_kit::spec::{Shape, Spec};
use horns_engine::presets::{factory_patches, factory_phrase};
use horns_engine::render::{render, RenderNote};
use horns_engine::{Articulation, Patch};

#[path = "../tests/common/loudness.rs"]
mod loudness;

const KEY: Spec = Spec { key: "key", name: "Key", min: 0.0, max: 127.0, default: 60.0, shape: Shape::Key { off: false }, hint: "" };

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let (mut out, mut patch, mut bpm, mut notes, mut all) = (None, 0, None, None, false);
    let mut file = None;
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--patch" => {
                let name = value()?;
                match factory_patches().iter().position(|p| p.name.eq_ignore_ascii_case(&name)) {
                    Some(i) => patch = i,
                    None => {
                        let bytes = std::fs::read(&name).map_err(|e| format!("{name}: no factory patch, and no file ({e})"))?;
                        file = Some(Patch::from_json(&bytes).map_err(|e| format!("{name}: {e}"))?);
                    }
                }
            }
            "--bpm" => bpm = Some(number(&value()?)?),
            "--notes" => notes = Some(value()?.split(',').map(note).collect::<Result<Vec<_>, _>>()?),
            "--all" => all = true,
            "--list" => {
                factory_patches().iter().for_each(|p| println!("{} ({})", p.name, p.category));
                return Ok(());
            }
            "--measure" => {
                for (i, p) in factory_patches().iter().enumerate() {
                    let sound = play(p, i);
                    let off = loudness::TARGET - loudness::loudness(&sound);
                    let level = p.get("volume").unwrap_or(0.0);
                    println!("{:24} peak {:6.1} dB  level({:.1}) -> level({:.1})", p.name, loudness::db(loudness::peak(&sound)), level, level + off);
                }
                return Ok(());
            }
            _ if out.is_none() && !arg.starts_with("--") => out = Some(arg),
            _ => return Err(format!("{arg}?")),
        }
    }
    let out = out.ok_or("where to? horns-render OUT.wav [--patch FILE|NAME] [--bpm N] [--notes C4:0:1,...], or FOLDER --all")?;
    if all {
        for (i, p) in factory_patches().iter().enumerate() {
            let name = format!("{out}/{i:02} {} - {}.wav", p.category, p.name);
            save(&name, &play(p, i))?;
        }
        return Ok(());
    }
    let mut phrase = factory_phrase(patch);
    if let Some(notes) = notes {
        phrase.beats = notes.iter().map(|n| n.beat + n.beats).fold(0.0, f64::max);
        phrase.notes = notes;
    }
    phrase.bpm = bpm.unwrap_or(phrase.bpm);
    let patch = file.as_ref().unwrap_or(&factory_patches()[patch]);
    save(&out, &render(patch, 48_000.0, &phrase.notes, phrase.bpm, phrase.seconds()))
}

fn play(patch: &Patch, index: usize) -> [Vec<f32>; 2] {
    let phrase = factory_phrase(index);
    render(patch, 48_000.0, &phrase.notes, phrase.bpm, phrase.seconds())
}

fn number(text: &str) -> Result<f64, String> {
    text.parse().map_err(|_| format!("{text} is no number"))
}

fn note(text: &str) -> Result<RenderNote, String> {
    let bad = || format!("{text}: a note is KEY:BEAT:BEATS:VELOCITY:ARTICULATION, the last two if wanted");
    let parts: Vec<&str> = text.split(':').collect();
    let [key, beat, beats, more @ ..] = parts.as_slice() else { return Err(bad()) };
    let velocity = more.first().map_or(Ok(0.8), |v| number(v))? as f32;
    let how = match more.get(1) {
        Some(name) => {
            let at = Articulation::NAMES.iter().position(|n| n.eq_ignore_ascii_case(name)).ok_or_else(bad)?;
            Some(Articulation::ALL[at])
        }
        None => None,
    };
    Ok(RenderNote { key: KEY.parse(key).ok_or_else(bad)? as u8, beat: number(beat)?, beats: number(beats)?, velocity, how })
}

fn save(path: &str, sound: &[Vec<f32>; 2]) -> Result<(), String> {
    println!("{path}: {:.2} s, peak {:.1} dB", sound[0].len() as f64 / 48_000.0, loudness::db(loudness::peak(sound)));
    std::fs::write(path, wav(sound)).map_err(|e| format!("{path}: {e}"))
}

fn wav(sound: &[Vec<f32>; 2]) -> Vec<u8> {
    let data: Vec<u8> = sound[0].iter().zip(&sound[1]).flat_map(|(l, r)| [*l, *r]).flat_map(f32::to_le_bytes).collect();
    let mut w = Vec::with_capacity(data.len() + 44);
    w.extend(b"RIFF");
    w.extend((36 + data.len() as u32).to_le_bytes());
    w.extend(b"WAVEfmt ");
    w.extend(16u32.to_le_bytes());
    // Float, two channels.
    w.extend(3u16.to_le_bytes());
    w.extend(2u16.to_le_bytes());
    w.extend(48_000u32.to_le_bytes());
    w.extend((48_000u32 * 8).to_le_bytes());
    w.extend(8u16.to_le_bytes());
    w.extend(32u16.to_le_bytes());
    w.extend(b"data");
    w.extend((data.len() as u32).to_le_bytes());
    w.extend(data);
    w
}
