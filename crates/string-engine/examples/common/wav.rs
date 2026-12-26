//! Sound files in and out.
#![allow(dead_code)]

use std::path::Path;

pub type Sound = [Vec<f32>; 2];

/// Reads 16, 24 or 32 bits or float; one side goes to both. The sample rate too.
pub fn read(path: &Path) -> Result<(Sound, f64), String> {
    let f = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let bytes = |at: usize, n: usize| f.get(at..at + n).ok_or_else(|| format!("{}: it ends too early", path.display()));
    let small = |at: usize| bytes(at, 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let large = |at: usize| bytes(at, 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    if bytes(0, 4)? != b"RIFF" || bytes(8, 4)? != b"WAVE" {
        return Err(format!("{}: no WAV", path.display()));
    }
    let (mut at, mut format) = (12, None);
    loop {
        let (id, len, body) = (bytes(at, 4)?, large(at + 4)? as usize, at + 8);
        if id == b"fmt " {
            // The long form of the header has the true kind of numbers further in.
            let kind = if small(body)? == 0xFFFE { small(body + 24)? } else { small(body)? };
            format = Some((kind, usize::from(small(body + 2)?), large(body + 4)?, usize::from(small(body + 14)?)));
        } else if id == b"data" {
            let (kind, channels, rate, bits) = format.ok_or("a WAV without a header")?;
            let one: fn(&[u8]) -> f32 = match (kind, bits) {
                (3, 32) => |b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
                (1, 16) => |b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32_768.0,
                (1, 24) => |b| (i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) as f32 / 8_388_608.0,
                (1, 32) => |b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32 / 2_147_483_648.0,
                _ => return Err(format!("a kind of WAV nobody taught me: {kind}, {bits} bits")),
            };
            if channels == 0 {
                return Err("a WAV without channels".into());
            }
            let (wide, data) = (bits / 8, &f[body..(body + len).min(f.len())]);
            let side = |c: usize| {
                let at = c.min(channels - 1) * wide;
                data.chunks_exact(channels * wide).map(|v| one(&v[at..at + wide])).collect()
            };
            return Ok(([side(0), side(1)], f64::from(rate)));
        }
        at = body + len + len % 2;
    }
}

/// 32 bits float.
pub fn write(path: &Path, [l, r]: &Sound, sample_rate: f64) -> Result<(), String> {
    let (rate, size) = (sample_rate as u32, (l.len() * 8) as u32);
    let mut f = Vec::with_capacity(size as usize + 44);
    f.extend(b"RIFF");
    f.extend((36 + size).to_le_bytes());
    f.extend(b"WAVEfmt ");
    f.extend(16u32.to_le_bytes());
    f.extend([3u16, 2].iter().flat_map(|v| v.to_le_bytes()));
    f.extend([rate, rate * 8].iter().flat_map(|v| v.to_le_bytes()));
    f.extend([8u16, 32].iter().flat_map(|v| v.to_le_bytes()));
    f.extend(b"data");
    f.extend(size.to_le_bytes());
    l.iter().zip(r).for_each(|(l, r)| f.extend([l, r].iter().flat_map(|v| v.to_le_bytes())));
    std::fs::write(path, f).map_err(|e| format!("{}: {e}", path.display()))
}
