//! What each key gives, measured: peak, loudness, mean frequency, octave bands, how long. For tuning.
//!
//!     percussion-levels [SOUND]

#[path = "../tests/common/mod.rs"]
mod common;
use common::*;
use drum_synth::analysis;
use percussion_engine::keys::KEYS;

fn main() {
    let patch = std::env::args().nth(1).map_or_else(dry, |name| sound(&name));
    println!("{:22} {:>4} {:>6} {:>6} {:>6} {:>5} | octaves from 63 Hz, dB under the loudest", "", "vel", "peak", "LUFS", "Hz", "-40dB");
    for key in &KEYS {
        for v in [0.25, 0.6, 1.0] {
            let x = play(&patch, 3.0, &[(0.0, key.act, v)]);
            let bands = octaves(&x);
            let top = bands.iter().copied().fold(f32::MIN, f32::max);
            let long = analysis::time_to_drop(&x, SR, 40.0).unwrap_or(9.9);
            let bands: Vec<String> = bands.iter().map(|b| format!("{:4.0}", b - top)).collect();
            println!(
                "{:22} {v:4.2} {:6.1} {:6.1} {:6.0} {long:5.2} | {}",
                key.name,
                analysis::to_db(peak(&x)),
                analysis::loudness(&x[..24_000], SR),
                mean_hz(&x),
                bands.join(" ")
            );
        }
    }
}
