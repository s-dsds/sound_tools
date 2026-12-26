//! Renders the factory sounds and a short groove on every factory kit, for listening.
//!
//! cargo run --release -p drum-synth --example drum-demo [-- OUT_DIR]
//!
//! Writes into target/demo/drum-synth/ (or OUT_DIR):
//! * sounds/NN-name.wav: every factory sound hit at velocity 0.3, 0.6 and 1.0;
//! * all-sounds.wav: the same, one after the other;
//! * groove-NAME.wav: every factory kit playing some bars of what it is made for, every hit varied
//!   a little, with nothing added to the drums.

mod common;
#[path = "common/grooves.rs"]
mod grooves;

use drum_synth::{factory_sounds, kits, render, Hit, Sound, Voice};
use grooves::{Event, CLOSED, CRASH, FLOOR, HIGH, LOW, MID, OPEN, PEDAL, RIDE};
use std::path::{Path, PathBuf};

const RATE: f64 = 48_000.0;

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

    for kit in kits() {
        let (left, right) = play(&kit.sounds.clone().map(|(_, s)| s), &grooves::for_kit(kit.name));
        let file = out.join(format!("groove-{}.wav", kit.name.to_lowercase().replace(' ', "-")));
        common::write_wav(&file, &[&left, &right], RATE).expect("cannot write a groove");
    }
    println!("wrote {}", out.canonicalize().unwrap_or(out).display());
}

fn default_dir() -> PathBuf {
    // target/ of the workspace: two levels up from this crate.
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/demo/drum-synth")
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

fn play(kit: &[Sound; 16], events: &[Event]) -> (Vec<f32>, Vec<f32>) {
    let end = events.last().map_or(0.0, |e| e.at) + 4.0;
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
        while next < events.len() && (events[next].at * RATE) as usize <= frame {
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
        let upto = events.get(next).map_or(frames, |e| ((e.at * RATE) as usize).max(frame + 1));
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
