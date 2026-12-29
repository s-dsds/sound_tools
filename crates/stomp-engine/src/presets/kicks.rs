//! Kicks. Most end by themselves; those for held notes end with their key.

use super::phrases::{FAST, FOUR, HELD, OFF_BEAT, UPTEMPO};
use super::Preset;
use crate::patch::Patch;

/// Round and tonal, the tail a slow vowel.
pub(super) fn hardstyle() -> Patch {
    Patch::init()
        .drops((36.0, 22.0), (14.0, 70.0))
        .punch(14.0, 75.0)
        .stage(1, 30.0, (220.0, 6.0, 0.9), (24.0, "Hard"), 14_000.0)
        .stage(2, 110.0, (650.0, 10.0, 0.8), (20.0, "Hard"), 14_000.0)
        .stage(3, 130.0, (2200.0, 10.0, 0.6), (15.0, "Hard"), 20_000.0)
        .scream(520.0, 900.0, 300.0, 8.0, 2.2)
        .set(&[("sub_level", 0.62), ("sub_harmonics", 0.45), ("tail_low_cut", 95.0), ("shelf", 6.0)])
}

/// Narrow bells that climb.
pub(super) fn raw() -> Patch {
    Patch::init()
        .drops((40.0, 18.0), (16.0, 60.0))
        .punch(18.0, 60.0)
        .stage(1, 30.0, (300.0, 8.0, 1.2), (28.0, "Hard"), 12_000.0)
        .stage(2, 110.0, (950.0, 12.0, 1.1), (20.0, "Hard"), 12_000.0)
        .stage(3, 130.0, (2600.0, 8.0, 0.7), (14.0, "Soft"), 15_000.0)
        .scream(700.0, 1700.0, 260.0, 12.0, 3.5)
        .set(&[("sub_level", 0.58), ("sub_harmonics", 0.45), ("tail_low_cut", 100.0), ("shelf", 2.0)])
}

/// Short falls and a bright tail, for high tempi.
fn frenchcore() -> Patch {
    Patch::init()
        .drops((42.0, 14.0), (12.0, 45.0))
        .punch(16.0, 45.0)
        .stage(1, 35.0, (260.0, 6.0, 1.0), (26.0, "Hard"), 14_000.0)
        .stage(2, 110.0, (1100.0, 12.0, 1.0), (20.0, "Tube"), 14_000.0)
        .stage(3, 130.0, (2800.0, 8.0, 0.7), (14.0, "Soft"), 16_000.0)
        .scream(900.0, 2300.0, 240.0, 11.0, 3.0)
        .set(&[("sub_level", 0.6), ("sub_harmonics", 0.45), ("tail_low_cut", 100.0), ("shelf", 3.0)])
}

pub fn all() -> Vec<Preset> {
    vec![
        hardstyle().named("Hardstyle Anthem").shot(360.0).plays(FOUR),
        hardstyle()
            .named("Hardstyle Tok")
            .drops((48.0, 22.0), (14.0, 55.0))
            .set(&[("click_freq", 2800.0), ("click_level", 0.8), ("release", 40.0)])
            .shot(170.0)
            .plays(OFF_BEAT),
        hardstyle().named("Hardstyle Long").scream(480.0, 1100.0, 520.0, 9.0, 2.4).plays(HELD),
        raw().named("Raw Bite").shot(360.0).plays(FOUR),
        raw().named("Raw Chopped").set(&[("chop_depth", 1.0)]).pick("chop_rate", "1/16").shot(385.0).plays(FOUR),
        raw()
            .named("Raw Metal")
            .stage(2, 110.0, (950.0, 9.0, 1.1), (12.0, "Fold"), 11_000.0)
            .scream(500.0, 1300.0, 280.0, 10.0, 3.0)
            .shot(360.0)
            .plays(FOUR),
        frenchcore().named("Frenchcore Bounce").shot(260.0).plays(FAST),
        frenchcore().named("Frenchcore Riser").set(&[("bend", 12.0), ("bend_start", 80.0), ("bend_time", 220.0)]).shot(290.0).plays(FAST),
        frenchcore().named("Frenchcore Faller").set(&[("bend", -12.0), ("bend_start", 80.0), ("bend_time", 220.0)]).shot(290.0).plays(FAST),
        frenchcore()
            .named("Uptempo Snap")
            .set(&[("stage1_drive", 32.0), ("stage2_drive", 26.0), ("stage3_drive", 20.0), ("punch_drive", 20.0), ("punch_length", 35.0)])
            .shot(180.0)
            .plays(UPTEMPO),
        hardstyle()
            .named("Clean Club Kick")
            .drops((30.0, 20.0), (12.0, 80.0))
            .punch(6.0, 60.0)
            .set(&[("stage1_on", 0.0), ("stage2_on", 0.0), ("stage3_on", 0.0), ("scream_gain", 0.0), ("tail_level", 0.0)])
            .set(&[("sub_level", 0.9), ("sub_harmonics", 0.15), ("click_level", 0.35), ("release", 120.0), ("shelf", 0.0)])
            .shot(180.0)
            .plays(FOUR),
    ]
}
