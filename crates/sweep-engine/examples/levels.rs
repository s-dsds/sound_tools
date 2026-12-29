//! Measures the factory sounds on their own phrases and prints the table of `src/presets/levels.rs`.
//!
//! Every sound is brought to the same loudness, unless its peaks would come too high: then the
//! peaks decide.

#[path = "../tests/common/loudness.rs"]
mod loudness;

use sweep_engine::params::VOLUME;
use sweep_engine::{presets, render};

/// LUFS, and the highest peak in dB.
const LOUDNESS: f32 = -14.0;
const PEAK: f32 = -1.2;

fn main() {
    let show = std::env::args().any(|a| a == "--show");
    if !show {
        println!("//! Volumes in dB, measured. Printed by `cargo run --release -p sweep-engine --example sweep-levels`.\n");
        println!("pub(super) const LEVELS: &[(&str, f32)] = &[");
    }
    for preset in presets::factory() {
        let phrase = &preset.phrase;
        let sound = render(&preset.patch, 48_000.0, &phrase.notes(), phrase.bpm, phrase.seconds());
        let (loud, peak) = (loudness::loudness(&sound), 20.0 * loudness::peak(&sound).max(1e-9).log10());
        if show {
            let volume = preset.patch.values[VOLUME];
            let ceiling = peak - volume;
            println!("{:<16} {loud:>6.1} LUFS {peak:>6.1} dB peak, {ceiling:>6.1} dB of it at the ceiling, at {volume:>5.1} dB", preset.patch.name);
        } else {
            let more = (LOUDNESS - loud).min(PEAK - peak);
            println!("    (\"{}\", {:.1}),", preset.patch.name, preset.patch.values[VOLUME] + more);
        }
    }
    if !show {
        println!("];");
    }
}
