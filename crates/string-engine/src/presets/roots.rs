//! Roots: the bass guitars of roots reggae and dub.
//!
//! The number after the category is the volume that brings one A at velocity 0.8 to -18 LUFS, as
//! `examples/preset-check` measures it: measure again after touching anything else. Sixteenths at 60
//! to 90 bpm, the drop on the third beat. Patterns name degrees, so they fit any chord that is held,
//! and most of a pattern is the holes in it.

mod clean;
mod driven;
mod dub;
mod grooves;
mod plain;
mod version;

use crate::kind::Kind;
use crate::patch::Patch;

/// The player's own first, then by what they are for.
pub fn all(take: usize) -> Vec<Patch> {
    [grooves::all(take), plain::all(take), dub::all(take), driven::all(take), version::all(take), clean::all(take)].concat()
}

fn roots(take: usize, name: &str, category: &str, volumes: [f32; 2]) -> Patch {
    Patch::recorded(Kind::Roots, take, name, category).loud(volumes)
}
