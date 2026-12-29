//! Writes the factory sounds on their phrases as float WAV files.
//!
//!     sweep-render FOLDER [NAME]

use std::io::Write;
use sweep_engine::{presets, render};

const RATE: u32 = 48_000;

fn main() -> std::io::Result<()> {
    let mut args = std::env::args().skip(1);
    let folder = std::path::PathBuf::from(args.next().expect("a folder"));
    let wanted = args.next().unwrap_or_default().to_lowercase();
    std::fs::create_dir_all(&folder)?;
    for p in presets::factory().iter().filter(|p| p.patch.name.to_lowercase().contains(&wanted)) {
        let [l, r] = render(&p.patch, f64::from(RATE), &p.phrase.notes(), p.phrase.bpm, p.phrase.seconds());
        let mut file = std::io::BufWriter::new(std::fs::File::create(folder.join(format!("{}.wav", p.patch.name)))?);
        let bytes = (l.len() * 8) as u32;
        file.write_all(b"RIFF")?;
        file.write_all(&(36 + bytes).to_le_bytes())?;
        file.write_all(b"WAVEfmt ")?;
        for part in [16u32, 2 << 16 | 3, RATE, RATE * 8, 32 << 16 | 8] {
            file.write_all(&part.to_le_bytes())?;
        }
        file.write_all(b"data")?;
        file.write_all(&bytes.to_le_bytes())?;
        for (l, r) in l.iter().zip(&r) {
            file.write_all(&l.to_le_bytes())?;
            file.write_all(&r.to_le_bytes())?;
        }
    }
    Ok(())
}
