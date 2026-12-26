//! Signals, measurements, and every unit behind one face.
#![allow(dead_code)]

use amp_kit::*;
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
    pub fn noise(&mut self) -> f32 {
        2.0 * self.unit() - 1.0
    }
}

pub fn sine(hz: f64, level: f32, sr: f64, frames: usize) -> Vec<f32> {
    (0..frames).map(|i| (TAU * hz * i as f64 / sr).sin() as f32 * level).collect()
}

/// A plucked string: partials up to 8 kHz that fade, the high ones first.
pub fn pluck(hz: f64, level: f64, sr: f64, frames: usize) -> Vec<f32> {
    let mut x = vec![0.0; frames];
    for h in 1..=40 {
        let f = hz * f64::from(h);
        if f > 8000.0 {
            break;
        }
        let amp = level * (0.565 * f64::from(h)).sin() / f64::from(h).powf(1.2);
        for (i, v) in x.iter_mut().enumerate() {
            let t = i as f64 / sr;
            *v += (amp * (t / 0.0015).min(1.0) * (-t * (1.1 + f / 700.0)).exp() * (TAU * f * t).sin()) as f32;
        }
    }
    x
}

/// A short stopped chord, as a skank is played, then silence.
pub fn chop(sr: f64, frames: usize) -> Vec<f32> {
    let mut x = vec![0.0; frames];
    for hz in [440.0, 523.25, 659.26, 880.0] {
        x.iter_mut().zip(pluck(hz, 0.1, sr, (0.09 * sr) as usize)).for_each(|(a, b)| *a += b);
    }
    for (i, v) in x.iter_mut().enumerate().skip((0.07 * sr) as usize) {
        *v *= (-(i as f64 / sr - 0.07) / 0.004).exp() as f32;
    }
    x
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

/// Amplitude and phase (of a sine) of the part of `x` at `hz`, through a Hann window.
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

/// Loudness of `x` between two frequencies, dB: lines evenly spread in pitch, heard through
/// windows of 20 ms, so that each line is wide enough to meet the next.
pub fn band(x: &[f32], from: f64, to: f64, sr: f64) -> f64 {
    const LINES: usize = 32;
    let window = (0.02 * sr) as usize;
    let hann: Vec<f32> = (0..window).map(|i| (0.5 - 0.5 * (TAU * i as f64 / window as f64).cos()) as f32).collect();
    // Vectors that turn by one line each per sample: far quicker than asking for every sine.
    let step: [[f32; 2]; LINES] = std::array::from_fn(|i| {
        let (s, c) = (TAU * from * (to / from).powf(i as f64 / (LINES - 1) as f64) / sr).sin_cos();
        [c as f32, s as f32]
    });
    let mut sum = 0.0;
    for x in x.chunks_exact(window) {
        let (mut turn, mut total) = ([[1.0f32, 0.0]; LINES], [[0.0f32; 2]; LINES]);
        for (x, w) in x.iter().zip(&hann) {
            for ((t, step), total) in turn.iter_mut().zip(&step).zip(&mut total) {
                *total = [total[0] + x * w * t[0], total[1] + x * w * t[1]];
                *t = [t[0] * step[0] - t[1] * step[1], t[0] * step[1] + t[1] * step[0]];
            }
        }
        sum += total.iter().map(|[a, b]| f64::from(a * a + b * b)).sum::<f64>();
    }
    let lines = (LINES * (x.len() / window)) as f64;
    db(4.0 / window as f64 * (sum / lines).sqrt())
}

/// Energy in the top octave tells clicks from gliding: the sixth difference of a low sine is next
/// to nothing, of a step it is everything.
pub fn click(x: &[f32]) -> f32 {
    let mut d = x.to_vec();
    for _ in 0..6 {
        d = d.windows(2).map(|w| w[1] - w[0]).collect();
    }
    peak(&d) / 20.0
}

/// Runs `f(block, x)` over a signal in blocks of 32.
pub fn each(x: &mut [f32], mut f: impl FnMut(usize, &mut [f32])) {
    x.chunks_mut(32).enumerate().for_each(|(i, x)| f(i, x));
}

/// Any unit, with two channels in place, set from a source of numbers in 0..=1.
pub trait Unit {
    fn set(&mut self, r: &mut dyn FnMut() -> f32);
    fn process(&mut self, l: &mut [f32], r: &mut [f32]);
    fn reset(&mut self);
    fn idle(&self) -> bool;
}

fn log(v: f32, lo: f32, hi: f32) -> f32 {
    lo * (hi / lo).powf(v)
}

macro_rules! unit {
    ($unit:ident, $r:ident, $kind:ident => $settings:expr, ($u:ident, $a:ident, $b:ident) => $process:expr) => {
        impl Unit for ($unit, usize) {
            fn set(&mut self, $r: &mut dyn FnMut() -> f32) {
                let $kind = self.1;
                self.0.set(&$settings);
            }
            fn process(&mut self, $a: &mut [f32], $b: &mut [f32]) {
                let $u = &mut self.0;
                $process
            }
            fn reset(&mut self) {
                self.0.reset();
            }
            fn idle(&self) -> bool {
                self.0.idle()
            }
        }
    };
}

unit!(Comp, r, _k => CompSettings { amount: r(), speed: r(), level: 24.0 * r() - 12.0 }, (u, l, r) => {
    u.process(l);
    r.copy_from_slice(l);
});
unit!(Wah, r, k => WahSettings {
    model: WahModel::from_index(k), pedal: r(), heel: log(r(), 100.0, 2000.0), toe: log(r(), 500.0, 6000.0),
    reso: r(), depth: r(), foot: r(), mix: r()
}, (u, l, r) => {
    u.process(l);
    r.copy_from_slice(l);
});
unit!(Fuzz, r, _k => FuzzSettings { gain: r(), tone: r(), starve: r(), level: 24.0 * r() - 12.0 }, (u, l, r) => {
    u.process(l);
    r.copy_from_slice(l);
});
unit!(Amp, r, k => AmpSettings {
    model: AmpModel::from_index(k), drive: r(), bass: r(), mid: r(), treble: r(), sag: r(), level: 24.0 * r() - 12.0
}, (u, l, r) => {
    u.process(l);
    r.copy_from_slice(l);
});
unit!(Cab, r, k => CabSettings { kind: CabKind::from_index(k), mic: r(), direct: r() }, (u, l, r) => {
    // One channel is the amp, the other the cable.
    for (l, r) in l.chunks_mut(512).zip(r.chunks_mut(512)) {
        let (mut amp, mut cable) = ([0.0; 512], [0.0; 512]);
        amp[..l.len()].copy_from_slice(l);
        cable[..l.len()].copy_from_slice(r);
        u.process(&amp[..l.len()], &cable[..l.len()], l, r);
    }
});
unit!(Trem, r, _k => TremSettings { hz: log(r(), 0.2, 20.0), depth: r(), shape: r() }, (u, l, r) => u.process(l, r));
unit!(Desk, r, _k => DeskSettings { highpass: log(r(), 20.0, 8000.0), lowpass: log(r(), 200.0, 20_000.0) }, (u, l, r) => {
    u.process(l, r)
});
unit!(Weight, r, _k => WeightSettings { amount: r(), pitch: log(r(), 25.0, 400.0) }, (u, l, r) => u.process(l, r));
unit!(Echo, r, _k => EchoSettings {
    time: log(r(), 0.02, 2.0), feedback: r(), tone: r(), wear: r(), send: r(), throw: r() > 0.9, duck: r(), width: r()
}, (u, l, r) => send(l, r, |x, y| u.process(x, y)));
unit!(Spring, r, _k => SpringSettings { decay: log(r(), 0.3, 8.0), drip: r(), tone: r(), mix: r() }, (u, l, r) => {
    send(l, r, |x, y| u.process(x, y))
});

/// Puts what a send gives in the place of what went in.
fn send(l: &mut [f32], r: &mut [f32], mut f: impl FnMut([&[f32]; 2], [&mut [f32]; 2])) {
    for (l, r) in l.chunks_mut(512).zip(r.chunks_mut(512)) {
        let (mut a, mut b) = ([0.0; 512], [0.0; 512]);
        a[..l.len()].copy_from_slice(l);
        b[..l.len()].copy_from_slice(r);
        f([&a[..l.len()], &b[..l.len()]], [l, r]);
    }
}

/// Devices from the table: every knob from the same source, over its whole range.
impl Unit for Device {
    fn set(&mut self, r: &mut dyn FnMut() -> f32) {
        for (i, knob) in self.spec().knobs.iter().enumerate() {
            let v = r();
            self.turn(i, if v.is_finite() { knob.from_normalized(v) } else { v });
        }
    }
    fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        Device::process(self, l, r);
    }
    fn reset(&mut self) {
        Device::reset(self);
    }
    fn idle(&self) -> bool {
        Device::idle(self)
    }
}

/// How many there are by hand in [`one`]; the devices of the table come after them.
const BY_HAND: usize = 33;
pub const UNITS: usize = BY_HAND + DEVICES.len();

/// Unit number `i`, and its name.
pub fn one(i: usize, sr: f64) -> (String, Box<dyn Unit>) {
    let (wah, amp) = (i.wrapping_sub(8), i.wrapping_sub(12));
    match i {
        0 => ("comp".into(), Box::new((Comp::new(sr), 0))),
        1 => ("fuzz".into(), Box::new((Fuzz::new(sr), 0))),
        2 => ("trem".into(), Box::new((Trem::new(sr), 0))),
        3 => ("desk".into(), Box::new((Desk::new(sr), 0))),
        4 => ("weight".into(), Box::new((Weight::new(sr), 0))),
        5 => ("echo".into(), Box::new((Echo::new(sr), 0))),
        6 => ("spring".into(), Box::new((Spring::new(sr), 0))),
        7 => ("cab Off".into(), Box::new((Cab::new(sr), 0))),
        8..=11 => (format!("wah {:?}", WahModel::from_index(wah)), Box::new((Wah::new(sr), wah))),
        12..=16 => (format!("amp {:?}", AmpModel::from_index(amp)), Box::new((Amp::new(sr), amp))),
        17..=24 => (format!("cab {:?}", CabKind::from_index(i - 17)), Box::new((Cab::new(sr), i - 17))),
        25..=28 => (format!("amp {:?}", AmpModel::from_index(i - 20)), Box::new((Amp::new(sr), i - 20))),
        29..=32 => (format!("cab {:?}", CabKind::from_index(i - 21)), Box::new((Cab::new(sr), i - 21))),
        _ => {
            let spec = &DEVICES[i - BY_HAND];
            (format!("the {}", spec.key), Box::new(Device::of(spec, sr)))
        }
    }
}

pub fn all(sr: f64) -> Vec<(String, Box<dyn Unit>)> {
    (0..UNITS).filter(|i| *i != 7).map(|i| one(i, sr)).collect()
}

/// Power per line of a spectrum of `x` (a power of two long), under a Hann window.
pub fn power(x: &[f32]) -> Vec<f64> {
    let n = x.len();
    assert!(n.is_power_of_two());
    let mut v: Vec<[f64; 2]> = vec![[0.0; 2]; n];
    let bits = n.trailing_zeros();
    for (i, x) in x.iter().enumerate() {
        let hann = 0.5 - 0.5 * (TAU * i as f64 / n as f64).cos();
        v[i.reverse_bits() >> (usize::BITS - bits)][0] = f64::from(*x) * hann;
    }
    let mut len = 2;
    while len <= n {
        for part in v.chunks_mut(len) {
            let (a, b) = part.split_at_mut(len / 2);
            for (k, (a, b)) in a.iter_mut().zip(b).enumerate() {
                let (s, c) = (-TAU * k as f64 / len as f64).sin_cos();
                let t = [b[0] * c - b[1] * s, b[0] * s + b[1] * c];
                (*a, *b) = ([a[0] + t[0], a[1] + t[1]], [a[0] - t[0], a[1] - t[1]]);
            }
        }
        len *= 2;
    }
    v[..n / 2].iter().map(|[a, b]| a * a + b * b).collect()
}

/// How far the highest single line between two frequencies stands above its surroundings (a third of an
/// octave), in dB: average over windows, each as loud as the others.
pub fn highest_line(x: &[f32], from: f64, to: f64, sr: f64) -> (f64, f64) {
    const N: usize = 4096;
    let at = |hz: f64| (hz * N as f64 / sr) as usize;
    let mut sum = vec![0.0; N / 2];
    for start in (0..=x.len() - N).step_by(N / 4) {
        let p = power(&x[start..start + N]);
        let whole: f64 = p[at(from)..at(to)].iter().sum();
        sum.iter_mut().zip(&p).for_each(|(s, p)| *s += p / whole.max(1e-30));
    }
    let mut best = (0.0, 0.0);
    for i in at(from)..at(to) {
        let mut near = sum[(i as f64 * 0.84) as usize..(i as f64 * 1.19) as usize + 4].to_vec();
        near.sort_by(f64::total_cmp);
        let over = 0.5 * db(sum[i] / near[near.len() / 2]);
        if over > best.0 {
            best = (over, i as f64 * sr / N as f64);
        }
    }
    best
}

/// Echo density (Abel and Huang, "A simple, robust measure of reverberation echo density", AES 2006): the
/// share of samples outside one standard deviation, against that of noise. 1 is as dense as it gets.
pub fn density(x: &[f32], at: usize, sr: f64) -> f64 {
    let half = (0.012 * sr) as usize;
    let window: Vec<(f64, f64)> = (0..2 * half)
        .map(|i| {
            let w = 0.5 - 0.5 * (TAU * i as f64 / (2 * half) as f64).cos();
            (w, (at + i).checked_sub(half).and_then(|i| x.get(i)).map_or(0.0, |v| f64::from(*v)))
        })
        .collect();
    let whole: f64 = window.iter().map(|(w, _)| w).sum();
    let size = (window.iter().map(|(w, x)| w * x * x).sum::<f64>() / whole).sqrt();
    window.iter().filter(|(_, x)| x.abs() > size).map(|(w, _)| w).sum::<f64>() / whole / 0.3173
}

/// Seconds for 60 dB, from what is left after each moment, between 5 and 35 dB down.
pub fn t60(x: &[f32], sr: f64) -> f64 {
    let mut left: Vec<f64> = x.iter().rev().scan(0.0, |s, v| Some({ *s += f64::from(*v).powi(2); *s })).collect();
    left.reverse();
    let when = |down: f64| left.iter().position(|v| 0.5 * db(v / left[0]) < -down).unwrap_or(left.len()) as f64 / sr;
    2.0 * (when(35.0) - when(5.0))
}

/// The part of `x` between two frequencies an octave or so apart: two poles each, run twice.
pub fn only(x: &[f32], hz: f64, sr: f64) -> Vec<f32> {
    let mut y = x.to_vec();
    let g = (std::f64::consts::PI * hz / sr).tan();
    for _ in 0..2 {
        let (mut a, mut b) = (0.0, 0.0);
        let k = 0.7;
        for v in &mut y {
            let band = (a + (f64::from(*v) - b) * g) / (1.0 + g * (g + k));
            let low = b + band * g;
            (a, b) = (2.0 * band - a, 2.0 * low - b);
            *v = (band * k) as f32;
        }
    }
    y
}

/// A device with some knobs turned: `("room", &[("size", 0.3)])`.
pub fn device(key: &str, knobs: &[(&str, f32)], sr: f64) -> Device {
    let mut d = Device::new(key, sr).unwrap_or_else(|| panic!("no device called {key}"));
    for (name, value) in knobs {
        let knob = d.spec().knob(name).unwrap_or_else(|| panic!("{key} has no {name}"));
        d.turn(knob, *value);
    }
    d
}

/// What a device makes of a sound, both sides fed alike.
pub fn through(d: &mut Device, x: &[f32]) -> [Vec<f32>; 2] {
    let (mut l, mut r) = (x.to_vec(), x.to_vec());
    l.chunks_mut(64).zip(r.chunks_mut(64)).for_each(|(l, r)| d.process(l, r));
    [l, r]
}
