//! What the tests share: signals, the effect run over them, and measurements that do not use its own code.
#![allow(dead_code)]

use space_engine::params::*;
use space_engine::{Settings, Space};
use std::f64::consts::TAU;

pub const SR: f64 = 48_000.0;
pub type Stereo = [Vec<f32>; 2];

pub struct Rng(pub u64);

impl Rng {
    /// -1 to 1.
    pub fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as f64 / (1u64 << 30) as f64 - 1.0
    }

    /// Spread as noise in nature is.
    pub fn bell(&mut self) -> f64 {
        (0..12).map(|_| self.next()).sum::<f64>() * 0.5
    }
}

pub fn db(a: f64) -> f64 {
    20.0 * a.max(1e-12).log10()
}

pub fn amp(db: f64) -> f64 {
    10f64.powf(db / 20.0)
}

pub fn rms(x: &[f32]) -> f64 {
    (x.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt()
}

pub fn peak(x: &[f32]) -> f64 {
    x.iter().fold(0.0, |m, x| m.max(f64::from(x.abs())))
}

pub fn sine(hz: f64, level: f64, frames: usize, sr: f64) -> Vec<f32> {
    (0..frames).map(|i| (amp(level) * (TAU * hz * i as f64 / sr).sin()) as f32).collect()
}

/// Noise that falls by 3 dB per octave, `level` dB loud.
pub fn pink(frames: usize, level: f64, seed: u64) -> Vec<f32> {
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
    let g = amp(level) / (raw.iter().map(|x| x * x).sum::<f64>() / frames as f64).sqrt();
    raw.iter().map(|x| (x * g) as f32).collect()
}

/// Only the space, with nothing cut away and nothing between the sound and it.
pub fn open(kind: usize, decay: f32) -> Settings {
    let s = Settings::default().with(TYPE, kind as f32).with(DECAY, decay).with(MIX, 1.0);
    s.with(LOW_CUT, 20.0).with(HIGH_CUT, 20_000.0)
}

pub fn run_at(sr: f64, s: &Settings, mut x: Stereo) -> Stereo {
    let mut space = Space::new(sr);
    space.set(s);
    let [l, r] = &mut x;
    space.process(l, r);
    x
}

/// The answer to one click on both sides, `seconds` long.
pub fn click(sr: f64, s: &Settings, seconds: f64) -> Stereo {
    let mut x = vec![0.0; (seconds * sr) as usize];
    x[0] = 1.0;
    run_at(sr, s, [x.clone(), x])
}

/// In place, a power of two long.
pub fn fft(re: &mut [f64], im: &mut [f64], back: bool) {
    let n = re.len();
    assert!(n.is_power_of_two() && im.len() == n);
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let table: Vec<(f64, f64)> = (0..n / 2).map(|k| (if back { TAU } else { -TAU } * k as f64 / n as f64).sin_cos()).collect();
    let mut len = 2;
    while len <= n {
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (s, c) = table[k * (n / len)];
                let (a, b) = (start + k, start + k + len / 2);
                let (x, y) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                (re[b], im[b]) = (re[a] - x, im[a] - y);
                (re[a], im[a]) = (re[a] + x, im[a] + y);
            }
        }
        len *= 2;
    }
    if back {
        re.iter_mut().chain(im).for_each(|v| *v /= n as f64);
    }
}

/// Power per bin of `x` under a raised cosine, `n` samples long (a power of two).
pub fn spectrum(x: &[f32], n: usize) -> Vec<f64> {
    let mut re: Vec<f64> =
        (0..n).map(|i| f64::from(x.get(i).copied().unwrap_or(0.0)) * (0.5 - 0.5 * (TAU * i as f64 / n as f64).cos())).collect();
    let mut im = vec![0.0; n];
    fft(&mut re, &mut im, false);
    (0..n / 2).map(|i| re[i] * re[i] + im[i] * im[i]).collect()
}

/// Answers as spectra, two real ones in each, to be looked at octave by octave.
pub struct Answers {
    pairs: Vec<[Vec<f64>; 2]>,
    frames: usize,
    sr: f64,
}

impl Answers {
    pub fn new(answers: &[Stereo], sr: f64) -> Self {
        let frames = answers[0][0].len();
        let n = (frames + frames / 16).next_power_of_two();
        let of = |x: &[f32]| (0..n).map(|i| x.get(i).map_or(0.0, |v| f64::from(*v))).collect::<Vec<f64>>();
        let pairs = answers
            .iter()
            .map(|x| {
                let (mut re, mut im) = (of(&x[0]), of(&x[1]));
                fft(&mut re, &mut im, false);
                [re, im]
            })
            .collect();
        Self { pairs, frames, sr }
    }

    /// Energy over time in an octave around `hz`, all answers together.
    fn octave(&self, hz: f64) -> Vec<f64> {
        let mut energy = vec![0.0; self.frames];
        for [re, im] in &self.pairs {
            let (mut re, mut im, n) = (re.clone(), im.clone(), re.len());
            for i in 0..n {
                let f = i.min(n - i) as f64 * self.sr / n as f64;
                let g = (-((f.max(1.0) / hz).log2() / 0.5).powi(4)).exp();
                re[i] *= g;
                im[i] *= g;
            }
            fft(&mut re, &mut im, true);
            energy.iter_mut().zip(re.iter().zip(&im)).for_each(|(e, (a, b))| *e += a * a + b * b);
        }
        energy
    }
}

/// Seconds to fall by 60 dB, from the energy still to come between -5 and -35 dB.
pub fn decay_time(answers: &Answers, hz: f64) -> f64 {
    let sr = answers.sr;
    let mut energy = answers.octave(hz);
    for i in (0..energy.len() - 1).rev() {
        energy[i] += energy[i + 1];
    }
    let whole = energy[0];
    let at = |db: f64| energy.iter().position(|e| *e < whole * 10f64.powf(db / 10.0)).expect("it falls") as f64;
    // A straight line through the curve.
    let (from, to) = (at(-5.0) as usize, at(-35.0) as usize);
    let n = (to - from) as f64;
    let (mut sx, mut sy, mut sxx, mut sxy) = (0.0, 0.0, 0.0, 0.0);
    for (i, e) in energy[from..to].iter().enumerate() {
        let (x, y) = (i as f64 / sr, 10.0 * (e / whole).log10());
        (sx, sy, sxx, sxy) = (sx + x, sy + y, sxx + x * x, sxy + x * y);
    }
    -60.0 / ((n * sxy - sx * sy) / (n * sxx - sx * sx))
}

/// How dense 20 ms from `at` seconds on are: 1 is noise, 0 a single click.
pub fn density(x: &[f32], at: f64, sr: f64) -> f64 {
    let part = &x[(at * sr) as usize..((at + 0.02) * sr) as usize];
    let sigma = rms(part);
    part.iter().filter(|x| f64::from(x.abs()) > sigma).count() as f64 / part.len() as f64 / 0.3173
}

/// How far the highest tone of a piece of a tail stands over its neighbours, and how uneven the tones are, dB:
/// from 300 Hz to 6 kHz, against a mean over 300 bins.
pub fn tones(x: &[f32], from: f64, sr: f64) -> (f64, f64) {
    let n = 32_768;
    let p: Vec<f64> = spectrum(&x[(from * sr) as usize..], n).iter().map(|p| 10.0 * p.max(1e-30).log10()).collect();
    let bin = |hz: f64| (hz * n as f64 / sr) as usize;
    let (mut most, mut sum, mut count) = (0.0f64, 0.0, 0.0);
    for i in bin(300.0)..bin(6000.0) {
        let near = &p[i - 150..=i + 150];
        let over = p[i] - near.iter().sum::<f64>() / near.len() as f64;
        most = most.max(over);
        sum += over * over;
        count += 1.0;
    }
    (most, (sum / count as f64).sqrt())
}

pub fn correlation(a: &[f32], b: &[f32]) -> f64 {
    let dot: f64 = a.iter().zip(b).map(|(a, b)| f64::from(*a) * f64::from(*b)).sum();
    dot / (rms(a) * rms(b) * a.len() as f64)
}
