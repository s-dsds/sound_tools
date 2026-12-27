//! Reggae and dub: between the guitar and the bass, short, warm, never in the way.

use super::phrases::Phrase::{Bass, Bubble, Drone, OneDrop, Shuffle, Stab};
use super::{list, Preset};
use crate::params::*;

pub(super) fn presets() -> Vec<Preset> {
    let mut all = list("Reggae", &[
        ("The Bubble", Bubble, "606400000", &[(LOW_CUT, 190.0), (HIGH_CUT, 4200.0), (CLICK, 0.3), (DRIVE, 0.25), (VOLUME, 11.2)]),
        ("Warm Bubble", Bubble, "808000000", &[(LOW_CUT, 160.0), (HIGH_CUT, 2600.0), (CLICK, 0.2), (VIBRATO, 1.0), (DRIVE, 0.3), (VOLUME, 6.3)]),
        ("Bright Bubble", Bubble, "008640002", &[(LOW_CUT, 260.0), (HIGH_CUT, 6500.0), (CLICK, 0.45), (DRIVE, 0.2), (VOLUME, 8.2)]),
        ("Bubble On Fast Rotors", Bubble, "608500000", &[(LOW_CUT, 200.0), (HIGH_CUT, 4000.0), (ROTARY_SPEED, 2.0), (DRIVE, 0.25), (VOLUME, 7.7)]),
        ("Transistor Bubble", Bubble, "0850", &[(REED, 0.35), (LOW_CUT, 220.0), (HIGH_CUT, 3600.0), (COMBO_VIB, 1.0), (COMBO_DEPTH, 9.0), (VOLUME, 7.5)]),
        ("The Shuffle", Shuffle, "808800000", &[(LOW_CUT, 130.0), (HIGH_CUT, 5200.0), (CLICK, 0.35), (DRIVE, 0.3), (VOLUME, 3.3)]),
        ("Creeping Shuffle", Shuffle, "886600000", &[(LOW_CUT, 110.0), (HIGH_CUT, 3000.0), (VIBRATO, 4.0), (DRIVE, 0.4), (TONE, -0.2), (VOLUME, 0.2)]),
        ("One Drop Chords", OneDrop, "888400000", &[(VIBRATO, 6.0), (CLICK, 0.25), (HIGH_CUT, 5000.0), (VOLUME, -2.0)]),
        ("Roots Verse", OneDrop, "706300001", &[(VIBRATO, 5.0), (CLICK, 0.2), (DRIVE, 0.15), (SWELL, 0.85), (VOLUME, 2.4)]),
    ]);
    all.extend(list("Dub", &[
        ("Dub Pad", Drone, "806400000", &[
            (ATTACK, 260.0), (RELEASE, 1100.0), (VIBRATO, 6.0), (HIGH_CUT, 2300.0), (DRIVE, 0.35), (CLICK, 0.0), (DISTANCE, 1.2), (VOLUME, -1.1),
        ]),
        ("Dub Stab", Stab, "886500000", &[
            (DECAY, 420.0), (SUSTAIN, 0.0), (RELEASE, 160.0), (LOW_CUT, 170.0), (HIGH_CUT, 2800.0), (DRIVE, 0.55), (VOLUME, 3.0),
        ]),
        ("Smoke", Drone, "803000000", &[
            (ATTACK, 420.0), (RELEASE, 1800.0), (LEAK, 0.9), (VIBRATO, 3.0), (HIGH_CUT, 1700.0), (DRIVE, 0.45), (TONE, -0.3), (SPREAD, 170.0), (VOLUME, -2.4),
        ]),
        ("Dub Whistle", OneDrop, "008000006", &[(VIBRATO, 6.0), (ROTARY_SPEED, 2.0), (LOW_CUT, 200.0), (HIGH_CUT, 7000.0), (DRIVE, 0.35), (VOLUME, 0.6)]),
        ("Pedal Weight", Bass, "808000000", &[
            (LEAK, 0.05), (CLICK, 0.1), (ROTARY_ON, 0.0), (HIGH_CUT, 700.0), (DRIVE, 0.45), (RELEASE, 60.0), (VOLUME, 2.2),
        ]),
    ]));
    all
}
