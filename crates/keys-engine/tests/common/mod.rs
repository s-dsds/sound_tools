#![allow(dead_code)]
//! Playing the engine frame by frame, and measuring what comes out.

use keys_engine::render::engine;
use keys_engine::{Engine, Patch};
use std::f64::consts::TAU;

pub const SR: f64 = 48_000.0;
pub const TINE: f32 = 0.0;
pub const REED: f32 = 1.0;
pub const STRINGS: f32 = 2.0;

#[derive(Clone, Copy, Debug)]
pub enum Do {
    On(u8, f32),
    Off(u8),
    Choke(u8),
    Bend(f32),
    Pedal(f32),
    Gain(Option<u8>, f32),
    Tuning(Option<u8>, f32),
    Set(&'static str, f32),
    AllOff,
}

pub fn act(e: &mut Engine, what: Do) {
    match what {
        Do::On(k, v) => e.note_on(k, v),
        Do::Off(k) => e.note_off(k),
        Do::Choke(k) => e.choke(k),
        Do::Bend(v) => e.pitch_bend(v),
        Do::Pedal(v) => e.pedal(v),
        Do::Gain(k, v) => e.note_gain(k, v),
        Do::Tuning(k, v) => e.note_tuning(k, v),
        Do::Set(key, v) => e.values[keys_engine::params::index_of(key).expect(key)] = v,
        Do::AllOff => e.all_off(),
    }
}

/// Plays `events` (at frames, sorted) in blocks of the sizes `blocks` goes through.
pub fn play_in(e: &mut Engine, events: &[(usize, Do)], frames: usize, blocks: &[usize]) -> [Vec<f32>; 2] {
    let mut out = [vec![0.0f32; frames], vec![0.0f32; frames]];
    let (mut at, mut next, mut turn) = (0, 0, 0);
    while at < frames {
        while next < events.len() && events[next].0 <= at {
            act(e, events[next].1);
            next += 1;
        }
        let mut end = (at + blocks[turn % blocks.len()]).min(frames);
        turn += 1;
        if next < events.len() {
            end = end.min(events[next].0);
        }
        let [l, r] = &mut out;
        e.process(&mut l[at..end], &mut r[at..end]);
        at = end;
    }
    out
}

/// Seconds to frames.
pub fn at(seconds: f64) -> usize {
    (seconds * SR) as usize
}

/// The left side of `events`, given in seconds.
pub fn play(patch: &Patch, events: &[(f64, Do)], seconds: f64) -> Vec<f32> {
    let events: Vec<_> = events.iter().map(|(t, d)| (at(*t), *d)).collect();
    let [l, _] = play_in(&mut engine(patch, SR), &events, at(seconds), &[256]);
    l
}

/// The instrument alone: every key the same, no noises, no preamp, soft enough never to meet the
/// ceiling.
pub fn bare(model: f32) -> Patch {
    Patch::named("Bare", "")
        .with("keys_model", model)
        .with("keys_age", 0.0)
        .with("keys_noise", 0.0)
        .with("amp_on", 0.0)
        .with("master_volume", -12.0)
}

pub fn hz(key: f64) -> f64 {
    440.0 * ((key - 69.0) / 12.0).exp2()
}

pub fn rms(x: &[f32]) -> f64 {
    (x.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt()
}

pub fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |p, x| p.max(x.abs()))
}

pub fn db(x: f64) -> f64 {
    20.0 * x.max(1e-9).log10()
}

/// Strength of `hz` in `x`, under a Hann window.
pub fn tone(x: &[f32], hz: f64) -> f64 {
    let n = x.len() as f64;
    let (mut re, mut im, mut sum) = (0.0, 0.0, 0.0);
    for (i, v) in x.iter().enumerate() {
        let w = 0.5 - 0.5 * (TAU * i as f64 / n).cos();
        let (s, c) = (TAU * hz * i as f64 / SR).sin_cos();
        re += w * f64::from(*v) * c;
        im += w * f64::from(*v) * s;
        sum += w;
    }
    2.0 * re.hypot(im) / sum
}

/// Strength in dB of `ratios` times `hz` in the `seconds` from `from` on.
pub fn partials(x: &[f32], hz: f64, ratios: &[f64], from: f64, seconds: f64) -> Vec<f64> {
    let piece = &x[at(from)..at(from + seconds)];
    ratios.iter().map(|r| db(tone(piece, hz * r))).collect()
}

/// The frequency near `hz`, from how its phase turns between two stretches.
pub fn frequency(x: &[f32], near: f64, from: f64, seconds: f64) -> f64 {
    let phase = |start: usize, hz: f64, n: usize| {
        let (mut re, mut im) = (0.0, 0.0);
        for i in 0..n {
            let w = 0.5 - 0.5 * (TAU * i as f64 / n as f64).cos();
            let (s, c) = (TAU * hz * (start + i) as f64 / SR).sin_cos();
            re += w * f64::from(x[start + i]) * c;
            im -= w * f64::from(x[start + i]) * s;
        }
        im.atan2(re)
    };
    let mut hz = near;
    // Closer and closer looks over a longer and longer distance.
    for part in [8.0, 3.0, 1.5] {
        let n = at(seconds / 2.0);
        let hop = at(seconds / part / 4.0).max(1);
        let turn = (phase(at(from) + hop, hz, n) - phase(at(from), hz, n) + 3.0 * std::f64::consts::PI).rem_euclid(TAU) - std::f64::consts::PI;
        hz += turn * SR / (TAU * hop as f64);
    }
    hz
}

pub fn cents(a: f64, b: f64) -> f64 {
    1200.0 * (a / b).log2()
}

/// Seconds in which the tone at `hz` loses 60 dB, from two looks at it.
pub fn t60(x: &[f32], hz: f64, first: f64, second: f64, window: f64) -> f64 {
    let level = |t: f64| db(tone(&x[at(t)..at(t + window)], hz));
    60.0 * (second - first) / (level(first) - level(second)).max(1e-6)
}

/// Middle of the spectrum's power, in Hz.
pub fn brightness(x: &[f32]) -> f64 {
    let (mut sum, mut all) = (0.0, 0.0);
    let mut f = 50.0;
    while f < 14_000.0 {
        // A band per sixth of an octave, by its two quadratures at a few places.
        let p: f64 = (0..4).map(|i| tone(x, f * (f64::from(i) / 24.0).exp2()).powi(2)).sum::<f64>() * f;
        sum += p * f;
        all += p;
        f *= (1.0f64 / 6.0).exp2();
    }
    sum / all.max(1e-30)
}
