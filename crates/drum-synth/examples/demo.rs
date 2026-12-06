//! Renders the factory sounds and a short groove on the default kit, for listening.
//!
//! cargo run --release -p drum-synth --example drum-demo [-- OUT_DIR]
//!
//! Writes into target/demo/drum-synth/ (or OUT_DIR):
//! * sounds/NN-name.wav: every factory sound hit at velocity 0.3, 0.6 and 1.0;
//! * all-sounds.wav: the same, one after the other;
//! * groove.wav: eight bars of a 136 bpm breakbeat on the default kit, with ghost notes, open
//!   hats choked by the closed hat, a tom fill and a crash, every hit varied a little.

mod common;

use drum_synth::{factory_kit, factory_sounds, render, Hit, Sound, Voice};
use std::path::{Path, PathBuf};

const RATE: f64 = 48_000.0;

// Pads of the default kit.
const KICK: usize = 0;
const SNARE: usize = 2;
const FLOOR: usize = 5;
const CLOSED: usize = 6;
const PEDAL: usize = 8;
const LOW: usize = 9;
const OPEN: usize = 10;
const MID: usize = 11;
const CRASH: usize = 13;
const HIGH: usize = 14;
const RIDE: usize = 15;

fn main() {
    let out = std::env::args().nth(1).map(PathBuf::from).unwrap_or_else(default_dir);
    let sounds_dir = out.join("sounds");
    std::fs::create_dir_all(&sounds_dir).expect("cannot create the output directory");

    let gap = vec![0.0f32; (0.25 * RATE) as usize];
    let mut all = vec![];
    for (k, (name, sound)) in factory_sounds().into_iter().enumerate() {
        let mut take = vec![];
        for velocity in [0.3, 0.6, 1.0] {
            let (hit, _) = render(&sound, Hit { velocity, ..Hit::default() }, RATE, 12.0);
            take.extend_from_slice(&hit);
            take.extend_from_slice(&gap);
        }
        let file = sounds_dir.join(format!("{:02}-{}.wav", k + 1, name.to_lowercase().replace(' ', "-")));
        common::write_wav(&file, &[&take], RATE).expect("cannot write a sound");
        all.extend_from_slice(&take);
        all.extend_from_slice(&gap);
    }
    common::write_wav(&out.join("all-sounds.wav"), &[&all], RATE).expect("cannot write all-sounds.wav");

    let (left, right) = groove(&factory_kit().map(|(_, s)| s));
    common::write_wav(&out.join("groove.wav"), &[&left, &right], RATE).expect("cannot write groove.wav");
    println!("wrote {}", out.canonicalize().unwrap_or(out).display());
}

fn default_dir() -> PathBuf {
    // target/ of the workspace: two levels up from this crate.
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/demo/drum-synth")
}

/// One hit: when (in sixteenths from the start), which pad, how hard.
struct Event {
    step: f64,
    pad: usize,
    velocity: f32,
}

/// Eight bars: four of a breakbeat on the hats, three on the ride, one with a tom fill, then a
/// crash on the next downbeat left to ring.
fn pattern() -> Vec<Event> {
    let mut events = vec![];
    let mut add = |bar: usize, step: f64, pad: usize, velocity: f32| {
        events.push(Event { step: (bar * 16) as f64 + step, pad, velocity });
    };
    // Kick and snare of a two-bar phrase; capitals are accents, lowercase ghost notes.
    let kick_a = "K.K.......KK....";
    let snare_a = "....S..g.g..S..g";
    let kick_b = "K.K.......K..K..";
    let snare_b = ".g..S..g.g..S.gs";
    for bar in 0..7 {
        let (kick, snare) = if bar % 2 == 0 { (kick_a, snare_a) } else { (kick_b, snare_b) };
        for (step, (k, s)) in kick.chars().zip(snare.chars()).enumerate() {
            let step = step as f64;
            if k == 'K' {
                add(bar, step, KICK, if step % 4.0 == 0.0 { 1.0 } else { 0.85 });
            }
            match s {
                'S' => add(bar, step, SNARE, 1.0),
                's' => add(bar, step, SNARE, 0.6),
                'g' => add(bar, step, SNARE, 0.28),
                _ => {}
            }
        }
        if bar < 4 {
            // Eighth notes on the hats, accented on the beat, with a sixteenth pickup; every other
            // bar an open hat on the last "and", choked by the next closed hat.
            for eighth in 0..8 {
                let step = eighth as f64 * 2.0;
                if eighth == 7 && bar % 2 == 1 {
                    add(bar, step, OPEN, 0.8);
                    continue;
                }
                let velocity = if eighth % 2 == 0 { 0.8 } else { 0.5 };
                add(bar, step, CLOSED, velocity);
                if eighth == 5 {
                    add(bar, step + 1.0, CLOSED, 0.3);
                }
            }
        } else {
            // The ride, with the pedal hat on 2 and 4.
            for quarter in 0..4 {
                let step = quarter as f64 * 4.0;
                add(bar, step, RIDE, 0.75);
                add(bar, step + 2.0, RIDE, 0.55);
                add(bar, step + 3.0, RIDE, 0.45);
                if quarter % 2 == 1 {
                    add(bar, step, PEDAL, 0.7);
                }
            }
        }
    }
    // Bar 8: a beat of groove, then the fill around the toms.
    add(7, 0.0, KICK, 1.0);
    add(7, 0.0, CLOSED, 0.7);
    add(7, 2.0, CLOSED, 0.5);
    add(7, 4.0, SNARE, 1.0);
    add(7, 6.0, SNARE, 0.4);
    add(7, 7.0, SNARE, 0.5);
    let fill = [(8.0, HIGH, 0.9), (9.0, HIGH, 0.6), (10.0, MID, 0.85), (11.0, MID, 0.6), (12.0, LOW, 0.9), (13.0, LOW, 0.65), (14.0, FLOOR, 0.95), (15.0, FLOOR, 0.8)];
    for (step, pad, velocity) in fill {
        add(7, step, pad, velocity);
    }
    add(7, 14.0, KICK, 0.8);
    add(8, 0.0, CRASH, 1.0);
    add(8, 0.0, KICK, 1.0);
    events.sort_by(|a, b| a.step.total_cmp(&b.step));
    events
}

/// Where each pad sits from left (-1) to right (1), from the drummer's seat: hats left, floor
/// tom and ride right.
fn pan(pad: usize) -> f32 {
    match pad {
        CLOSED | PEDAL | OPEN => -0.45,
        HIGH => -0.25,
        MID => -0.05,
        LOW => 0.2,
        FLOOR => 0.45,
        CRASH => -0.35,
        RIDE => 0.5,
        _ => 0.0,
    }
}

fn groove(kit: &[Sound; 16]) -> (Vec<f32>, Vec<f32>) {
    let bpm = 136.0;
    let sixteenth = 60.0 / bpm / 4.0;
    let events = pattern();
    let end = events.last().map_or(0.0, |e| e.step * sixteenth) + 4.0;
    let frames = (end * RATE) as usize;
    let (mut left, mut right) = (vec![0.0f32; frames], vec![0.0f32; frames]);

    // Two voices per pad, taking turns, so a hit rings on under the next one for a moment.
    let mut voices: Vec<[Voice; 2]> = (0..16).map(|_| [Voice::new(RATE), Voice::new(RATE)]).collect();
    let mut turn = [0usize; 16];
    let mut next = 0;
    let mut seed = 1u32;
    let (mut l, mut r) = ([0.0f32; 64], [0.0f32; 64]);
    let mut frame = 0;
    while frame < frames {
        while next < events.len() && (events[next].step * sixteenth * RATE) as usize <= frame {
            let e = &events[next];
            next += 1;
            // Every hit a little different, as a drummer's are.
            seed = seed.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
            let hit = Hit { velocity: e.velocity, vary: 0.3, seed, tune: 0.0 };
            if matches!(e.pad, CLOSED | PEDAL) {
                for v in &mut voices[OPEN] {
                    v.choke(0.04);
                }
            }
            let old = turn[e.pad];
            voices[e.pad][old].choke(0.08);
            turn[e.pad] = 1 - old;
            voices[e.pad][1 - old].start(&kit[e.pad], hit);
        }
        let upto = events.get(next).map_or(frames, |e| ((e.step * sixteenth * RATE) as usize).max(frame + 1));
        let n = (upto - frame).min(64).min(frames - frame);
        for (pad, pair) in voices.iter_mut().enumerate() {
            let p = pan(pad);
            let (gl, gr) = ((1.0 - p).sqrt() * 0.6, (1.0 + p).sqrt() * 0.6);
            for v in pair.iter_mut().filter(|v| v.active()) {
                v.render(&mut l[..n], &mut r[..n]);
                for i in 0..n {
                    left[frame + i] += l[i] * gl;
                    right[frame + i] += r[i] * gr;
                }
            }
        }
        frame += n;
    }
    // Leave headroom rather than clip.
    let top = left.iter().chain(&right).fold(0.0f32, |m, v| m.max(v.abs()));
    if top > 0.95 {
        for v in left.iter_mut().chain(right.iter_mut()) {
            *v *= 0.95 / top;
        }
    }
    (left, right)
}
