//! Standing pieces played offline.
#![allow(dead_code)]

use drum_synth::analysis::*;
use drum_synth::stand::*;
use drum_synth::*;

pub const SR: f64 = 48_000.0;

pub fn sound(name: &str) -> Sound {
    factory_sounds().into_iter().find(|(n, _)| *n == name).unwrap_or_else(|| panic!("no factory sound {name}")).1
}

pub fn hit(velocity: f32, seed: u32) -> Hit {
    Hit { velocity, vary: 0.5, tune: 0.0, seed }
}

pub trait Piece {
    fn control(&mut self, shaken: bool);
    fn run(&mut self, n: usize, push: &Push, heard: &mut Heard);
}
impl Piece for StandDrum {
    fn control(&mut self, shaken: bool) {
        StandDrum::control(self, shaken);
    }
    fn run(&mut self, n: usize, push: &Push, heard: &mut Heard) {
        StandDrum::run(self, n, push, heard);
    }
}
impl Piece for StandHat {
    fn control(&mut self, _: bool) {
        StandHat::control(self);
    }
    fn run(&mut self, n: usize, _: &Push, heard: &mut Heard) {
        StandHat::run(self, n, heard);
    }
}
impl Piece for StandCymbal {
    fn control(&mut self, _: bool) {
        StandCymbal::control(self);
    }
    fn run(&mut self, n: usize, _: &Push, heard: &mut Heard) {
        StandCymbal::run(self, n, heard);
    }
}

pub type Event<'a, P> = (f64, &'a dyn Fn(&mut P));

/// The close microphone and the pair, `cut` frames at a time.
pub fn play_cut<P: Piece>(p: &mut P, rate: f64, seconds: f64, cut: usize, push: Option<&[f32]>, events: &[Event<P>]) -> [Vec<f32>; 3] {
    let frames = (seconds * rate) as usize;
    let mut out = [0; 3].map(|_| Vec::with_capacity(frames));
    let mut done = 0;
    let mut next = 0;
    while done < frames {
        while next < events.len() && (events[next].0 * rate).round() as usize <= done {
            events[next].1(p);
            next += 1;
        }
        if done % FRAMES == 0 {
            let coming = push.map_or(&[][..], |p| &p[done.min(p.len())..(done + FRAMES).min(p.len())]);
            p.control(peak(coming) > 0.0);
        }
        let until = events.get(next).map_or(frames, |e| (e.0 * rate).round() as usize);
        let n = (FRAMES - done % FRAMES).min(until - done).min(frames - done).min(cut - done % cut);
        let mut beside = Push::NONE;
        if let Some(push) = push {
            for i in 0..n {
                beside.wires[i] = push.get(done + i).copied().unwrap_or(0.0);
            }
        }
        let mut heard = Heard::SILENT;
        p.run(n, &beside, &mut heard);
        out[0].extend_from_slice(&heard.near[..n]);
        out[1].extend_from_slice(&heard.left[..n]);
        out[2].extend_from_slice(&heard.right[..n]);
        done += n;
    }
    out
}

pub fn play<P: Piece>(p: &mut P, seconds: f64, events: &[Event<P>]) -> [Vec<f32>; 3] {
    play_cut(p, SR, seconds, 1 << 20, None, events)
}

pub fn span(x: &[f32], from: f64, to: f64) -> &[f32] {
    &x[(from * SR) as usize..((to * SR) as usize).min(x.len())]
}

pub fn energy(x: &[f32], low: f64, high: f64) -> f32 {
    band(x, SR, low, high).iter().map(|v| v * v).sum()
}

pub fn db(ratio: f32) -> f32 {
    10.0 * ratio.max(1e-20).log10()
}

/// The octave bands from 63 Hz to 16 kHz, dB.
pub fn octaves(x: &[f32]) -> Vec<f32> {
    (0..9).map(|i| 62.5 * 2f64.powi(i)).map(|mid| db(energy(x, mid * 0.707, (mid * 1.414).min(20_000.0)))).collect()
}

/// Seconds in which a band falls by 60 dB from its loudest.
pub fn t60(x: &[f32], low: f64, high: f64) -> f64 {
    t60_of(&envelope_db(&band(x, SR, low, high), SR, 0.005), 0.005).unwrap_or(f64::NAN)
}

/// Mean frequency of the first part of a hit, by power.
pub fn mean_hz(x: &[f32], seconds: f64) -> f64 {
    let len = ((seconds * SR) as usize).next_power_of_two();
    let mut padded = x[..x.len().min((seconds * SR) as usize)].to_vec();
    padded.resize(len, 0.0);
    let mut data: Vec<(f64, f64)> = padded.iter().map(|v| (f64::from(*v), 0.0)).collect();
    fft(&mut data);
    let (mut top, mut all) = (0.0, 0.0);
    for (k, (re, im)) in data[..len / 2].iter().enumerate().skip(1) {
        let p = re * re + im * im;
        top += p * k as f64 * SR / len as f64;
        all += p;
    }
    top / all
}

/// Largest step between neighbouring frames.
pub fn jump(x: &[f32]) -> f32 {
    x.windows(2).fold(0.0, |m, w| m.max((w[1] - w[0]).abs()))
}
