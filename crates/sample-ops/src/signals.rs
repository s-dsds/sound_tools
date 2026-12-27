//! Signals the tests are made of.

use crate::Sound;
use std::f64::consts::TAU;

pub const SR: f64 = 44_100.0;

/// Even noise in -1..1, the same every time.
pub struct Noise(pub u64);

impl Noise {
    pub fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f64 / (1u64 << 23) as f64 - 1.0
    }
}

pub fn sine(hz: f64, level: f64, frames: usize) -> Vec<f32> {
    (0..frames).map(|i| (level * (TAU * hz * i as f64 / SR).sin()) as f32).collect()
}

/// Something like music: a chord of tones with overtones that swell, over noise that is duller than white.
pub fn music(seed: u64, frames: usize) -> Vec<f32> {
    let mut noise = Noise(seed);
    let mut low = 0.0;
    (0..frames)
        .map(|i| {
            let t = i as f64 / SR;
            let mut v = 0.0;
            for (k, hz) in [110.0, 164.8, 277.2, 440.0].into_iter().enumerate() {
                for h in 1..=5 {
                    let swell = 0.6 + 0.4 * (TAU * (0.7 + k as f64 * 0.31) * t + h as f64).sin();
                    v += 0.07 / h as f64 * swell * (TAU * hz * h as f64 * t + k as f64).sin();
                }
            }
            low += 0.3 * (noise.next() - low);
            (v + 0.01 * low) as f32
        })
        .collect()
}

pub fn mono(x: Vec<f32>) -> Sound {
    Sound::new(vec![x], SR)
}

/// Level and phase of `x` at one frequency, by a windowed transform: (amplitude, phase).
pub fn tone_at(x: &[f32], hz: f64, rate: f64) -> (f64, f64) {
    let n = x.len() as f64;
    let (mut re, mut im, mut sum) = (0.0, 0.0, 0.0);
    for (i, v) in x.iter().enumerate() {
        // Blackman-Harris: what lies elsewhere is more than 90 dB down.
        let p = TAU * i as f64 / n;
        let w = 0.35875 - 0.48829 * p.cos() + 0.14128 * (2.0 * p).cos() - 0.01168 * (3.0 * p).cos();
        let a = TAU * hz * i as f64 / rate;
        re += w * f64::from(*v) * a.cos();
        im -= w * f64::from(*v) * a.sin();
        sum += w;
    }
    (2.0 * re.hypot(im) / sum, im.atan2(re))
}

/// The frequency of a tone near `hz`, from how far its phase has turned from one half to the other
/// (each half is measured from its own start).
pub fn pitch_near(x: &[f32], hz: f64, rate: f64) -> f64 {
    let half = x.len() / 2;
    let (_, a) = tone_at(&x[..half], hz, rate);
    let (_, b) = tone_at(&x[half..2 * half], hz, rate);
    let mut ahead = (b - a - TAU * hz * half as f64 / rate).rem_euclid(TAU);
    if ahead > TAU / 2.0 {
        ahead -= TAU;
    }
    hz + ahead / TAU * rate / half as f64
}

pub fn rms(x: &[f32]) -> f64 {
    (x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt()
}

/// The largest difference between two signals of one length.
pub fn off_by(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len());
    a.iter().zip(b).fold(0.0, |m, (a, b)| m.max((a - b).abs()))
}
