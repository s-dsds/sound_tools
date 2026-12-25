#![allow(dead_code)]
//! Playing the engine frame by frame, and measuring what comes out.

use bass_engine::render::engine;
use bass_engine::{Engine, Patch, Source, Telemetry};

pub const SR: f64 = 48_000.0;
pub const BPM: f64 = 140.0;

#[derive(Clone, Copy, Debug)]
pub enum Do {
    On(u8, f32),
    Off(u8),
    Choke(u8),
    Bend(f32),
    Wheel(f32),
    Pressure(f32),
    Set(usize, f32),
    AllOff,
}

pub fn act(e: &mut Engine, what: Do) {
    match what {
        Do::On(k, v) => e.note_on(k, v),
        Do::Off(k) => e.note_off(k),
        Do::Choke(k) => e.choke(k),
        Do::Bend(v) => e.pitch_bend(v),
        Do::Wheel(v) => e.mod_wheel(v),
        Do::Pressure(v) => e.pressure(v),
        Do::Set(i, v) => e.values[i] = v,
        Do::AllOff => e.all_off(),
    }
}

/// Plays `events` (at frames, sorted) in blocks of the sizes `blocks` goes through, telling the
/// song position before each like a host does. `start` is the beat at frame 0, None for a
/// stopped host.
pub fn play_in(e: &mut Engine, events: &[(usize, Do)], frames: usize, blocks: &[usize], start: Option<f64>) -> [Vec<f32>; 2] {
    let sr = e.sample_rate();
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
        e.transport(BPM, start.map(|b| b + at as f64 * BPM / 60.0 / sr));
        let [l, r] = &mut out;
        e.process(&mut l[at..end], &mut r[at..end]);
        at = end;
    }
    out
}

pub fn play(patch: &Patch, events: &[(usize, Do)], seconds: f64) -> [Vec<f32>; 2] {
    play_in(&mut engine(patch, SR), events, (seconds * SR) as usize, &[256], Some(0.0))
}

/// Plays on and returns the telemetry at the end.
pub fn run(e: &mut Engine, seconds: f64) -> Telemetry {
    let frames = (seconds * e.sample_rate()).round() as usize;
    let (mut l, mut r) = (vec![0.0; frames], vec![0.0; frames]);
    e.process(&mut l, &mut r);
    e.telemetry()
}

pub fn source(t: &Telemetry, s: Source) -> f32 {
    t.sources[s.index()]
}

/// The sine sub alone, past everything: what the engine itself does is all there is to hear.
pub fn bare() -> Patch {
    Patch::named("Bare", "")
        .with("osc1_on", 0.0)
        .with("sub_octave", 0.0)
        .with("master_split", 0.0)
        .with("master_clip", 0.0)
        .with("voice_velocity", 0.0)
}

pub fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|x| f64::from(x * x)).sum::<f64>() / x.len().max(1) as f64).sqrt() as f32
}

pub fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |p, x| p.max(x.abs()))
}

pub fn db(x: f32) -> f32 {
    20.0 * x.max(1e-9).log10()
}

/// Loudest moment of what is above about 4 kHz: a click in a low sine.
pub fn click(x: &[f32]) -> f32 {
    let mut y = x.to_vec();
    let coef = 1.0 - (-std::f32::consts::TAU * 4000.0 / SR as f32).exp();
    for _ in 0..4 {
        let mut low = y.first().copied().unwrap_or(0.0);
        for v in &mut y {
            low += coef * (*v - low);
            *v -= low;
        }
    }
    peak(&y)
}

/// Strength of `hz` in `x`.
pub fn tone(x: &[f32], hz: f64, sample_rate: f64) -> f32 {
    let (mut re, mut im) = (0.0, 0.0);
    for (i, v) in x.iter().enumerate() {
        let (s, c) = (std::f64::consts::TAU * hz * i as f64 / sample_rate).sin_cos();
        re += f64::from(*v) * c;
        im += f64::from(*v) * s;
    }
    (2.0 * (re * re + im * im).sqrt() / x.len() as f64) as f32
}

/// Loudness over time, in windows of `n` frames.
pub fn envelope(x: &[f32], n: usize) -> Vec<f32> {
    x.chunks_exact(n).map(rms).collect()
}

/// Times at which the sound goes up through zero, in seconds.
pub fn crossings(x: &[f32]) -> Vec<f64> {
    x.windows(2)
        .enumerate()
        .filter(|(_, w)| w[0] < 0.0 && w[1] >= 0.0)
        .map(|(i, w)| (i as f64 + f64::from(w[0] / (w[0] - w[1]))) / SR)
        .collect()
}

/// Pitch in keys around `seconds`, from the cycle there.
pub fn key_at(x: &[f32], seconds: f64) -> f64 {
    let c = crossings(x);
    let i = c.iter().position(|&t| t > seconds).expect("a cycle after that time").max(1);
    69.0 + 12.0 * (1.0 / (c[i] - c[i - 1]) / 440.0).log2()
}
