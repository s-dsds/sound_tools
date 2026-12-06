//! CPU cost of each factory sound: renders hits in 128-frame blocks at 48 kHz and reports the
//! time per second of sound while the voice is sounding, as a share of one core.
//!
//! cargo run --release -p drum-synth --example drum-bench

use drum_synth::{factory_sounds, Hit, Voice};
use std::time::Instant;

fn main() {
    const RATE: f64 = 48_000.0;
    const BLOCK: usize = 128;
    let mut voice = Voice::new(RATE);
    println!("{:<18} {:>9} {:>12} {:>10}", "sound", "length", "us/voice-s", "% of core");
    for (name, sound) in factory_sounds() {
        let mut frames = 0usize;
        let mut busy = 0.0f64;
        let mut length = 0.0;
        for round in 0..6 {
            let started = Instant::now();
            voice.start(&sound, Hit { velocity: 1.0, vary: 0.3, seed: round, tune: 0.0 });
            let mut block = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
            let mut n = 0;
            while voice.active() {
                voice.render(&mut block.0, &mut block.1);
                n += BLOCK;
            }
            busy += started.elapsed().as_secs_f64();
            frames += n;
            length = n as f64 / RATE;
        }
        let seconds = frames as f64 / RATE;
        let per_second = busy / seconds;
        println!("{name:<18} {:>8.2}s {:>12.0} {:>9.2}%", length, per_second * 1e6, per_second * 100.0);
    }
    println!("Voice is {} bytes", std::mem::size_of::<Voice>());
}
