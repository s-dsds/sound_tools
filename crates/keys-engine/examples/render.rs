//! Sounds as WAV files.
//!
//! `keys-render DIR`: every factory preset playing a short phrase that suits it.
//! `keys-render FILE.wav "Preset name"`: one of them.
//! `keys-render FILE.wav KEY VELOCITY HELD SECONDS [parameter=value ...]`: one note of the init
//! patch with some parameters changed (plain values, choices by number).

use keys_engine::presets::phrase;
use keys_engine::{factory_patches, render, Patch, RenderNote};
use std::io::Write;
use std::path::Path;

const RATE: u32 = 48_000;

/// Stereo, 32-bit float.
fn write_wav(path: &Path, sound: &[Vec<f32>; 2]) -> std::io::Result<()> {
    let bytes = sound[0].len() as u32 * 8;
    let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);
    f.write_all(b"RIFF")?;
    f.write_all(&(36 + bytes).to_le_bytes())?;
    f.write_all(b"WAVEfmt ")?;
    f.write_all(&16u32.to_le_bytes())?;
    // Format 3 is floating point.
    for v in [3u16, 2] {
        f.write_all(&v.to_le_bytes())?;
    }
    f.write_all(&RATE.to_le_bytes())?;
    f.write_all(&(RATE * 8).to_le_bytes())?;
    for v in [8u16, 32] {
        f.write_all(&v.to_le_bytes())?;
    }
    f.write_all(b"data")?;
    f.write_all(&bytes.to_le_bytes())?;
    for (l, r) in sound[0].iter().zip(&sound[1]) {
        f.write_all(&l.to_le_bytes())?;
        f.write_all(&r.to_le_bytes())?;
    }
    f.flush()
}

fn play(patch: &Patch, path: &Path) -> std::io::Result<()> {
    let phrase = phrase(patch);
    write_wav(path, &render(patch, f64::from(RATE), &phrase.notes, phrase.bpm, phrase.seconds))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize| args[i].parse::<f64>().map_err(|e| format!("{}: {e}", args[i]));
    match args.len() {
        1 => {
            let dir = Path::new(&args[0]);
            std::fs::create_dir_all(dir)?;
            for (i, patch) in factory_patches().iter().enumerate() {
                let name: String = patch.name.chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
                play(patch, &dir.join(format!("{i:02}-{name}.wav")))?;
            }
        }
        2 => {
            let patch = factory_patches().iter().find(|p| p.name == args[1]).ok_or("there is no such preset")?;
            play(patch, Path::new(&args[0]))?;
        }
        5.. => {
            let mut patch = Patch::init();
            for set in &args[5..] {
                let (key, value) = set.split_once('=').ok_or("parameters are given as key=value")?;
                patch = patch.with(key, value.parse()?);
            }
            let note = RenderNote { beat: 0.0, beats: number(3)?, key: number(1)? as u8, velocity: number(2)? as f32 };
            write_wav(Path::new(&args[0]), &render(&patch, f64::from(RATE), &[note], 60.0, number(4)?))?;
        }
        _ => return Err("keys-render DIR | FILE.wav \"Preset\" | FILE.wav KEY VELOCITY HELD SECONDS [parameter=value ...]".into()),
    }
    Ok(())
}
