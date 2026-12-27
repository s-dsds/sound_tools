//! Sounds and measurements shared by the tests.
#![allow(dead_code)]

use grit_engine::filter::{Coefs, Lowpass, Slope};
use grit_engine::spectrum::Spectrum;
use grit_engine::{Engine, Settings};
use std::f64::consts::TAU;

pub const SR: f64 = 48_000.0;

pub fn sine(hz: f64, height: f64, frames: usize) -> Vec<f32> {
    (0..frames).map(|n| (height * (TAU * hz * n as f64 / SR).sin()) as f32).collect()
}

/// Something that never repeats: gliding tones with a beat on them, another in each channel.
pub fn music(frames: usize) -> [Vec<f32>; 2] {
    let channel = |a: f64, b: f64| {
        (0..frames)
            .map(|n| {
                let t = n as f64 / SR;
                let beat = (-(t * 4.0).fract() * 5.0).exp();
                (0.35 * (TAU * a * t).sin() + 0.4 * beat * (TAU * b * t + 2.0 * (TAU * 3.3 * t).sin()).sin()) as f32
            })
            .collect()
    };
    [channel(220.7, 1337.1), channel(331.9, 911.3)]
}

/// Plays `input` through a new engine in blocks of these sizes, over and over.
pub fn through(settings: Settings, input: &[Vec<f32>; 2], blocks: &[usize]) -> [Vec<f32>; 2] {
    let mut engine = Engine::new(SR);
    engine.settings = settings;
    let [mut l, mut r] = input.clone();
    let (mut at, mut sizes) = (0, blocks.iter().cycle());
    while at < l.len() {
        let end = (at + sizes.next().unwrap()).min(l.len());
        engine.process(&mut l[at..end], &mut r[at..end], 120.0);
        at = end;
    }
    [l, r]
}

/// A sine through a new engine, once it has settled: `frames` frames of the left channel.
pub fn sine_through(settings: Settings, hz: f64, height: f64, frames: usize) -> Vec<f32> {
    let tone = sine(hz, height, frames + 12_000);
    let [out, _] = through(settings, &[tone.clone(), tone], &[512]);
    out[12_000..].to_vec()
}

/// Heights by frequency.
pub struct Heights {
    heights: Vec<f32>,
    bin: f64,
}

impl Heights {
    pub fn of(sound: &[f32]) -> Self {
        let mut spectrum = Spectrum::new(sound.len());
        Self { heights: spectrum.of(sound), bin: SR / spectrum.frames() as f64 }
    }

    /// The height of a tone at `hz`, in dB, wherever it lies between two bins: from the sum of its bins,
    /// which the window spreads over 2.0044 of them.
    pub fn at(&self, hz: f64) -> f64 {
        let middle = (hz / self.bin).round() as usize;
        let near = &self.heights[middle.saturating_sub(5)..(middle + 6).min(self.heights.len())];
        db((near.iter().map(|h| h * h).sum::<f32>() / 2.0044).sqrt())
    }

    /// The highest at least 8 bins away from all of these and below `top` Hz: place and dB.
    pub fn besides(&self, known: &[f64], top: f64) -> (f64, f64) {
        let mut found = (0.0, -300.0);
        for (i, height) in self.heights.iter().enumerate() {
            let hz = i as f64 * self.bin;
            if hz < top && db(*height) > found.1 && known.iter().all(|k| (k - hz).abs() > 8.0 * self.bin) {
                found = (hz, db(*height));
            }
        }
        found
    }

    /// Frequency of the highest.
    pub fn highest(&self) -> f64 {
        let i = (0..self.heights.len()).max_by(|a, b| self.heights[*a].total_cmp(&self.heights[*b])).unwrap();
        i as f64 * self.bin
    }
}

pub fn db(height: f32) -> f64 {
    20.0 * f64::from(height).max(1e-15).log10()
}

pub fn rms(sound: &[f32]) -> f64 {
    (sound.iter().map(|x| f64::from(*x) * f64::from(*x)).sum::<f64>() / sound.len() as f64).sqrt()
}

/// The middle one of the times between two upward crossings of zero, as a frequency: what the pitch is
/// between the jumps.
pub fn pitch(sound: &[f32]) -> f64 {
    // Without the steps, which would pull the crossings to their edges. For tones under 1 kHz.
    let (coefs, mut filter) = (Coefs::new(Slope::Db36, 1_200.0, SR), Lowpass::default());
    let sound: Vec<f32> = sound.iter().map(|x| filter.tick(&coefs, [*x, 0.0])[0]).collect();
    let mut last = None;
    let mut periods = Vec::new();
    for (n, pair) in sound.windows(2).enumerate() {
        if pair[0] < 0.0 && pair[1] >= 0.0 {
            let at = n as f64 + f64::from(pair[0] / (pair[0] - pair[1]));
            if let Some(last) = last.replace(at) {
                periods.push(at - last);
            }
        }
    }
    periods.sort_by(f64::total_cmp);
    // The mean of the middle half, as single ones are only as exact as the machine's steps.
    let middle = &periods[periods.len() / 4..periods.len() * 3 / 4];
    SR * middle.len() as f64 / middle.iter().sum::<f64>()
}

pub fn cents(a: f64, b: f64) -> f64 {
    1200.0 * (a / b).log2()
}
