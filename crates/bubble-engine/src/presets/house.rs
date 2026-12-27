//! Early house, garage and rave: the organ as a hard short thing.

use super::phrases::Phrase::{Drone, HouseBass, Stab};
use super::{list, Preset};
use crate::params::*;

pub(super) fn presets() -> Vec<Preset> {
    list("House & Rave", &[
        ("Hard Organ Bass", HouseBass, "808000000", &[
            (PERC_ON, 1.0), (PERC_EVERY, 1.0), (PERC_HARMONIC, 1.0), (PERC_AMOUNT, 1.6), (DECAY, 260.0), (SUSTAIN, 0.35), (RELEASE, 30.0),
            (CLICK, 0.8), (LEAK, 0.0), (DRIVE, 0.45), (ROTARY_ON, 0.0), (VOLUME, 5.1),
        ]),
        ("Deep House Bass", HouseBass, "808300000", &[
            (PERC_ON, 1.0), (PERC_EVERY, 1.0), (PERC_AMOUNT, 1.2), (DECAY, 340.0), (SUSTAIN, 0.2), (RELEASE, 50.0), (CLICK, 0.5), (LEAK, 0.0),
            (DRIVE, 0.25), (HIGH_CUT, 2400.0), (ROTARY_ON, 0.0), (VOLUME, 9.2),
        ]),
        ("Rave Chord Stab", Stab, "888808008", &[
            (DECAY, 300.0), (SUSTAIN, 0.0), (RELEASE, 90.0), (CLICK, 0.9), (DRIVE, 0.6), (TONE, 0.2), (LOW_CUT, 120.0), (ROTARY_ON, 0.0), (VOLUME, -0.5),
        ]),
        ("Garage Chords", Stab, "608600000", &[
            (PERC_ON, 1.0), (PERC_EVERY, 1.0), (PERC_AMOUNT, 1.8), (DECAY, 500.0), (SUSTAIN, 0.25), (RELEASE, 70.0), (CLICK, 0.6), (LEAK, 0.0),
            (DRIVE, 0.2), (LOW_CUT, 140.0), (ROTARY_ON, 0.0), (VOLUME, 1.7),
        ]),
        ("Hardcore Stab", Stab, "8888", &[
            (REED, 1.0), (DECAY, 220.0), (SUSTAIN, 0.0), (RELEASE, 80.0), (CLICK, 1.0), (DRIVE, 0.85), (TONE, 0.25), (COMBO_DRIFT, 0.8), (VOLUME, -3.5),
        ]),
        ("Warehouse Pad", Drone, "886805000", &[
            (ATTACK, 120.0), (RELEASE, 700.0), (ROTARY_SPEED, 2.0), (DISTANCE, 1.6), (DRIVE, 0.3), (HIGH_CUT, 6000.0), (VOLUME, -1.3),
        ]),
    ])
}
