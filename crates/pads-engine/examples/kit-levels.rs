//! How loud each drum of the ready-made kits is, to set their levels by: the peak, the loudness (as
//! hearing weights it), how much softer a stroke at 40 percent is, how long the drum takes to fall
//! by 40 dB, and the middle of its spectrum. The room, the glue and the grit are off, so that it is
//! the drum that is measured.
//!
//! cargo run --release -p pads-engine --example kit-levels -- [kit]

use drum_synth::analysis::{centroid, loudness, onset, peak, time_to_drop, to_db};
use pads_engine::{kits, Controls, Engine, BANK_PADS};
use std::sync::Arc;

const RATE: f64 = 48_000.0;
const BLOCK: usize = 256;

/// One stroke from silence, both sides one after the other.
fn stroke(e: &mut Engine, pad: usize, velocity: f32) -> [Vec<f32>; 2] {
    e.reset();
    e.note_on(pad, velocity);
    let mut out = [Vec::new(), Vec::new()];
    for _ in 0..(3.0 * RATE) as usize / BLOCK {
        e.process(BLOCK);
        let (l, r) = e.bus(0);
        out[0].extend_from_slice(&l[..BLOCK]);
        out[1].extend_from_slice(&r[..BLOCK]);
    }
    out
}

fn main() {
    let wanted = std::env::args().nth(1).unwrap_or_default().to_lowercase();
    for kit in kits::kits().into_iter().filter(|k| k.name.to_lowercase().contains(&wanted)) {
        println!("\n{}\n  {:<14} {:>7} {:>7} {:>7} {:>8} {:>8}", kit.name, "", "peak", "loud", "soft", "-40 dB", "middle");
        let mut e = Engine::new(RATE, BLOCK);
        e.controls = Controls { volume: 1.0, room: 0.0, humanize: 0.0, ..Controls::default() };
        drop(e.set_kit(Arc::new(kit.kit)));
        for (pad, name) in kit.pads.iter().enumerate().take(BANK_PADS) {
            // Of both sides together.
            let loud = |s: &[Vec<f32>; 2]| 10.0 * s.iter().map(|x| 10f32.powf(loudness(x, RATE) / 10.0)).sum::<f32>().log10();
            let (hard, soft) = (stroke(&mut e, pad, 0.9), stroke(&mut e, pad, 0.4));
            let side = if peak(&hard[0]) >= peak(&hard[1]) { &hard[0] } else { &hard[1] };
            let falls = time_to_drop(side, RATE, 40.0).map_or("-".into(), |t| format!("{t:.2} s"));
            let middle = centroid(side, RATE, onset(side), 8192);
            println!("  {name:<14} {:7.1} {:7.1} {:7.1} {falls:>8} {middle:5.0} Hz", to_db(peak(side)), loud(&hard), loud(&soft) - loud(&hard));
        }
    }
}
