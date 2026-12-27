//! Sounds made here, for instruments that need no file.
//!
//! The waves are one cycle long and hold every harmonic up to half their rate, so they stay bright
//! when played low; the reader's filter takes off what would alias when they are played high.

use crate::instrument::Loop;
use sample_kit::SampleData;
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

/// Frames of one cycle of a wave.
const CYCLE: usize = 1024;
/// Key of the waves, C-3, and its pitch.
const WAVE_ROOT: u8 = 36;
const WAVE_HZ: f64 = 65.406_391_325_149_66;
/// Rate of the sounds that are no single cycle.
const RATE: f64 = 48_000.0;

/// A built-in sound.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Wave {
    #[default]
    Sine,
    Triangle,
    Saw,
    Square,
    /// White noise, without end: an envelope makes it a burst.
    Noise,
    /// A drum: a sine falling to C-3 in a few milliseconds, then dying away.
    Kick,
    /// A tick of half a millisecond.
    Click,
}

impl Wave {
    pub const ALL: [Self; 7] = [Self::Sine, Self::Triangle, Self::Saw, Self::Square, Self::Noise, Self::Kick, Self::Click];

    pub fn name(self) -> &'static str {
        match self {
            Self::Sine => "Sine",
            Self::Triangle => "Triangle",
            Self::Saw => "Saw",
            Self::Square => "Square",
            Self::Noise => "Noise",
            Self::Kick => "Kick",
            Self::Click => "Click",
        }
    }

    /// The key that plays it as it is.
    pub fn root(self) -> u8 {
        match self {
            Self::Noise | Self::Click => 60,
            _ => WAVE_ROOT,
        }
    }

    /// The loop it needs to last: all of it, for what has no end.
    pub fn loops(self) -> Loop {
        match self {
            Self::Kick | Self::Click => Loop::default(),
            Self::Noise => Loop::forward(0, NOISE as u32),
            _ => Loop::forward(0, CYCLE as u32),
        }
    }

    /// Makes the sound. Not for the audio thread.
    pub fn make(self) -> SampleData {
        let cycle = |harmonic: fn(usize) -> f64| {
            let mut out = vec![0.0f64; CYCLE];
            for h in 1..CYCLE / 2 {
                let level = harmonic(h);
                if level != 0.0 {
                    out.iter_mut().enumerate().for_each(|(i, v)| *v += level * (TAU * ((h * i) % CYCLE) as f64 / CYCLE as f64).sin());
                }
            }
            let peak = out.iter().fold(0.0f64, |m, v| m.max(v.abs()));
            SampleData::new(vec![out.iter().map(|v| (v / peak) as f32).collect()], WAVE_HZ * CYCLE as f64)
        };
        match self {
            Self::Sine => cycle(|h| if h == 1 { 1.0 } else { 0.0 }),
            Self::Triangle => cycle(|h| if h % 2 == 1 { [1.0, -1.0][h / 2 % 2] / (h * h) as f64 } else { 0.0 }),
            Self::Saw => cycle(|h| rounded(h) / h as f64),
            Self::Square => cycle(|h| if h % 2 == 1 { rounded(h) / h as f64 } else { 0.0 }),
            Self::Noise => {
                let mut seed = 0x9e37_79b9_7f4a_7c15u64;
                SampleData::new(vec![(0..NOISE).map(|_| 0.7 * random(&mut seed)).collect()], RATE)
            }
            Self::Kick => SampleData::new(vec![kick()], RATE),
            Self::Click => {
                // One smooth swing up and down: a tick without a pitch.
                let n = (0.0005 * RATE) as usize;
                SampleData::new(vec![(0..n).map(|i| {
                    let t = (i as f64 + 0.5) / n as f64;
                    ((TAU * t).sin() * (0.5 * TAU * t).sin()) as f32 * 1.3
                }).collect()], RATE)
            }
        }
    }
}

/// Frames of noise before it repeats: too long to hear it do so.
const NOISE: usize = 1 << 17;

/// Lowers the harmonics towards the top, so the edges of a wave do not ring.
fn rounded(h: usize) -> f64 {
    let x = std::f64::consts::PI * h as f64 / (CYCLE / 2) as f64;
    x.sin() / x
}

/// The next number of a series that looks random, -1 to 1.
fn random(seed: &mut u64) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    ((*seed >> 40) as f64 / f64::from(1u32 << 23) - 1.0) as f32
}

/// A drum with a hard beater: the pitch falls from a few hundred hertz in two stages, the quick one
/// being the knock, over a body that dies away in half a second.
fn kick() -> Vec<f32> {
    let n = (0.75 * RATE) as usize;
    let (mut phase, mut out) = (0.0f64, Vec::with_capacity(n));
    for i in 0..n {
        let t = i as f64 / RATE;
        let hz = WAVE_HZ * (1.0 + 5.0 * (-t / 0.004).exp() + 1.6 * (-t / 0.03).exp());
        let body = (TAU * phase).sin() * (-t / 0.17).exp();
        let rise = (t / 0.0008).min(1.0);
        let end = ((n - i) as f64 / (0.05 * RATE)).min(1.0);
        out.push((0.95 * rise * body * end) as f32);
        phase += hz / RATE;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_is_heard_and_stays_below_full_scale() {
        for wave in Wave::ALL {
            let data = wave.make();
            let peak = data.channels()[0].iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!((0.5..=1.0).contains(&peak), "{}: {peak}", wave.name());
            let mean = data.channels()[0].iter().sum::<f32>() / data.frames() as f32;
            assert!(mean.abs() < 0.02, "{}: {mean}", wave.name());
        }
    }

    #[test]
    fn a_wave_is_one_cycle_of_its_root_key_and_its_loop_is_all_of_it() {
        for wave in [Wave::Sine, Wave::Triangle, Wave::Saw, Wave::Square] {
            let data = wave.make();
            let hz = data.sample_rate() / data.frames() as f64;
            let key = f64::from(wave.root());
            assert!((hz - 440.0 * ((key - 69.0) / 12.0).exp2()).abs() < 1e-6, "{hz}");
            assert_eq!(wave.loops().end, Some(data.frames() as u32));
        }
        assert_eq!(Wave::Noise.loops().end, Some(Wave::Noise.make().frames() as u32));
    }

    #[test]
    fn the_kick_begins_and_ends_at_rest() {
        let data = Wave::Kick.make();
        let samples = &data.channels()[0];
        assert!(samples[0].abs() < 1e-6 && samples[samples.len() - 1].abs() < 1e-3);
        let early = samples[..4800].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let late = samples[24_000..28_800].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(early > 8.0 * late && late > 0.0, "{early} {late}");
    }
}
