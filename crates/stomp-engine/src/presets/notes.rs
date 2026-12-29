//! Tails without their kick: basses, and tails that play a tune.

use super::kicks::{hardstyle, raw};
use super::phrases::{BASS, REVERSE, TUNE};
use super::Preset;
use crate::patch::Patch;

/// No kick at the front, and in tune from the start.
fn plain(patch: Patch) -> Patch {
    patch.set(&[("drop1", 0.0), ("drop2", 0.0), ("punch_level", 0.0), ("click_level", 0.0)])
}

pub fn basses() -> Vec<Preset> {
    vec![
        plain(hardstyle())
            .named("Reverse Bass")
            .stage(1, 30.0, (220.0, 6.0, 0.9), (14.0, "Soft"), 9000.0)
            .stage(2, 90.0, (500.0, 8.0, 0.8), (14.0, "Soft"), 9000.0)
            .stage(3, 110.0, (1500.0, 5.0, 0.6), (8.0, "Soft"), 9000.0)
            .scream(400.0, 700.0, 250.0, 6.0, 1.8)
            .set(&[("swell", 130.0), ("release", 12.0), ("shelf", 0.0)])
            .plays(REVERSE),
        plain(hardstyle()).named("Tail Bass").pick("tied", "Slide").set(&[("glide", 60.0), ("width", 0.4)]).plays(BASS),
        plain(hardstyle())
            .named("Sub Only")
            .set(&[("tail_level", 0.0), ("sub_level", 0.9), ("sub_harmonics", 0.25), ("release", 20.0), ("shelf", 0.0)])
            .plays(BASS),
    ]
}

pub fn melody() -> Vec<Preset> {
    vec![
        hardstyle()
            .named("Kick Lead")
            .set(&[("punch_level", 0.3), ("punch_length", 30.0), ("click_level", 0.25), ("drop2", 0.0), ("glide", 50.0), ("width", 0.5)])
            .scream(1200.0, 1800.0, 260.0, 9.0, 2.5)
            .plays(TUNE),
        raw().named("Piep Tail").scream(1400.0, 3200.0, 320.0, 20.0, 9.0).set(&[("glide", 30.0)]).plays(TUNE),
    ]
}
