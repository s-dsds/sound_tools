//! Signals and measurements shared by the tests.
#![allow(dead_code)]

use bass_fx::*;
use std::f64::consts::TAU;

/// A small deterministic random source.
pub struct Rng(pub u64);
impl Rng {
    pub fn unit(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }
}

pub fn sine(hz: f64, level: f32, sr: f64, frames: usize) -> Vec<f32> {
    (0..frames).map(|i| ((TAU * hz * i as f64 / sr).sin()) as f32 * level).collect()
}

/// A saw of summed sines up to 16 kHz, peak about `level`.
pub fn saw(hz: f64, level: f32, sr: f64, frames: usize) -> Vec<f32> {
    let table: Vec<f64> = (0..4096)
        .map(|i| {
            let p = i as f64 / 4096.0 * TAU;
            (1..=(16_000.0 / hz) as usize).map(|h| (p * h as f64).sin() / h as f64).sum::<f64>() * 0.63
        })
        .collect();
    (0..frames)
        .map(|i| {
            let p = (i as f64 * hz / sr).fract() * 4096.0;
            let (a, b) = (table[p as usize], table[(p as usize + 1) % 4096]);
            ((a + (b - a) * p.fract()) as f32) * level
        })
        .collect()
}

pub fn rms(x: &[f32]) -> f64 {
    (x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt()
}
pub fn db(x: f64) -> f64 {
    20.0 * x.max(1e-15).log10()
}
pub fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, v| m.max(v.abs()))
}

/// Amplitude of the part of `x` at `hz`, through a Hann window.
pub fn tone(x: &[f32], hz: f64, sr: f64) -> f64 {
    let n = x.len() as f64;
    let (mut re, mut im) = (0.0, 0.0);
    for (i, v) in x.iter().enumerate() {
        let w = 0.5 - 0.5 * (TAU * i as f64 / n).cos();
        let (s, c) = (TAU * hz * i as f64 / sr).sin_cos();
        re += w * f64::from(*v) * c;
        im += w * f64::from(*v) * s;
    }
    4.0 * (re * re + im * im).sqrt() / n
}

macro_rules! each {
    ($unit:expr, $u:ident => $body:expr) => {
        match $unit {
            Unit::Filter($u, _) => $body,
            Unit::Dist($u, _) => $body,
            Unit::Phaser($u, _) => $body,
            Unit::Squash($u) => $body,
            Unit::Hyper($u) => $body,
            Unit::Shifter($u) => $body,
            Unit::Eq($u) => $body,
            Unit::Delay($u) => $body,
            Unit::Reverb($u) => $body,
            Unit::Output($u) => $body,
        }
    };
}

/// Every unit behind one face, with random settings.
pub enum Unit {
    Filter(Filter, FilterKind),
    Dist(Dist, DistKind),
    Squash(Squash),
    Hyper(Hyper),
    Phaser(Phaser, PhaserKind),
    Shifter(Shifter),
    Eq(Eq),
    Delay(Delay),
    Reverb(Reverb),
    Output(Output),
}

impl Unit {
    pub fn all(sr: f64) -> Vec<(String, Unit)> {
        let mut v = Vec::new();
        for &k in FilterKind::ALL {
            v.push((format!("filter {k:?}"), Unit::Filter(Filter::new(sr), k)));
        }
        for &k in DistKind::ALL {
            v.push((format!("dist {k:?}"), Unit::Dist(Dist::new(sr), k)));
        }
        for &k in PhaserKind::ALL {
            v.push((format!("phaser {k:?}"), Unit::Phaser(Phaser::new(sr), k)));
        }
        v.push(("squash".into(), Unit::Squash(Squash::new(sr))));
        v.push(("hyper".into(), Unit::Hyper(Hyper::new(sr))));
        v.push(("shifter".into(), Unit::Shifter(Shifter::new(sr))));
        v.push(("eq".into(), Unit::Eq(Eq::new(sr))));
        v.push(("delay".into(), Unit::Delay(Delay::new(sr))));
        v.push(("reverb".into(), Unit::Reverb(Reverb::new(sr))));
        v.push(("output".into(), Unit::Output(Output::new(sr))));
        v
    }

    /// Settings from `r`, a source of numbers in 0..=1.
    pub fn set(&mut self, mut r: impl FnMut() -> f32) {
        let mut log = |lo: f32, hi: f32| lo * (hi / lo).powf(r());
        match self {
            Unit::Filter(u, kind) => u.set(&FilterSettings {
                kind: *kind,
                cutoff: log(20.0, 20_000.0),
                reso: r(),
                drive: r(),
                morph: r(),
                mix: r(),
                level: r() * 48.0 - 24.0,
            }),
            Unit::Dist(u, kind) => {
                u.set(&DistSettings { kind: *kind, drive: r(), bias: r() * 2.0 - 1.0, tone: r() * 2.0 - 1.0, mix: r(), lowcut: 20.0 + 480.0 * r() })
            }
            Unit::Squash(u) => u.set(&SquashSettings {
                time: log(0.1, 10.0),
                depth: r(),
                up: r(),
                down: r(),
                low: r() * 48.0 - 24.0,
                mid: r() * 48.0 - 24.0,
                high: r() * 48.0 - 24.0,
            }),
            Unit::Hyper(u) => u.set(&HyperSettings { rate: log(0.05, 10.0), detune: r(), size: r(), mix: r() }),
            Unit::Phaser(u, kind) => u.set(&PhaserSettings {
                kind: *kind,
                rate: log(0.02, 20.0),
                center: log(40.0, 12_000.0),
                depth: r(),
                feedback: r() * 2.0 - 1.0,
                mix: r(),
            }),
            Unit::Shifter(u) => u.set(&ShifterSettings { shift: r() * 2000.0 - 1000.0, feedback: r(), mix: r() }),
            Unit::Eq(u) => u.set(&EqSettings {
                low_freq: log(30.0, 600.0),
                mid_freq: log(100.0, 10_000.0),
                mid_q: log(0.3, 12.0),
                high_freq: log(1000.0, 16_000.0),
                low: r() * 36.0 - 18.0,
                mid: r() * 36.0 - 18.0,
                high: r() * 36.0 - 18.0,
            }),
            Unit::Delay(u) => u.set(&DelaySettings {
                time: log(0.02, 2.0),
                feedback: r(),
                pingpong: r(),
                tone: r() * 2.0 - 1.0,
                duck: r(),
                mix: r(),
            }),
            Unit::Reverb(u) => u.set(&ReverbSettings {
                decay: log(0.1, 20.0),
                lowcut: log(20.0, 2000.0),
                size: r(),
                damp: r(),
                duck: r(),
                mix: r(),
            }),
            Unit::Output(u) => u.set(&OutputSettings { volume: r() * 72.0 - 60.0, width: r(), clip: r() }),
        }
    }
    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        each!(self, u => u.process(l, r))
    }
    pub fn reset(&mut self) {
        each!(self, u => u.reset())
    }
    pub fn idle(&self) -> bool {
        each!(self, u => u.idle())
    }
}

/// Frames of a spectrum. A note that turns an odd number of times in them has its partials on
/// lines of their own, and whatever folds back lies between.
pub const WINDOW: usize = 65_536;

/// A saw of all partials below 20 kHz that turns `turns` times in [`WINDOW`] frames.
pub fn exact_saw(turns: usize, level: f32, sr: f64, frames: usize) -> Vec<f32> {
    let sine: Vec<f64> = (0..WINDOW).map(|i| (TAU * i as f64 / WINDOW as f64).sin()).collect();
    let partials = (20_000.0 / sr * WINDOW as f64) as usize / turns;
    let period: Vec<f32> = (0..WINDOW)
        .map(|i| ((1..=partials).map(|h| sine[i * h * turns % WINDOW] / h as f64).sum::<f64>() * 0.55) as f32 * level)
        .collect();
    (0..frames).map(|i| period[i % WINDOW]).collect()
}

fn fft(x: &mut [(f64, f64)]) {
    let n = x.len();
    if n == 1 {
        return;
    }
    let (mut even, mut odd): (Vec<_>, Vec<_>) = x.chunks_exact(2).map(|p| (p[0], p[1])).unzip();
    fft(&mut even);
    fft(&mut odd);
    for k in 0..n / 2 {
        let (s, c) = (-TAU * k as f64 / n as f64).sin_cos();
        let (re, im) = (odd[k].0 * c - odd[k].1 * s, odd[k].0 * s + odd[k].1 * c);
        x[k] = (even[k].0 + re, even[k].1 + im);
        x[k + n / 2] = (even[k].0 - re, even[k].1 - im);
    }
}

/// Power at 20 Hz to 20 kHz on no partial of the note, against that of the partials, in dB. `x`
/// is [`WINDOW`] frames of a steady sound.
pub fn not_of_the_note(x: &[f32], turns: usize, sr: f64) -> f64 {
    let mut lines: Vec<(f64, f64)> = x[..WINDOW].iter().map(|v| (f64::from(*v), 0.0)).collect();
    fft(&mut lines);
    let line = |hz: f64| (hz / sr * WINDOW as f64) as usize;
    let (mut of, mut not) = (0.0, 0.0);
    for (k, (re, im)) in lines.iter().enumerate().take(line(20_000.0)).skip(line(20.0)) {
        *(if k % turns == 0 { &mut of } else { &mut not }) += re * re + im * im;
    }
    10.0 * (not.max(1e-30) / of).log10()
}
