//! Playing the kit and measuring what comes out.
#![allow(dead_code)] // Each test file uses its own part.

use drum_synth::analysis;
use drummer_engine::keys::{key_of, Act};
use drummer_engine::mics::MICS;
use drummer_engine::render::engine;
use drummer_engine::{Engine, Note, Patch, Who};

pub const SR: f64 = 48_000.0;

/// What happens at a time in seconds.
#[derive(Clone, Copy)]
pub enum Do {
    Hit(Act, f32),
    Off(Act),
    Set(usize, f32),
}

pub fn note(act: Act) -> Note {
    Note { key: key_of(act), channel: 0, id: None }
}

pub fn kit(name: &str) -> Patch {
    drummer_engine::factory_patches().into_iter().find(|p| p.name == name).unwrap_or_else(|| panic!("no kit {name}"))
}

/// The main mix (0) and each microphone (1 to 6), left and right.
pub struct Heard(pub Vec<[Vec<f32>; 2]>);

impl Heard {
    /// Left and right of an output added up.
    pub fn mono(&self, out: usize) -> Vec<f32> {
        self.0[out][0].iter().zip(&self.0[out][1]).map(|(l, r)| 0.5 * (l + r)).collect()
    }
}

/// Lets an engine go on for `frames`, `cut` at a time.
pub fn go_on(e: &mut Engine, frames: usize, cut: usize, out: &mut Heard) {
    let mut left = frames;
    while left > 0 {
        let n = left.min(cut);
        let mut all = vec![[vec![0.0f32; n], vec![0.0f32; n]]; 1 + MICS];
        let (main, mics) = all.split_at_mut(1);
        let mut mics = mics.iter_mut();
        let mut direct: [[&mut [f32]; 2]; MICS] = std::array::from_fn(|_| {
            let [l, r] = mics.next().unwrap();
            [&mut l[..], &mut r[..]]
        });
        let [l, r] = &mut main[0];
        e.process_with(l, r, Some(&mut direct));
        for (to, x) in out.0.iter_mut().zip(all) {
            for (to, x) in to.iter_mut().zip(x) {
                to.extend(x);
            }
        }
        left -= n;
    }
}

pub fn play_cut(patch: &Patch, rate: f64, seconds: f64, cut: usize, events: &[(f64, Do)]) -> Heard {
    let mut e = engine(&patch.clone().with("direct", 1.0), rate);
    let mut out = Heard(vec![[vec![], vec![]]; 1 + MICS]);
    let mut done = 0;
    let end = (seconds * rate) as usize;
    for (at, what) in events {
        let at = ((at * rate).round() as usize).min(end);
        go_on(&mut e, at - done, cut, &mut out);
        done = at;
        match *what {
            Do::Hit(act, velocity) => e.note_on(note(act), velocity),
            Do::Off(act) => e.note_off(Who::key(key_of(act))),
            Do::Set(index, value) => e.set_value(index, value),
        }
    }
    go_on(&mut e, end - done, cut, &mut out);
    out
}

pub fn play(patch: &Patch, seconds: f64, events: &[(f64, Do)]) -> Heard {
    play_cut(patch, SR, seconds, 512, events)
}

pub fn span(x: &[f32], from: f64, to: f64) -> &[f32] {
    &x[((from * SR) as usize).min(x.len())..((to * SR) as usize).min(x.len())]
}

pub fn energy(x: &[f32], low: f64, high: f64) -> f32 {
    analysis::band(x, SR, low, high).iter().map(|v| v * v).sum()
}

/// A ratio of energies in dB.
pub fn db(ratio: f32) -> f32 {
    10.0 * ratio.max(1e-20).log10()
}

pub fn octaves(x: &[f32]) -> Vec<f32> {
    (0..9).map(|i| 62.5 * 2f64.powi(i)).map(|mid| db(energy(x, mid * 0.707, (mid * 1.414).min(20_000.0)))).collect()
}

/// Seconds in which a band falls by 60 dB, from the first 30 dB of its fall.
pub fn t60(x: &[f32], low: f64, high: f64) -> f64 {
    analysis::t60_of(&analysis::envelope_db(&analysis::band(x, SR, low, high), SR, 0.005), 0.005).unwrap_or(f64::NAN)
}

/// Mean frequency by power.
pub fn mean_hz(x: &[f32]) -> f64 {
    let len = x.len().next_power_of_two();
    let mut data: Vec<(f64, f64)> = x.iter().map(|v| (f64::from(*v), 0.0)).collect();
    data.resize(len, (0.0, 0.0));
    analysis::fft(&mut data);
    let (mut top, mut all) = (0.0, 0.0);
    for (k, (re, im)) in data[..len / 2].iter().enumerate().skip(1) {
        let p = re * re + im * im;
        top += p * k as f64 * SR / len as f64;
        all += p;
    }
    top / all
}

/// Two bars at 104 a minute with everything a drummer does in them.
pub fn groove() -> Vec<(f64, Do)> {
    let s = 60.0 / 104.0 / 4.0;
    let mut out = vec![];
    for bar in 0..2 {
        for i in 0..16 {
            let t = (bar * 16 + i) as f64 * s;
            if [0, 7, 10].contains(&i) {
                out.push((t, Do::Hit(Act::Kick, if i == 0 { 0.95 } else { 0.75 })));
            }
            match i {
                4 | 12 => out.push((t, Do::Hit(Act::Snare, 0.9))),
                2 | 6 | 9 | 15 => out.push((t, Do::Hit(Act::Snare, 0.22))),
                _ => {}
            }
            let v = [0.75, 0.35, 0.55, 0.38][i % 4];
            out.push((t, Do::Hit(if bar == 1 && i == 14 { Act::HatOpen } else { Act::Hat }, v)));
        }
    }
    out
}

/// The same with a ride, toms and crashes on top.
pub fn busy() -> Vec<(f64, Do)> {
    let mut out = groove();
    for i in 0..16 {
        let t = f64::from(i) * 0.2885;
        out.push((t, Do::Hit(Act::Ride, 0.7)));
        out.push((t + 0.144, Do::Hit(Act::Tom(i as u8 % 4), 0.7)));
        if i % 8 == 0 {
            out.push((t, Do::Hit(Act::Crash(i as u8 / 8), 0.9)));
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}
