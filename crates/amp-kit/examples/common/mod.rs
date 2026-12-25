//! Test signals, chains and files for the examples.
#![allow(dead_code)]

use std::f64::consts::TAU;

pub struct Rng(pub u64);
impl Rng {
    pub fn unit(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 12) as f64 / (1u64 << 52) as f64
    }
    pub fn noise(&mut self) -> f64 {
        2.0 * self.unit() - 1.0
    }
}

/// Adds a plucked string: partials that fade, the high ones first. `bright` 0..1.
pub fn pluck(x: &mut [f32], at: f64, hz: f64, level: f64, length: f64, bright: f64, sr: f64) {
    let first = (at * sr) as usize;
    let place = 0.18;
    for h in 1..=60 {
        let n = h as f64;
        let f = hz * n * (1.0 + 6e-5 * n * n).sqrt();
        if f > 0.42 * sr || f > 14_000.0 {
            break;
        }
        let amp = level * (std::f64::consts::PI * n * place).sin() / n.powf(1.7 - 0.9 * bright);
        let fade = 1.0 / (0.9 / (1.0 + (f / 1800.0).powi(2)) + 0.05);
        for (i, v) in x.iter_mut().skip(first).take(((length + 0.05) * sr) as usize).enumerate() {
            let t = i as f64 / sr;
            let choke = if t > length { (-(t - length) / 0.006).exp() } else { 1.0 };
            let attack = (t / 0.0015).min(1.0);
            *v += (amp * attack * choke * (-t * fade).exp() * (TAU * f * t).sin()) as f32;
        }
    }
}

/// A stroke over muted strings: a short burst of noise with a little of the strings' thunk.
pub fn scratch(x: &mut [f32], at: f64, level: f64, up: bool, rng: &mut Rng, sr: f64) {
    let first = (at * sr) as usize;
    let mut low = 0.0;
    let tint = if up { 0.55 } else { 0.35 } * 48_000.0 / sr;
    for (i, v) in x.iter_mut().skip(first).take((0.09 * sr) as usize).enumerate() {
        let t = i as f64 / sr;
        let env = (t / 0.004).min(1.0) * (-t / 0.018).exp();
        low += (rng.noise() - low) * tint;
        let thunk = 0.35 * (TAU * 210.0 * t).sin() * (-t / 0.008).exp();
        *v += (level * (env * low * 1.6 + thunk)) as f32;
    }
}

pub fn chord(x: &mut [f32], at: f64, notes: &[f64], level: f64, length: f64, strum: f64, up: bool, sr: f64) {
    let n = notes.len();
    for i in 0..n {
        let string = if up { n - 1 - i } else { i };
        pluck(x, at + strum * i as f64 / n as f64, notes[string], level / (n as f64).sqrt(), length, 0.75, sr);
    }
}

pub fn sine(hz: f64, level: f64, frames: usize, sr: f64) -> Vec<f32> {
    (0..frames).map(|i| ((TAU * hz * i as f64 / sr).sin() * level) as f32).collect()
}

pub fn midi(key: f64) -> f64 {
    440.0 * ((key - 69.0) / 12.0).exp2()
}

pub fn rms(x: &[f32]) -> f64 {
    (x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt()
}

pub fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, v| m.max(v.abs()))
}

pub fn db(x: f64) -> f64 {
    20.0 * x.max(1e-12).log10()
}

/// Amplitude and phase of the part of `x` at `hz`, through a Hann window.
pub fn tone(x: &[f32], hz: f64, sr: f64) -> (f64, f64) {
    let n = x.len() as f64;
    let (mut re, mut im) = (0.0, 0.0);
    for (i, v) in x.iter().enumerate() {
        let w = 0.5 - 0.5 * (TAU * i as f64 / n).cos();
        let (s, c) = (TAU * hz * i as f64 / sr).sin_cos();
        re += w * f64::from(*v) * c;
        im += w * f64::from(*v) * s;
    }
    (4.0 * (re * re + im * im).sqrt() / n, re.atan2(im))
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
