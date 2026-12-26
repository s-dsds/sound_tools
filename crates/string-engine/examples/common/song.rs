//! Something for an effect to work on: a few bars of a slow dub, played by the drum synth and by our own
//! instruments without echoes and rooms, as single tracks or together.
#![allow(dead_code)]

use drum_synth::{factory_kit, render as hit, Hit};
use string_engine::{render, Kind, Patch, RenderNote};

/// Tempo of all of them.
pub const BPM: f64 = 76.0;
/// The tracks there are. "mix" is all of them, "snare" a single hard one, "click" one sample.
pub const TRACKS: [&str; 7] = ["mix", "drums", "bass", "skank", "snare", "click", "noise"];

type Sound = [Vec<f32>; 2];

fn frames(seconds: f64, sr: f64) -> usize {
    (seconds * sr) as usize
}

fn add(to: &mut Sound, from: &Sound, at: usize, gain: f32) {
    for (to, from) in to.iter_mut().zip(from) {
        to.iter_mut().skip(at).zip(from).for_each(|(a, b)| *a += gain * b);
    }
}

/// One drop with a busy hat, two bars that repeat.
fn drums(sr: f64, seconds: f64) -> Sound {
    let kit = factory_kit();
    // Sixteenths of two bars, for these pads of the kit.
    let bars: [(usize, f32, &str); 5] = [
        (0, 0.9, "--------X-------|--------X-----x-"),
        (2, 0.7, "--------X-------|--------X-------"),
        (1, 0.5, "---x------x-----|------x---x--x--"),
        (6, 0.35, "X-o-x-o-X-o-x-oo|X-o-x-o-X-o-x---"),
        (10, 0.3, "----------------|--------------x-"),
    ];
    let mut out = [vec![0.0; frames(seconds, sr)], vec![0.0; frames(seconds, sr)]];
    for (pad, gain, steps) in bars {
        let steps: Vec<char> = steps.chars().filter(|c| *c != '|').collect();
        for i in 0..(seconds * BPM / 15.0) as usize {
            let velocity = match steps[i % steps.len()] {
                'X' => 0.95,
                'x' => 0.75,
                'o' => 0.45,
                _ => continue,
            };
            let (l, r) = hit(&kit[pad].1, Hit { velocity, vary: 0.3, seed: (i * 31 + pad) as u32, tune: 0.0 }, sr, 3.0);
            add(&mut out, &[l, r], frames(i as f64 * 15.0 / BPM, sr), gain);
        }
    }
    out
}

/// An instrument with nothing after its amp.
fn dry(kind: Kind) -> Patch {
    ["echo_on", "spring_on", "room_mix"].iter().fold(Patch::init(kind), |p, key| p.with(key, 0.0))
}

fn bass(sr: f64, seconds: f64) -> Sound {
    let line = [(0.0, 33, 1.4), (1.5, 33, 0.4), (2.0, 40, 0.9), (3.0, 38, 0.8), (4.0, 33, 1.9), (6.5, 31, 0.4), (7.0, 32, 0.8)];
    let round = |i: usize| line.map(|(beat, key, beats)| RenderNote::new(beat + 8.0 * i as f64, beats, key, 0.8));
    let notes: Vec<RenderNote> = (0..(seconds * BPM / 480.0).ceil() as usize).flat_map(round).collect();
    render(&dry(Kind::Roots), sr, &notes, BPM, seconds)
}

fn skank(sr: f64, seconds: f64) -> Sound {
    let mut notes = Vec::new();
    for beat in 0..(seconds * BPM / 60.0) as usize {
        let keys: [u8; 3] = if beat % 8 < 4 { [57, 60, 64] } else { [55, 59, 62] };
        notes.extend(keys.map(|key| RenderNote::new(beat as f64 + 0.5, 0.2, key, 0.8)));
    }
    render(&dry(Kind::Offbeat), sr, &notes, BPM, seconds)
}

/// One of [`TRACKS`], with peaks at -6 dB; None: there is no such track.
pub fn track(name: &str, sr: f64, seconds: f64) -> Option<Sound> {
    let mut out: Sound = [vec![0.0; frames(seconds, sr)], vec![0.0; frames(seconds, sr)]];
    match name {
        "mix" => {
            add(&mut out, &drums(sr, seconds), 0, 1.0);
            add(&mut out, &bass(sr, seconds), 0, 0.9);
            add(&mut out, &skank(sr, seconds), 0, 0.7);
        }
        "drums" => out = drums(sr, seconds),
        "bass" => out = bass(sr, seconds),
        "skank" => out = skank(sr, seconds),
        "snare" => {
            let (l, r) = hit(&factory_kit()[2].1, Hit { velocity: 0.95, vary: 0.0, seed: 3, tune: 0.0 }, sr, 3.0);
            add(&mut out, &[l, r], frames(0.1, sr), 1.0);
        }
        "click" => out.iter_mut().for_each(|x| x[frames(0.1, sr)] = 1.0),
        "noise" => {
            let mut seed = 0x9E37_79B9_7F4A_7C15u64;
            for x in out.iter_mut().flatten() {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                *x = (seed >> 40) as f32 / (1u64 << 23) as f32 - 1.0;
            }
        }
        _ => return None,
    }
    let peak = out.iter().flatten().fold(1e-6f32, |p, x| p.max(x.abs()));
    out.iter_mut().flatten().for_each(|x| *x *= 0.5 / peak);
    Some(out)
}
