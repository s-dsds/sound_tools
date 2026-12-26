//! Upright: the double bass, from the club to the break.
//!
//! The number after the category is the volume that brings one A at velocity 0.8 to -18 LUFS, as
//! `examples/preset-check` measures it: measure again after touching anything else. Patterns name
//! degrees, so they fit any chord that is held; thirds stay off the strong beats unless the idiom is
//! nothing without them, as a single key only guesses the chord.

mod bowed;
mod breaks;
mod grooves;
mod jazz;

use crate::kind::Kind;
use crate::patch::Patch;

/// The player's own first, then by what they are for.
pub fn all() -> Vec<Patch> {
    [grooves::all(), jazz::all(), breaks::all(), bowed::all()].concat()
}

/// A double bass with a little more ceiling than the one of the workshop: its thump is all peak.
fn upright(name: &str, category: &str, volume: f32) -> Patch {
    Patch::named(Kind::Upright, name, category).all(&[("master_volume", volume), ("master_clip", 0.25)])
}
