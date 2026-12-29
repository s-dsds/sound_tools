//! Playing the pieces and measuring what comes out.
#![allow(dead_code)] // Each test file uses its own part.

use drum_synth::analysis;
use percussion_engine::keys::{key_of, Act};
use percussion_engine::render::engine;
use percussion_engine::{Engine, Note, Patch};

pub const SR: f64 = 48_000.0;

/// What happens at a time in seconds.
#[derive(Clone, Copy)]
pub enum Do {
    Hit(Act, f32),
    Set(usize, f32),
}

pub fn note(act: Act) -> Note {
    Note { key: key_of(act), channel: 0, id: None }
}

pub fn sound(name: &str) -> Patch {
    percussion_engine::factory_patches().into_iter().find(|p| p.name == name).unwrap_or_else(|| panic!("no sound {name}"))
}

/// Everything at its default, without the room.
pub fn dry() -> Patch {
    Patch::init().with("room", 0.0)
}

pub fn go_on(e: &mut Engine, frames: usize, cut: usize, out: &mut [Vec<f32>; 2]) {
    let mut left = frames;
    while left > 0 {
        let n = left.min(cut);
        let at = out[0].len();
        out.iter_mut().for_each(|x| x.resize(at + n, 0.0));
        let [l, r] = out;
        e.process(&mut l[at..], &mut r[at..]);
        left -= n;
    }
}

pub fn play_cut(patch: &Patch, rate: f64, seconds: f64, cut: usize, events: &[(f64, Do)]) -> [Vec<f32>; 2] {
    let mut e = engine(patch, rate);
    let mut out = [vec![], vec![]];
    let end = (seconds * rate) as usize;
    for (at, what) in events {
        let at = ((at * rate).round() as usize).min(end);
        let done = out[0].len();
        go_on(&mut e, at - done, cut, &mut out);
        match *what {
            Do::Hit(act, velocity) => e.note_on(note(act), velocity),
            Do::Set(index, value) => e.set_value(index, value),
        }
    }
    let done = out[0].len();
    go_on(&mut e, end - done, cut, &mut out);
    out
}

pub fn mono([l, r]: &[Vec<f32>; 2]) -> Vec<f32> {
    l.iter().zip(r).map(|(l, r)| 0.5 * (l + r)).collect()
}

/// Strokes at times and velocities, left and right added up.
pub fn play(patch: &Patch, seconds: f64, events: &[(f64, Act, f32)]) -> Vec<f32> {
    let events: Vec<_> = events.iter().map(|(at, act, v)| (*at, Do::Hit(*act, *v))).collect();
    mono(&play_cut(patch, SR, seconds, 512, &events))
}

pub fn span(x: &[f32], from: f64, to: f64) -> &[f32] {
    &x[((from * SR) as usize).min(x.len())..((to * SR) as usize).min(x.len())]
}

/// Power at each step of `SR / 2 / len` Hz.
fn powers(x: &[f32]) -> Vec<f64> {
    let len = x.len().next_power_of_two();
    let mut data: Vec<(f64, f64)> = x.iter().map(|v| (f64::from(*v), 0.0)).collect();
    data.resize(len, (0.0, 0.0));
    analysis::fft(&mut data);
    data[..len / 2].iter().map(|(re, im)| re * re + im * im).collect()
}

fn part(powers: &[f64], low: f64, high: f64) -> f32 {
    let bin = |hz: f64| ((hz / (0.5 * SR) * powers.len() as f64) as usize).min(powers.len());
    powers[bin(low)..bin(high)].iter().sum::<f64>() as f32
}

pub fn energy(x: &[f32], low: f64, high: f64) -> f32 {
    part(&powers(x), low, high)
}

/// A ratio of energies in dB.
pub fn db(ratio: f32) -> f32 {
    10.0 * ratio.max(1e-20).log10()
}

pub fn octaves(x: &[f32]) -> Vec<f32> {
    let powers = powers(x);
    (0..9).map(|i| 62.5 * 2f64.powi(i)).map(|mid| db(part(&powers, mid * 0.707, (mid * 1.414).min(20_000.0)))).collect()
}

/// Seconds in which a band falls by 60 dB, from the first 30 dB of its fall.
pub fn t60(x: &[f32], low: f64, high: f64) -> f64 {
    analysis::t60_of(&analysis::envelope_db(&analysis::band(x, SR, low, high), SR, 0.005), 0.005).unwrap_or(f64::NAN)
}

/// Mean frequency by power.
pub fn mean_hz(x: &[f32]) -> f64 {
    let powers = powers(x);
    let step = 0.5 * SR / powers.len() as f64;
    powers.iter().enumerate().map(|(k, p)| p * k as f64 * step).sum::<f64>() / powers.iter().sum::<f64>()
}

pub fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, v| m.max(v.abs()))
}

/// Two bars of congas and a shaker in sixteenths of `step` seconds.
pub fn groove(step: f64) -> Vec<(f64, Act, f32)> {
    use percussion_engine::keys::{Touch, CONGA, TUMBA};
    let skin = |drum, touch| Act::Skin(drum, touch);
    let bar = [
        (skin(CONGA, Touch::Heel), 0.45),
        (skin(CONGA, Touch::Tip), 0.35),
        (skin(CONGA, Touch::Slap), 0.75),
        (skin(CONGA, Touch::Tip), 0.35),
        (skin(CONGA, Touch::Heel), 0.45),
        (skin(CONGA, Touch::Tip), 0.35),
        (skin(CONGA, Touch::Open), 0.75),
        (skin(CONGA, Touch::Open), 0.65),
        (skin(CONGA, Touch::Heel), 0.45),
        (skin(CONGA, Touch::Tip), 0.35),
        (skin(CONGA, Touch::Slap), 0.8),
        (skin(TUMBA, Touch::Open), 0.7),
        (skin(CONGA, Touch::Heel), 0.45),
        (skin(TUMBA, Touch::Open), 0.6),
        (skin(CONGA, Touch::Open), 0.8),
        (skin(CONGA, Touch::Open), 0.6),
    ];
    let mut out = vec![];
    for i in 0..32 {
        let t = i as f64 * step;
        out.push((t, bar[i % 16].0, bar[i % 16].1));
        out.push((t, if i % 2 == 0 { Act::ShakerForward } else { Act::ShakerBack }, if i % 4 == 0 { 0.8 } else { 0.45 }));
    }
    out
}
