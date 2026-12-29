//! Measures the factory sounds on their own phrases and prints the table of `src/presets/levels.rs`.
//!
//! Every sound is brought to the same loudness, unless its peaks would come too high: then the
//! peaks decide.

#[path = "../tests/common/loudness.rs"]
mod loudness;

use glass_engine::params::VOLUME;
use glass_engine::{presets, render};

/// LUFS, and the highest peak in dB.
const LOUDNESS: f32 = -15.0;
const PEAK: f32 = -1.5;

fn main() {
    let show = std::env::args().any(|a| a == "--show");
    if !show {
        println!("//! Volumes in dB, measured. Printed by `cargo run --release -p glass-engine --example glass-levels`.\n");
        println!("pub(super) const LEVELS: &[(&str, f32)] = &[");
    }
    for preset in presets::factory() {
        let phrase = &preset.phrase;
        let sound = render(&preset.patch, 48_000.0, &phrase.notes(), phrase.bpm, phrase.seconds());
        let (loud, peak) = (loudness::loudness(&sound), 20.0 * loudness::peak(&sound).max(1e-9).log10());
        if show {
            println!("{:<28} {loud:>6.1} LUFS {peak:>6.1} dB peak, at {:>5.1} dB", preset.patch.name, preset.patch.values[VOLUME]);
        } else {
            let more = (LOUDNESS - loud).min(PEAK - peak);
            println!("    (\"{}\", {:.1}),", preset.patch.name, preset.patch.values[VOLUME] + more);
        }
    }
    if !show {
        println!("];");
    }
}
