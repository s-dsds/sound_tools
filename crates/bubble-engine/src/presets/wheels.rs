//! Funk, gospel and jazz: the big organ and its speaker.

use super::phrases::Phrase::{Ballad, Bass, Comp, Drone, Gospel, Lead};
use super::{list, Preset};
use crate::params::*;

pub(super) fn presets() -> Vec<Preset> {
    let mut all = list("Funk", &[
        ("Funk Comp", Comp, "888000000", &[(PERC_ON, 1.0), (PERC_HARMONIC, 1.0), (VIBRATO, 6.0), (CLICK, 0.55), (DRIVE, 0.35), (VOLUME, 3.1)]),
        ("Dirty Comp", Comp, "888400000", &[(PERC_ON, 1.0), (PERC_VOLUME, 1.0), (CLICK, 0.6), (DRIVE, 0.75), (ROTARY_SPEED, 0.0), (VOLUME, -0.2)]),
        ("Hollow Comp", Comp, "800000888", &[(CLICK, 0.5), (DRIVE, 0.3), (VIBRATO, 4.0), (VOLUME, -0.1)]),
        ("Greasy Lead", Lead, "888800000", &[(PERC_ON, 1.0), (PERC_HARMONIC, 1.0), (ROTARY_SPEED, 2.0), (DRIVE, 0.6), (CLICK, 0.5), (VOLUME, -1.1)]),
        ("Left Hand", Bass, "838000000", &[(ROTARY_SPEED, 1.0), (HIGH_CUT, 2200.0), (CLICK, 0.45), (DRIVE, 0.4), (VOLUME, 2.4)]),
    ]);
    all.extend(list("Gospel", &[
        ("Full Gospel", Gospel, "888888888", &[(DRIVE, 0.35), (VIBRATO, 6.0), (VOLUME, -2.9)]),
        ("Gospel Swell", Gospel, "888000008", &[(VIBRATO, 6.0), (DRIVE, 0.3), (SWELL, 0.8), (VOLUME, -1.7)]),
        ("Shout", Gospel, "888888888", &[(ROTARY_SPEED, 2.0), (DRIVE, 0.65), (DISTANCE, 0.4), (TONE, 0.1), (VOLUME, -5.3)]),
        ("Quiet Prayer", Ballad, "705300000", &[(VIBRATO, 6.0), (CLICK, 0.1), (DRIVE, 0.1), (SWELL, 0.75), (DISTANCE, 1.4), (VOLUME, 5.5)]),
    ]));
    all.extend(list("Jazz", &[
        ("Jazz Trio", Lead, "888000000", &[
            (PERC_ON, 1.0), (PERC_HARMONIC, 1.0), (PERC_VOLUME, 1.0), (VIBRATO, 6.0), (ROTARY_SPEED, 0.0), (DRIVE, 0.12), (VOLUME, 1.8),
        ]),
        ("Late Set", Ballad, "808000000", &[(PERC_ON, 1.0), (PERC_DECAY, 0.0), (PERC_VOLUME, 1.0), (VIBRATO, 3.0), (DRIVE, 0.15), (CLICK, 0.2), (VOLUME, 0.6)]),
        ("Block Chords", Ballad, "888000005", &[(VIBRATO, 6.0), (DRIVE, 0.2), (VOLUME, -1.6)]),
        ("Walking Pedals", Bass, "806000000", &[(CLICK, 0.35), (ROTARY_ON, 0.0), (HIGH_CUT, 1300.0), (DRIVE, 0.2), (RELEASE, 40.0), (VOLUME, 7.6)]),
    ]));
    all.extend(list("Pads", &[
        ("Dark Slow Rotary", Drone, "884200000", &[
            (ATTACK, 650.0), (RELEASE, 1500.0), (HORN_SLOW, 26.0), (DRUM_SLOW, 19.0), (HIGH_CUT, 1500.0), (TONE, -0.35), (DRIVE, 0.4), (CLICK, 0.0),
            (LEAK, 0.5), (VIBRATO, 5.0), (VOLUME, -3.6),
        ]),
        ("Glass Choir", Drone, "004060648", &[(ATTACK, 380.0), (RELEASE, 1400.0), (CLICK, 0.0), (VIBRATO, 6.0), (DISTANCE, 2.0), (DRIVE, 0.1), (VOLUME, -0.5)]),
        ("Drifting Transistors", Drone, "7750", &[
            (REED, 0.3), (ATTACK, 500.0), (RELEASE, 1600.0), (COMBO_DRIFT, 1.0), (COMBO_VIB, 1.0), (COMBO_RATE, 4.2), (COMBO_DEPTH, 8.0),
            (ROTARY_ON, 1.0), (HIGH_CUT, 3500.0), (VOLUME, 1.2),
        ]),
    ]));
    all
}
