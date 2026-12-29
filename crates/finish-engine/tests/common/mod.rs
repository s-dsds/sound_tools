//! What the tests share: signals, the effect run over them, and measurements that do not use its own code.
#![allow(dead_code)]

use finish_engine::{Finish, Settings};
use std::f64::consts::{PI, TAU};

pub const SR: f64 = 48_000.0;

pub type Stereo = [Vec<f32>; 2];

pub struct Rng(pub u64);

impl Rng {
    /// -1 to 1.
    pub fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as f64 / (1u64 << 30) as f64 - 1.0
    }
}

pub fn amp(db: f64) -> f64 {
    10f64.powf(db / 20.0)
}

pub fn db(a: f64) -> f64 {
    20.0 * a.max(1e-12).log10()
}

pub fn sine(freq: f64, level: f64, frames: usize) -> Vec<f32> {
    (0..frames).map(|i| (amp(level) * (TAU * freq * i as f64 / SR).sin()) as f32).collect()
}

pub fn same(x: Vec<f32>) -> Stereo {
    [x.clone(), x]
}

pub fn silence(frames: usize) -> Stereo {
    same(vec![0.0; frames])
}

/// Noise that falls by 3 dB per octave (Kellet's sum of one-poles), `rms` dB loud.
pub fn pink(frames: usize, rms: f64, seed: u64) -> Vec<f32> {
    let mut rng = Rng(seed);
    let mut b = [0.0; 3];
    let raw: Vec<f64> = (0..frames)
        .map(|_| {
            let w = rng.next();
            b[0] = 0.99765 * b[0] + w * 0.0990460;
            b[1] = 0.96300 * b[1] + w * 0.2965164;
            b[2] = 0.57000 * b[2] + w * 1.0526913;
            b.iter().sum::<f64>() + w * 0.1848
        })
        .collect();
    let g = amp(rms) / (raw.iter().map(|x| x * x).sum::<f64>() / frames as f64).sqrt();
    raw.iter().map(|x| (x * g) as f32).collect()
}

/// The effect with these settings over the whole of `x`, in blocks of `block` frames.
pub fn run_with(finish: &mut Finish, settings: &Settings, x: &Stereo, block: usize) -> Stereo {
    finish.set(settings);
    let mut out = x.clone();
    let [l, r] = &mut out;
    l.chunks_mut(block).zip(r.chunks_mut(block)).for_each(|(l, r)| finish.process(l, r));
    out
}

/// What comes out, moved back by the latency (so shorter than the input).
pub fn run(settings: &Settings, x: &Stereo) -> Stereo {
    let mut finish = Finish::new(SR);
    let late = finish.latency();
    run_with(&mut finish, settings, x, 480).map(|c| c[late..].to_vec())
}

/// Settings from pairs, over the defaults.
pub fn with(values: &[(usize, f32)]) -> Settings {
    values.iter().fold(Settings::default(), |s, &(i, v)| s.with(i, v))
}

/// Level of a tone at a whole number of hertz in exactly one second, through a Blackman window.
pub fn level_at(y: &[f32], freq: f64) -> f64 {
    db(tone(&y[..SR as usize], freq))
}

/// What is left of a second of `y` without the tones at `known` (whole numbers of hertz), against the first
/// of them, dB.
pub fn rest(y: &[f32], known: &[f64]) -> f64 {
    let mut y: Vec<f64> = y[..SR as usize].iter().map(|v| f64::from(*v)).collect();
    let mut first = 0.0;
    for (k, freq) in known.iter().enumerate() {
        let turn = |i: usize| (TAU * freq * i as f64 / SR).sin_cos();
        let (re, im) = y.iter().enumerate().fold((0.0, 0.0), |(re, im), (i, y)| (re + y * turn(i).1, im + y * turn(i).0));
        let (re, im) = (2.0 * re / SR, 2.0 * im / SR);
        y.iter_mut().enumerate().for_each(|(i, y)| *y -= re * turn(i).1 + im * turn(i).0);
        if k == 0 {
            first = re.hypot(im);
        }
    }
    db((2.0 * y.iter().map(|y| y * y).sum::<f64>() / SR).sqrt()) - db(first)
}

/// Everything in `y` but `freq`, against it, dB.
pub fn overtones(y: &[f32], freq: f64) -> f64 {
    rest(y, &[freq])
}

/// The highest point at four times the rate, by 12 taps for each place as in the meter of BS.1770.
pub fn four_times(x: &[f32]) -> f64 {
    let taps: Vec<Vec<f64>> = (0..4)
        .map(|look| {
            let row: Vec<f64> = (0..12)
                .map(|i| {
                    let d = f64::from(i) - 5.0 - f64::from(look) / 4.0;
                    if d == 0.0 { 1.0 } else { (PI * d).sin() / (PI * d) * (0.5 * PI * d / 7.0).cos().powi(2) }
                })
                .collect();
            let sum: f64 = row.iter().sum();
            row.iter().map(|t| t / sum).collect()
        })
        .collect();
    let high = |w: &[f32]| taps.iter().map(|t| t.iter().zip(w).map(|(t, x)| t * f64::from(*x)).sum::<f64>().abs()).fold(0.0, f64::max);
    x.windows(12).map(high).fold(0.0, f64::max)
}

/// Kick, snare and hats at 120 BPM for `beats` beats: tips far over the rest.
pub fn drums(beats: usize) -> Stereo {
    let kit = drum_synth::factory_kit();
    let step = SR as usize / 8;
    let mut out = silence(beats * 4 * step);
    for i in 0..beats * 4 {
        let hits = [(0, i % 8 == 0 || i % 16 == 10, 1.0f32), (2, i % 8 == 4, 0.8), (6, true, 0.7)];
        for (pad, _, level) in hits.into_iter().filter(|h| h.1) {
            let hit = drum_synth::Hit { velocity: 0.9, tune: 0.0, vary: (i * 7 % 10) as f32 / 10.0, seed: i as u32 };
            let (l, r) = drum_synth::render(&kit[pad].1, hit, SR, 1.0);
            for (out, x) in out.iter_mut().zip([l, r]) {
                out[i * step..].iter_mut().zip(x).for_each(|(o, x)| *o += level * x);
            }
        }
    }
    let top = peak(&out[0]).max(peak(&out[1])) as f32;
    out.map(|c| c.iter().map(|x| x * 0.8 / top).collect())
}

pub fn loudness(x: &Stereo) -> f64 {
    strip_engine::loudness::integrated(&x[0], &x[1], SR)
}

fn fft(x: &mut [(f64, f64)]) {
    let n = x.len();
    if n == 1 {
        return;
    }
    let (mut even, mut odd): (Vec<_>, Vec<_>) = (Vec::new(), Vec::new());
    x.chunks_exact(2).for_each(|p| {
        even.push(p[0]);
        odd.push(p[1]);
    });
    fft(&mut even);
    fft(&mut odd);
    for k in 0..n / 2 {
        let (s, c) = (-TAU * k as f64 / n as f64).sin_cos();
        let (re, im) = (odd[k].0 * c - odd[k].1 * s, odd[k].0 * s + odd[k].1 * c);
        x[k] = (even[k].0 + re, even[k].1 + im);
        x[k + n / 2] = (even[k].0 - re, even[k].1 - im);
    }
}

/// The bands of [`new_material`], Hz.
pub const BANDS: [(f64, f64); 6] =
    [(60.0, 250.0), (250.0, 1000.0), (1000.0, 2000.0), (2000.0, 5000.0), (5000.0, 10_000.0), (10_000.0, 18_000.0)];

/// What of `y` cannot be had from `x` by an equaliser that moves slowly, against what `y` has there, dB, in
/// six bands: overtones, mixtures, and every gain that moves faster than a third of a second.
pub fn new_material(y: &[f32], x: &[f32]) -> [f64; 6] {
    const N: usize = 2048;
    let window: Vec<f64> = (0..N).map(|i| 0.5 - 0.5 * (TAU * i as f64 / N as f64).cos()).collect();
    let frames = |x: &[f32]| -> Vec<Vec<(f64, f64)>> {
        let look = |i: usize| {
            let mut f: Vec<(f64, f64)> = x[i..i + N].iter().zip(&window).map(|(x, w)| (f64::from(*x) * w, 0.0)).collect();
            fft(&mut f);
            f.truncate(N / 2);
            f
        };
        (0..x.len() - N).step_by(N / 2).map(look).collect()
    };
    let (y, x) = (frames(y), frames(&x[..y.len().min(x.len())]));
    let (mut new, mut all) = ([0.0; 6], [1e-20; 6]);
    for third in 0..25 {
        let edge = |i: i32| 60.0 * 2f64.powf(f64::from(i) / 3.0);
        let (lo, hi) = (edge(third), edge(third + 1));
        let Some(band) = BANDS.iter().position(|b| (b.0..b.1).contains(&(lo * hi).sqrt())) else { continue };
        let bins = (0..N / 2).filter(|k| (lo..hi).contains(&(*k as f64 * SR / N as f64))).collect::<Vec<_>>();
        for (y, x) in y.chunks_exact(16).zip(x.chunks_exact(16)) {
            let pairs = || y.iter().zip(x).flat_map(|(y, x)| bins.iter().map(|k| (y[*k], x[*k])));
            let (mut re, mut im, mut power) = (0.0, 0.0, 1e-20);
            for (y, x) in pairs() {
                re += y.0 * x.0 + y.1 * x.1;
                im += y.1 * x.0 - y.0 * x.1;
                power += x.0 * x.0 + x.1 * x.1;
            }
            let (re, im) = (re / power, im / power);
            for (y, x) in pairs() {
                let rest = (y.0 - re * x.0 + im * x.1, y.1 - re * x.1 - im * x.0);
                new[band] += rest.0 * rest.0 + rest.1 * rest.1;
                all[band] += y.0 * y.0 + y.1 * y.1;
            }
        }
    }
    std::array::from_fn(|b| 10.0 * (new[b] / all[b]).max(1e-20).log10())
}

pub fn rms(x: &[f32]) -> f64 {
    (x.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>() / x.len() as f64).sqrt()
}

pub fn peak(x: &[f32]) -> f64 {
    x.iter().fold(0.0, |m, x| m.max(f64::from(x.abs())))
}

pub fn difference(a: &[f32], b: &[f32]) -> f64 {
    a.iter().zip(b).fold(0.0, |m, (a, b)| m.max(f64::from((a - b).abs())))
}

/// Height of the part of `x` at `freq`, through a window that keeps other frequencies out.
pub fn tone(x: &[f32], freq: f64) -> f64 {
    let n = x.len() as f64;
    let (mut re, mut im, mut sum) = (0.0, 0.0, 0.0);
    for (i, x) in x.iter().enumerate() {
        let t = i as f64 / n;
        // Blackman and Harris: side lobes 92 dB down.
        let w = 0.35875 - 0.48829 * (TAU * t).cos() + 0.14128 * (2.0 * TAU * t).cos() - 0.01168 * (3.0 * TAU * t).cos();
        let p = TAU * freq * i as f64 / SR;
        re += w * f64::from(*x) * p.cos();
        im += w * f64::from(*x) * p.sin();
        sum += w;
    }
    2.0 * re.hypot(im) / sum
}

/// The highest point of the wave between the samples, by plain sums of 200 sincs under a cosine window, at 12
/// places in each gap that has a sample near the highest.
pub fn true_peak(x: &[f32]) -> f64 {
    const HALF: isize = 100;
    const LOOKS: isize = 12;
    let near = 0.6 * peak(x);
    let mut top = peak(x);
    let taps: Vec<Vec<f64>> = (1..LOOKS)
        .map(|look| {
            let at = look as f64 / LOOKS as f64;
            (-HALF + 1..=HALF)
                .map(|i| {
                    let d = i as f64 - at;
                    (PI * d).sin() / (PI * d) * (0.5 * PI * d / (HALF as f64 + 1.0)).cos().powi(2)
                })
                .collect()
        })
        .collect();
    let get = |i: isize| if i < 0 { 0.0 } else { x.get(i as usize).map_or(0.0, |v| f64::from(*v)) };
    for i in 0..x.len() as isize {
        if (i - 2..=i + 3).any(|j| get(j).abs() > near) {
            for taps in &taps {
                let y: f64 = taps.iter().enumerate().map(|(k, t)| t * get(i + k as isize - HALF + 1)).sum();
                top = top.max(y.abs());
            }
        }
    }
    top
}
