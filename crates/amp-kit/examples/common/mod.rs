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

/// Reads a WAV of 16, 24 or 32 bit or float, mono or stereo: both sides and the sample rate.
pub fn read_wav(path: &std::path::Path) -> ([Vec<f32>; 2], f64) {
    let f = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let u16_at = |i: usize| u16::from_le_bytes([f[i], f[i + 1]]);
    let u32_at = |i: usize| u32::from_le_bytes([f[i], f[i + 1], f[i + 2], f[i + 3]]);
    let (mut at, mut format) = (12, (1, 2, 48_000, 16));
    loop {
        let (id, len) = (&f[at..at + 4], u32_at(at + 4) as usize);
        let body = at + 8;
        if id == b"fmt " {
            // The long form of the header has the true kind of numbers further in.
            let kind = if u16_at(body) == 0xFFFE { u16_at(body + 24) } else { u16_at(body) };
            format = (kind, usize::from(u16_at(body + 2)), u32_at(body + 4), usize::from(u16_at(body + 14)));
        } else if id == b"data" {
            let (kind, channels, rate, bits) = format;
            let one = |b: &[u8]| match (kind, bits) {
                (3, 32) => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
                (_, 16) => f32::from(i16::from_le_bytes([b[0], b[1]])) / 32_768.0,
                (_, 24) => (i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) as f32 / 8_388_608.0,
                (_, 32) => i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32 / 2_147_483_648.0,
                _ => panic!("a kind of WAV nobody taught me: {format:?}"),
            };
            let data = &f[body..(body + len).min(f.len())];
            let side = |c: usize| data.chunks_exact(channels * bits / 8).map(|v| one(&v[c.min(channels - 1) * bits / 8..])).collect();
            return ([side(0), side(1)], f64::from(rate));
        }
        at = body + len + len % 2;
    }
}
