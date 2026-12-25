//! Upright: the double bass.

use crate::kind::Kind;
use crate::patch::{Grid, Patch};

pub fn all() -> Vec<Patch> {
    vec![
        // Hold a chord, or a key: four to the bar, with a ghost skipping in now and then.
        Patch::named(Kind::Upright, "Walking", "Jazz")
            .on(&["groove"])
            .all(&[("groove_swing", 0.62), ("groove_feel", -4.0), ("groove_vary", 0.3), ("room_mix", 0.24)])
            .plays(
                0,
                "Four on the floor",
                Grid::Eighth,
                "finger:walk*84=1.9 . finger:walk*74=1.8 . finger:walk*80=1.9 . finger:walk*76=1.7 ghost*45 |
                 finger:walk*85=1.9 . finger:walk*72=1.8 ghost*40 finger:walk*82=1.9 . finger:walk*78=1.8 .",
            )
            .plays(1, "In two", Grid::Eighth, "finger:root*84=3.6 . . . finger:fifth*76=2.6 . . finger:below*60"),
    ]
}
