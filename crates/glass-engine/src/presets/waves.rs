//! What is held: brass, pads and a flute.

use super::phrases::{BRASS, PAD, TUNE};
use super::{new, Preset};
use crate::patch::Patch;

/// Two stacks of three, all on the key, a little apart: a wave that opens as brass does.
fn brass(name: &str, apart: f32) -> Patch {
    new(name, "Two threes")
        .heard(1, 1.0, 0.0, 0.35)
        .heard(4, 1.0, -1.0, 0.35)
        .each(&[1, 2, 3], "fine", -apart)
        .each(&[4, 5, 6], "fine", apart)
        .each(&[2, 5], "high", -1.0)
        .each(&[3, 6], "high", -2.0)
        .op(1, &[("pan", -0.7)])
        .op(4, &[("pan", 0.7)])
}

pub fn all() -> Vec<Preset> {
    vec![
        brass("Bright Evening Brass", 6.0)
            .bends(2, 1.0, 3.2, 0.36)
            .bends(5, 1.0, 3.1, 0.36)
            .bends(3, 1.0, 1.3, 0.45)
            .bends(6, 1.0, 1.2, 0.45)
            .falls(&[1, 4], (18.0, 1500.0, 0.75, 9000.0, 0.7, 230.0))
            // To half the bending while the key is held.
            .falls(&[2, 5], (45.0, 1700.0, 0.6, 9000.0, 0.54, 260.0))
            .falls(&[3, 6], (38.0, 1200.0, 0.5, 9000.0, 0.45, 200.0))
            .set(&[("feedback", 0.35), ("vibrato_speed", 5.0), ("vibrato", 5.0), ("vibrato_delay", 500.0), ("key_pan", 0.2)])
            .plays(BRASS),
        brass("Soft Brass Pad", 5.0)
            .bends(2, 1.0, 2.6, 0.38)
            .bends(5, 1.0, 2.5, 0.38)
            .bends(3, 1.0, 0.9, 0.45)
            .bends(6, 1.0, 0.9, 0.45)
            .falls(&[1, 4], (190.0, 6000.0, 0.85, 9000.0, 0.8, 900.0))
            .falls(&[2, 5], (420.0, 6000.0, 0.7, 12_000.0, 0.55, 800.0))
            .falls(&[3, 6], (500.0, 5000.0, 0.6, 12_000.0, 0.45, 700.0))
            .set(&[("cutoff", 6500.0), ("vibrato", 3.0), ("vibrato_delay", 900.0)])
            .plays(PAD),
        new("Glass Pad", "Three pairs")
            .heard(1, 1.0, 0.0, 0.3)
            .bends(2, 1.0, 1.3, 0.4)
            .heard(3, 2.0, -5.0, 0.35)
            .bends(4, 3.0, 1.4, 0.45)
            .heard(5, 1.0, -7.0, 0.35)
            .bends(6, 7.0, 0.8, 0.5)
            .op(1, &[("fine", -3.0)])
            .op(2, &[("fine", -3.0)])
            .each(&[5, 6], "fine", 5.0)
            .falls(&[1, 2, 5], (700.0, 9000.0, 0.8, 15_000.0, 0.7, 1400.0))
            .falls(&[3], (1100.0, 9000.0, 0.8, 15_000.0, 0.7, 1700.0))
            .falls(&[4, 6], (1600.0, 7000.0, 0.6, 15_000.0, 0.4, 1400.0))
            .each(&[4, 6], "high", -2.0)
            .set(&[("unison", 2.0), ("unison_detune", 11.0), ("key_pan", 0.2)])
            .plays(PAD),
        new("Flute Line", "Two pairs, two sines")
            .heard(1, 1.0, 0.0, 0.3)
            .bends(2, 1.0, 1.0, 0.45)
            .heard(3, 2.0, -11.0, 0.5)
            .bends(4, 1.0, 0.9, 0.5)
            .heard(5, 3.0, -18.0, 0.6)
            // The mouth finds the note: a short overtone while the tube begins to speak.
            .heard(6, 3.01, -24.0, 0.7)
            .falls(&[1, 2], (62.0, 3000.0, 0.85, 9000.0, 0.8, 170.0))
            .falls(&[3, 4, 5], (90.0, 3000.0, 0.7, 9000.0, 0.65, 130.0))
            .falls(&[6], (14.0, 170.0, 0.0, 170.0, 0.0, 60.0))
            .each(&[2, 3, 4, 5], "high", -3.0)
            .set(&[("vibrato_speed", 5.1), ("vibrato", 13.0), ("vibrato_delay", 380.0), ("tremolo", 0.0)])
            .plays(TUNE),
    ]
}
