//! Helpers shared by the drum-synth tools: finding sounds by name, reading and writing audio.

#![allow(dead_code)]

use drum_synth::{factory_kit, factory_sounds, Sound};
use std::io::Write;
use std::path::Path;

/// A factory or kit sound by name (case-insensitive); kit names win.
pub fn find_sound(name: &str) -> Option<(&'static str, Sound)> {
    let kit = factory_kit();
    kit.iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .copied()
        .or_else(|| factory_sounds().into_iter().find(|(n, _)| n.eq_ignore_ascii_case(name)))
}

/// A file decoded to mono, with its sample rate.
pub fn load_mono(path: &Path) -> Result<(Vec<f32>, f64), String> {
    let data = sample_kit::loader::load(path).map_err(|e| e.to_string())?;
    let channels = data.channels();
    let n = data.frames();
    let scale = 1.0 / channels.len().max(1) as f32;
    let mono = (0..n).map(|i| channels.iter().map(|c| c[i]).sum::<f32>() * scale).collect();
    Ok((mono, data.sample_rate()))
}

/// Writes mono or stereo 16-bit PCM.
pub fn write_wav(path: &Path, channels: &[&[f32]], sample_rate: f64) -> std::io::Result<()> {
    let frames = channels.iter().map(|c| c.len()).min().unwrap_or(0);
    let count = channels.len() as u16;
    let mut file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let data_len = (frames * 2 * count as usize) as u32;
    let rate = sample_rate.round() as u32;
    file.write_all(b"RIFF")?;
    file.write_all(&(36 + data_len).to_le_bytes())?;
    file.write_all(b"WAVEfmt ")?;
    file.write_all(&16u32.to_le_bytes())?;
    file.write_all(&1u16.to_le_bytes())?; // PCM
    file.write_all(&count.to_le_bytes())?;
    file.write_all(&rate.to_le_bytes())?;
    file.write_all(&(rate * 2 * u32::from(count)).to_le_bytes())?;
    file.write_all(&(2 * count).to_le_bytes())?;
    file.write_all(&16u16.to_le_bytes())?;
    file.write_all(b"data")?;
    file.write_all(&data_len.to_le_bytes())?;
    for i in 0..frames {
        for c in channels {
            let v = (c[i].clamp(-1.0, 1.0) * 32767.0).round() as i16;
            file.write_all(&v.to_le_bytes())?;
        }
    }
    Ok(())
}
