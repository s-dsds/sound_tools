//! Roots: the bass guitars of roots reggae and dub.

use crate::kind::Kind;
use crate::patch::{Grid, Patch};

pub fn all() -> Vec<Patch> {
    vec![
        // Hold a key or a chord: a line with holes in it, which is what the sound system is for.
        Patch::named(Kind::Roots, "Roots Rock", "Roots")
            .on(&["groove"])
            .all(&[("groove_feel", 8.0), ("groove_vary", 0.05)])
            .plays(
                0,
                "Roots rock",
                Grid::Sixteenth,
                "finger:root*86=2.6 . . finger:root*70=0.9 finger:third*80=1.8 . finger:fifth*84=3.4 . \
                 . . . . finger:low_seventh*76=1.7 . finger:root*84=1.8 . | \
                 . . . . finger:fifth*80=1.7 . finger:fourth*78=1.7 . \
                 finger:third*82=1.8 . finger:root*88=3.4 . . . ghost*45 .",
            ),
    ]
}
