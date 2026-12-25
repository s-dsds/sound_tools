//! Test signals and files for the examples.
#![allow(dead_code)]

/// A band-limited saw (summed sines), peak about `level`.
pub fn saw(hz: f64, level: f32, sr: f64, frames: usize) -> Vec<f32> {
    let table: Vec<f64> = (0..8192)
        .map(|i| {
            let p = i as f64 / 8192.0 * std::f64::consts::TAU;
            let top = (20_000.0f64.min(0.45 * sr) / hz) as usize;
            (1..=top).map(|h| (p * h as f64).sin() / h as f64).sum::<f64>() * 2.0 / std::f64::consts::PI
        })
        .collect();
    (0..frames)
        .map(|i| {
            let p = (i as f64 * hz / sr).fract() * 8192.0;
            let (a, b) = (table[p as usize], table[(p as usize + 1) % 8192]);
            (a + (b - a) * p.fract()) as f32 * level
        })
        .collect()
}

pub fn rms(x: &[f32]) -> f64 {
    (x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt()
}

pub fn db(x: f64) -> f64 {
    20.0 * x.max(1e-12).log10()
}

/// Writes a stereo float WAV.
pub fn write_wav(path: &std::path::Path, l: &[f32], r: &[f32], sr: f64) {
    let bytes = (l.len() * 8) as u32;
    let rate = sr as u32;
    let mut f = Vec::with_capacity(bytes as usize + 44);
    f.extend(b"RIFF");
    f.extend((36 + bytes).to_le_bytes());
    f.extend(b"WAVEfmt ");
    f.extend(16u32.to_le_bytes());
    f.extend(3u16.to_le_bytes());
    f.extend(2u16.to_le_bytes());
    f.extend(rate.to_le_bytes());
    f.extend((rate * 8).to_le_bytes());
    f.extend(8u16.to_le_bytes());
    f.extend(32u16.to_le_bytes());
    f.extend(b"data");
    f.extend(bytes.to_le_bytes());
    for (l, r) in l.iter().zip(r) {
        f.extend(l.to_le_bytes());
        f.extend(r.to_le_bytes());
    }
    std::fs::write(path, f).expect("write the wav");
}
