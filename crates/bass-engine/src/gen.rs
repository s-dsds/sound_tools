//! The sub and the noise. Both write a mono block at the voices' rate, full scale.

use crate::wobble::Rng;
use dsp_kit::filter::{one_pole_coef, OnePole};
use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug, Default)]
pub struct Sub {
    phase: f64,
    hz: f32,
    harmonics: f32,
}

/// Correction of a jump of `size` 2 at phase 0, so it does not alias.
fn blep(phase: f32, step: f32) -> f32 {
    if phase < step {
        let t = phase / step;
        t + t - t * t - 1.0
    } else if phase > 1.0 - step {
        let t = (phase - 1.0) / step;
        t * t + t + t + 1.0
    } else {
        0.0
    }
}

impl Sub {
    pub fn start(&mut self, hz: f32, harmonics: f32) {
        *self = Self { phase: 0.0, hz, harmonics };
    }

    /// Glides to `hz` and `harmonics` over the block.
    pub fn render(&mut self, shape: usize, hz: f32, harmonics: f32, sample_rate: f32, out: &mut [f32]) {
        let n = out.len() as f32;
        let (d_hz, d_h) = ((hz - self.hz) / n, (harmonics - self.harmonics) / n);
        for y in out.iter_mut() {
            self.hz += d_hz;
            self.harmonics += d_h;
            let step = (self.hz / sample_rate).min(0.45);
            self.phase += f64::from(step);
            if self.phase >= 1.0 {
                self.phase -= 1.0;
            }
            let p = self.phase as f32;
            let base = match shape {
                0 if self.harmonics <= 0.0 => {
                    *y = (p * TAU).sin();
                    continue;
                }
                0 => (p * TAU).sin(),
                // Starts at 0 going up, like the sine. The square and saw are a little quieter:
                // their harmonics add to the loudness.
                1 => 4.0 * ((p + 0.75).fract() - 0.5).abs() - 1.0,
                2 => 0.7 * ((if p < 0.5 { 1.0 } else { -1.0 }) + blep(p, step) - blep((p + 0.5).fract(), step)),
                _ => {
                    let q = (p + 0.5).fract();
                    0.8 * (2.0 * q - 1.0 - blep(q, step))
                }
            };
            // The next harmonics, falling off: added rather than distorted, so the bottom stays
            // exactly as solid and nothing aliases.
            let (s, c) = (p * TAU).sin_cos();
            let s2 = 2.0 * s * c;
            let s3 = 2.0 * c * s2 - s;
            let s4 = 2.0 * c * s3 - s2;
            let s5 = 2.0 * c * s4 - s3;
            let h = self.harmonics;
            *y = (base + h * (0.5 * s2 + 0.4 * s3 + 0.25 * s4 + 0.18 * s5)) / (1.0 + 0.35 * h);
        }
        self.hz = hz;
        self.harmonics = harmonics;
    }
}

/// Six squares that share no harmonics: the metal of drum machine cymbals.
const METAL: [f32; 6] = [1.0, 1.342, 1.2312, 1.6532, 1.9523, 2.1523];

#[derive(Clone, Debug)]
pub struct Noise {
    rng: Rng,
    /// Loudness per band must not depend on how many samples a second there are.
    density: f32,
    pink: [(OnePole, f32, f32); 5],
    burst: f32,
    burst_fall: f32,
    held: f32,
    clock: f32,
    metal: [f32; 6],
    color: [OnePole; 2],
    sample_rate: f32,
}

impl Noise {
    pub fn new(sample_rate: f64) -> Self {
        let pink = std::array::from_fn(|i| {
            let hz = 25.0 * 5f64.powi(i as i32);
            (OnePole::default(), one_pole_coef(hz, sample_rate), (3000.0 / hz).sqrt() as f32)
        });
        Self {
            rng: Rng::new(1),
            density: (sample_rate / 96_000.0).sqrt() as f32,
            pink,
            burst: 0.0,
            burst_fall: (-1.0 / (0.0004 * sample_rate)).exp() as f32,
            held: 0.0,
            clock: 0.0,
            metal: [0.0; 6],
            color: [OnePole::default(); 2],
            sample_rate: sample_rate as f32,
        }
    }

    /// The same noise for every note: hits stay identical, as everything else in a note does.
    pub fn start(&mut self) {
        self.rng = Rng::new(0x5EED);
        for p in &mut self.pink {
            p.0.reset();
        }
        self.color = [OnePole::default(); 2];
        self.metal = [0.0; 6];
        (self.burst, self.held, self.clock) = (0.0, 0.0, 0.0);
    }

    /// `hz` is the note's pitch, which the digital and metal kinds follow.
    pub fn render(&mut self, kind: usize, color: f32, hz: f32, out: &mut [f32]) {
        let rate = self.sample_rate;
        match kind {
            0 => out.iter_mut().for_each(|y| *y = 0.6 * self.density * self.rng.bipolar()),
            1 => {
                for y in out.iter_mut() {
                    let x = self.rng.bipolar() * self.density;
                    *y = self.pink.iter_mut().map(|(f, coef, gain)| f.low(*coef, x) * *gain).sum::<f32>() * 0.45;
                }
            }
            2 => {
                // About 90 crackles a second, each its own loudness and side.
                let chance = (90.0 / rate * 4_294_967_296.0) as u32;
                for y in out.iter_mut() {
                    if self.rng.next() < chance {
                        let x = self.rng.bipolar();
                        self.burst = x * x.abs() * 2.5;
                    }
                    self.burst *= self.burst_fall;
                    *y = self.burst;
                }
            }
            3 => {
                let step = (hz * 96.0 / rate).min(1.0);
                for y in out.iter_mut() {
                    self.clock += step;
                    if self.clock >= 1.0 {
                        self.clock -= 1.0;
                        self.held = (self.rng.bipolar() * 4.0).round() * 0.25;
                    }
                    *y = 0.6 * self.held;
                }
            }
            _ => {
                // Eight times the note: from the low mids of a bass note up.
                let steps = METAL.map(|m| (hz * 8.0 * m / rate).min(0.45));
                for y in out.iter_mut() {
                    let mut sum = 0.0;
                    for (p, step) in self.metal.iter_mut().zip(steps) {
                        *p += step;
                        if *p >= 1.0 {
                            *p -= 1.0;
                        }
                        sum += if *p < 0.5 { 1.0 } else { -1.0 } + blep(*p, step) - blep((*p + 0.5).fract(), step);
                    }
                    *y = sum * 0.17;
                }
            }
        }
        if color < 0.0 {
            // 20 kHz down to 200 Hz, and louder on the way as less is left.
            let coef = one_pole_coef(20_000.0 * 0.01f64.powf(f64::from(-color)), f64::from(rate));
            let gain = 1.0 - 2.0 * color;
            for y in out.iter_mut() {
                let x = self.color[0].low(coef, *y);
                *y = gain * self.color[1].low(coef, x);
            }
        } else if color > 0.0 {
            let coef = one_pole_coef(20.0 * 400f64.powf(f64::from(color)), f64::from(rate));
            for y in out.iter_mut() {
                *y = self.color[0].high(coef, *y);
            }
        }
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|x| x * x).sum::<f32>() / x.len() as f32).sqrt()
    }

    fn noise(kind: usize, color: f32, rate: f64) -> Vec<f32> {
        let mut n = Noise::new(rate);
        n.start();
        let mut out = vec![0.0; 2 * rate as usize];
        out.chunks_mut(64).for_each(|b| n.render(kind, color, 65.4, b));
        out
    }

    #[test]
    fn every_noise_is_about_as_loud_as_the_others() {
        for kind in [0, 1, 3, 4] {
            for color in [-0.5, 0.0, 0.5] {
                let db = 20.0 * rms(&noise(kind, color, 96_000.0)).log10();
                assert!((-20.0..-3.0).contains(&db), "kind {kind}, color {color}: {db}");
            }
        }
        // Crackles are few: their peaks count.
        let top = noise(2, 0.0, 96_000.0).iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!((0.7..2.6).contains(&top), "{top}");
    }

    #[test]
    fn noise_is_as_loud_at_every_sample_rate() {
        for kind in 0..5 {
            // What can be heard of it, up to 10 kHz.
            let loud = |rate: f64| {
                let coef = one_pole_coef(10_000.0, rate);
                let mut low = [OnePole::default(); 3];
                let x: Vec<f32> = noise(kind, 0.0, rate).iter().map(|&x| low.iter_mut().fold(x, |x, f| f.low(coef, x))).collect();
                20.0 * rms(&x).log10()
            };
            let (a, b) = (loud(88_200.0), loud(192_000.0));
            assert!((a - b).abs() < 2.0, "kind {kind}: {a} and {b} dB");
        }
    }

    #[test]
    fn the_sub_starts_at_zero_keeps_its_pitch_and_never_overshoots_much() {
        for shape in 0..4 {
            for harmonics in [0.0, 1.0] {
                let mut s = Sub::default();
                s.start(50.0, harmonics);
                let mut out = vec![0.0; 96_000];
                out.chunks_mut(64).for_each(|b| s.render(shape, 50.0, harmonics, 96_000.0, b));
                let top = out.iter().fold(0.0f32, |m, x| m.max(x.abs()));
                assert!((0.6..1.45).contains(&top), "shape {shape}, harmonics {harmonics}: {top}");
                let mean = out.iter().sum::<f32>() / out.len() as f32;
                assert!(mean.abs() < 0.01, "shape {shape}: no offset ({mean})");
                if shape < 2 {
                    assert!(out[0].abs() < 0.03, "shape {shape}: {}", out[0]);
                }
                let far = out[1920 * 40 - 1..].iter().zip(&out[1920 - 1..]).fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
                assert!(far < 0.05 || shape >= 2, "shape {shape}: in step after 40 cycles, {far}");
            }
        }
    }
}
