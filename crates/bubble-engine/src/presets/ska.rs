//! Ska, two-tone and garage: the transistor organ, thin, quick and cheeky.

use super::phrases::Phrase::{Comp, Drone, Lead, Skank};
use super::{list, Preset};
use crate::params::*;

pub(super) fn presets() -> Vec<Preset> {
    list("Ska", &[
        ("Ska Stabs", Skank, "0865", &[(REED, 0.85), (LOW_CUT, 200.0), (CLICK, 0.4), (VOLUME, 5.1)]),
        ("Two-Tone Lead", Lead, "0486", &[(REED, 1.0), (COMBO_VIB, 1.0), (COMBO_DEPTH, 18.0), (DRIVE, 0.25), (VOLUME, 2.0)]),
        ("Two-Tone Chords", Skank, "4848", &[(REED, 0.75), (COMBO_VIB, 1.0), (COMBO_DEPTH, 12.0), (LOW_CUT, 150.0), (VOLUME, 3.3)]),
        ("Upstroke Wheels", Skank, "888000000", &[(PERC_ON, 1.0), (PERC_EVERY, 1.0), (PERC_HARMONIC, 1.0), (LOW_CUT, 160.0), (CLICK, 0.6), (VOLUME, 6.7)]),
        ("Garage Buzz", Comp, "8867", &[(REED, 1.0), (DRIVE, 0.7), (TONE, 0.15), (COMBO_VIB, 1.0), (COMBO_DEPTH, 22.0), (VOLUME, -1.1)]),
        ("Sixties Flute", Lead, "0840", &[(REED, 0.05), (COMBO_VIB, 1.0), (COMBO_DEPTH, 20.0), (COMBO_RATE, 6.8), (VOLUME, 6.0)]),
        ("Beach Party", Comp, "6886", &[(REED, 0.65), (COMBO_VIB, 1.0), (COMBO_DEPTH, 30.0), (COMBO_RATE, 7.2), (COMBO_DRIFT, 0.6), (VOLUME, 1.7)]),
        ("Combo Through The Rotors", Drone, "5864", &[(REED, 0.6), (ROTARY_ON, 1.0), (DRIVE, 0.3), (ATTACK, 30.0), (RELEASE, 200.0), (VOLUME, -1.5)]),
    ])
}
