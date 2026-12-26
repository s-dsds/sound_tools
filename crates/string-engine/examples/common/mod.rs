//! Files and measures for the examples.
#![allow(dead_code)]

use std::path::Path;
use std::process::Command;
use string_engine::kind::{Kind, STYLES};
use string_engine::RenderNote;

pub const SR: f64 = 48_000.0;

pub fn db(x: f64) -> f64 {
    20.0 * x.max(1e-7).log10()
}
pub fn peak(x: &[f32]) -> f64 {
    x.iter().fold(0.0, |m, v| f64::from(v.abs()).max(m))
}
pub fn rms(x: &[f32]) -> f64 {
    (x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt()
}
pub fn mono(x: &[Vec<f32>; 2]) -> Vec<f32> {
    x[0].iter().zip(&x[1]).map(|(l, r)| 0.5 * (l + r)).collect()
}
pub fn frame(seconds: f64) -> usize {
    (seconds * SR) as usize
}
pub fn part(x: &[f32], from: f64, to: f64) -> &[f32] {
    &x[frame(from).min(x.len())..frame(to).min(x.len())]
}

/// One key as people mean it: a note on a bass, a chord of three or four on a guitar.
pub fn keys(kind: Kind) -> &'static [u8] {
    match kind {
        Kind::Upright | Kind::Roots => &[33],
        // A minor and a dominant ninth on E without its root: what these guitars play all day.
        Kind::Offbeat => &[57, 60, 64],
        Kind::Wacka => &[56, 62, 66, 71],
        Kind::Dubwise => &[],
    }
}

pub fn notes(keys: &[u8], beat: f64, beats: f64, velocity: f32) -> Vec<RenderNote> {
    keys.iter().map(|k| RenderNote::new(beat, beats, *k, velocity)).collect()
}

pub fn style(kind: Kind, name: &str) -> f32 {
    kind.style_named(name).unwrap_or_else(|| panic!("{kind:?} has no style {name}")) as f32
}

pub fn style_keys(kind: Kind) -> impl Iterator<Item = (usize, &'static str, u8)> {
    (0..STYLES).map(move |i| (i, kind.styles()[i].key, kind.style_key() + i as u8))
}

/// Loudest 400 ms in LUFS, as ITU BS.1770 weights it (at 48 kHz).
pub fn loudness(x: &[Vec<f32>; 2]) -> f64 {
    let shelf = [1.535_124_86, -2.691_696_19, 1.198_392_81, -1.690_659_29, 0.732_480_77];
    let high = [1.0, -2.0, 1.0, -1.990_047_45, 0.990_072_25];
    let weigh = |x: &[f32]| -> Vec<f64> {
        let mut y: Vec<f64> = x.iter().map(|v| f64::from(*v)).collect();
        for c in [shelf, high] {
            let mut s = [0.0; 2];
            for v in &mut y {
                let out = c[0] * *v + s[0];
                s = [c[1] * *v - c[3] * out + s[1], c[2] * *v - c[4] * out];
                *v = out;
            }
        }
        y
    };
    let (l, r) = (weigh(&x[0]), weigh(&x[1]));
    let power: Vec<f64> = l.iter().zip(&r).map(|(l, r)| l * l + r * r).collect();
    let n = frame(0.4).min(power.len()).max(1);
    let best = (0..=power.len() - n).step_by(480).map(|i| power[i..i + n].iter().sum::<f64>() / n as f64).fold(0.0, f64::max);
    10.0 * best.max(1e-12).log10() - 0.691
}

/// Writes a stereo float WAV.
pub fn write_wav(path: &Path, [l, r]: &[Vec<f32>; 2]) {
    let bytes = (l.len() * 8) as u32;
    let mut f = Vec::with_capacity(bytes as usize + 44);
    f.extend(b"RIFF");
    f.extend((36 + bytes).to_le_bytes());
    f.extend(b"WAVEfmt ");
    f.extend(16u32.to_le_bytes());
    f.extend(3u16.to_le_bytes());
    f.extend(2u16.to_le_bytes());
    f.extend((SR as u32).to_le_bytes());
    f.extend((SR as u32 * 8).to_le_bytes());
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

/// A spectrogram up to `top` Hz next to the WAV. Without ffmpeg there is none, and that is fine.
pub fn picture(wav: &Path, top: u32) {
    let look = "showspectrumpic=s=1400x480:legend=0:scale=log:drange=80:win_func=hann";
    let mut ffmpeg = Command::new("ffmpeg");
    ffmpeg.args(["-loglevel", "error", "-y", "-i"]).arg(wav);
    ffmpeg.args(["-lavfi", &format!("aresample={},pan=mono|c0=c0,{look}", 2 * top)]).arg(wav.with_extension("png"));
    let _ = ffmpeg.status();
}
