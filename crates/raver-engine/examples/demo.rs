//! Plays every factory sound on a phrase that suits it, one WAV file per group.
//!
//! `cargo run --release -p raver-engine --example raver-demo -- FOLDER [PART OF A NAME]`

use raver_engine::{presets, render};
use std::io::Write;
use std::path::Path;

const RATE: u32 = 48_000;

/// 16 bits, stereo.
fn write(path: &Path, sound: &[Vec<f32>; 2]) -> std::io::Result<()> {
    let bytes = sound[0].len() as u32 * 4;
    let mut file = std::io::BufWriter::new(std::fs::File::create(path)?);
    file.write_all(b"RIFF")?;
    file.write_all(&(36 + bytes).to_le_bytes())?;
    file.write_all(b"WAVEfmt ")?;
    file.write_all(&16u32.to_le_bytes())?;
    for half in [1u16, 2, RATE as u16, (RATE >> 16) as u16, (RATE * 4) as u16, (RATE * 4 >> 16) as u16, 4, 16] {
        file.write_all(&half.to_le_bytes())?;
    }
    file.write_all(b"data")?;
    file.write_all(&bytes.to_le_bytes())?;
    for (l, r) in sound[0].iter().zip(&sound[1]) {
        for x in [l, r] {
            file.write_all(&((x.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes())?;
        }
    }
    file.flush()
}

fn main() -> std::io::Result<()> {
    let mut args = std::env::args().skip(1);
    let Some(folder) = args.next() else {
        eprintln!("raver-demo FOLDER [PART OF A NAME]");
        std::process::exit(2);
    };
    let only = args.next().map(|s| s.to_lowercase());
    std::fs::create_dir_all(&folder)?;
    for group in presets::GROUPS {
        let mut all = [Vec::new(), Vec::new()];
        for preset in presets::factory().iter().filter(|p| p.patch.group == group) {
            if only.as_ref().is_some_and(|only| !preset.patch.name.to_lowercase().contains(only)) {
                continue;
            }
            let phrase = &preset.phrase;
            println!("{group}: {} at {:.1} s", preset.patch.name, all[0].len() as f64 / f64::from(RATE));
            let sound = render(&preset.patch, f64::from(RATE), &phrase.notes(), phrase.bpm, phrase.seconds());
            for (all, side) in all.iter_mut().zip(sound) {
                all.extend(side);
                all.extend(vec![0.0; RATE as usize / 4]);
            }
        }
        if !all[0].is_empty() {
            let name = group.to_lowercase().replace(" & ", "-").replace(' ', "-");
            write(&Path::new(&folder).join(format!("raver-{name}.wav")), &all)?;
        }
    }
    Ok(())
}
