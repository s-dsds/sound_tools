//! Roots: the bass guitars of roots reggae and dub.
//!
//! The number after the category is the volume that brings one A at velocity 0.8 to -18 LUFS, as
//! `examples/preset-check` measures it: measure again after touching anything else. Sixteenths at 60
//! to 90 bpm, the drop on the third beat. Patterns name degrees, so they fit any chord that is held,
//! and most of a pattern is the holes in it.

mod driven;
mod dub;
mod grooves;
mod plain;

use crate::kind::Kind;
use crate::patch::Patch;

/// The player's own first, then by what they are for.
pub fn all() -> Vec<Patch> {
    [grooves::all(), plain::all(), dub::all(), driven::all()].concat()
}

fn roots(name: &str, category: &str, volume: f32) -> Patch {
    Patch::named(Kind::Roots, name, category).with("master_volume", volume)
}
