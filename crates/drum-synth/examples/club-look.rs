//! What a club sound measures: the bands its model was designed by, levels, lengths, width.
//!
//! cargo run --release -p drum-synth --example club-look -- [part of a name]

#[path = "../tests/club/measure.rs"]
mod measure;

use drum_synth::analysis::*;
use drum_synth::*;
use measure::*;

const BANDS: [f64; 15] = [20., 40., 90., 120., 200., 250., 300., 1000., 2000., 3000., 5000., 8000., 12_000., 16_000., 20_000.];

fn main() {
    let wanted = std::env::args().nth(1).unwrap_or_default().to_lowercase();
    print!("{:<20} {:>5} {:>5} {:>5} {:>5} {:>5} {:>5} |", "", "peak", "lufs", "crest", "-20ms", "side", "low");
    BANDS.windows(2).for_each(|b| print!("{:>6.0}", b[0]));
    println!();
    for (name, sound) in factory_sounds() {
        if sound.model.family() != Family::Club || !name.to_lowercase().contains(&wanted) {
            continue;
        }
        let h = hear(&sound, Hit::default(), 6.0);
        let first = &h.left[..h.left.len().min(4800)];
        let (middle, side) = (powers(&h.middle, 6.0), powers(&h.side, 6.0));
        let whole = powers(&h.left, 0.25);
        print!(
            "{name:<20} {:5.1} {:5.1} {:5.1} {:5.0} {:5.1} {:5.0} |",
            to_db(peak(&h.left).max(peak(&h.right))),
            loudness(&h.left, RATE),
            to_db(peak(first) / rms(first)),
            1e3 * time_to_drop(&h.left, RATE, 20.0).unwrap_or(9.0),
            ratio(within(&side, 2000.0, 24e3), within(&middle, 2000.0, 24e3)),
            ratio(within(&side, 0.0, 300.0), within(&middle, 0.0, 24e3)),
        );
        BANDS.windows(2).for_each(|b| print!("{:6.1}", share(&whole, b[0], b[1])));
        println!();
    }
}
