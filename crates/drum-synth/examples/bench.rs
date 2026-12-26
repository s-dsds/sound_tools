//! CPU cost of each factory sound: renders hits in 128-frame blocks at 48 kHz and reports the
//! time per second of sound while the voice is sounding, as a share of one core.
//!
//! cargo run --release -p drum-synth --example drum-bench [-- NAME …]
//!
//! With names, only those sounds. The figures are those of the quickest of some rounds, so that other
//! work on the machine disturbs them less: of the whole hit (3 s of it at most), of its first 0.3 s,
//! when a cymbal has the most to do, and how long starting it takes.

use drum_synth::{factory_sounds, Hit, Voice};
use std::time::Instant;

fn main() {
    const RATE: f64 = 48_000.0;
    const BLOCK: usize = 128;
    let mut voice = Voice::new(RATE);
    let wanted: Vec<String> = std::env::args().skip(1).collect();
    println!("{:<18} {:>9} {:>10} {:>10} {:>9}", "sound", "length", "% of core", "first 0.3", "start us");
    for (name, sound) in factory_sounds() {
        if !wanted.is_empty() && !wanted.iter().any(|w| w == name) {
            continue;
        }
        let (mut best, mut first, mut start, mut length) = (f64::MAX, f64::MAX, f64::MAX, 0.0);
        for round in 0..30 {
            // The same hit every time, so that rounds can be compared.
            let began = Instant::now();
            voice.start(&sound, Hit { velocity: 1.0, vary: 0.3, seed: 1, tune: 0.0 });
            let started = began.elapsed().as_secs_f64();
            let mut block = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
            let mut n = 0;
            while voice.active() && n < 3 * RATE as usize {
                voice.render(&mut block.0, &mut block.1);
                n += BLOCK;
                if n / BLOCK == 112 {
                    first = first.min(began.elapsed().as_secs_f64() / 0.3);
                }
            }
            length = n as f64 / RATE;
            best = best.min(began.elapsed().as_secs_f64() / length);
            if round > 0 {
                start = start.min(started);
            }
        }
        let first = if first == f64::MAX { best } else { first };
        println!("{name:<18} {:>8.2}s {:>9.2}% {:>9.2}% {:>9.0}", length, best * 100.0, first * 100.0, start * 1e6);
    }
    println!("Voice is {} bytes", std::mem::size_of::<Voice>());
}
