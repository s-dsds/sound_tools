//! Wacka: the funk guitars with a foot on the pedal.

use crate::kind::Kind;
use crate::patch::{Grid, Patch};

pub fn all() -> Vec<Patch> {
    vec![
        // Hold a chord: the hand never stops, the foot opens where the chord is.
        Patch::named(Kind::Wacka, "Wacka Chicka", "Funk")
            .on(&["groove"])
            .pick("wah_motion", "Groove")
            .all(&[("wah_depth", 1.0), ("wah_foot", 45.0), ("groove_ghosts", 0.45), ("groove_vary", 0.1)])
            .plays(
                0,
                "Wacka chicka",
                Grid::Sixteenth,
                "stab>*88%30 scratch<*50%35 scratch>*55%55 scratch<*50%70 |
                 scratch>*60%25 scratch<*55%45 stab<*86%90 scratch<*45%60 |
                 scratch>*55%30 stab<*72%75 scratch>*50%50 scratch<*50%35 |
                 scratch>*60%25 scratch<*55%55 stab<*90%95 scratch<*45%50",
            ),
    ]
}
