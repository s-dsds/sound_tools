//! Offbeat: the guitars of ska, rocksteady and reggae.

use crate::kind::Kind;
use crate::patch::{Grid, Patch};

pub fn all() -> Vec<Patch> {
    vec![
        // Hold a chord: the chop between the beats, and a chk-a at the end of the bar.
        Patch::named(Kind::Offbeat, "Skank", "Reggae")
            .on(&["groove"])
            .all(&[("groove_feel", 6.0), ("groove_vary", 0.1)])
            .unit("echo", &[("send", 0.12), ("feedback", 0.4)])
            .pick("echo_time", "1/8.")
            .plays(0, "Skank", Grid::Sixteenth, ". . chop>*86 . . . chop>*80 . | . . chop>*86 . . . double*82 .")
            .plays(1, "Ska", Grid::Eighth, ". chop<*88 . chop<*82 . chop<*88 . chop<*84"),
    ]
}
