//! Offbeat: the guitars of ska, rocksteady, reggae and dub.
//!
//! Skanks sit on the "and" of every beat (steps 3, 7, 11 and 15 of sixteen) and lie back a little;
//! ska is played in eighths, on the way up, and pushes. Volumes are measured: a chord at a velocity
//! of 0.8 is near -18 LUFS in all of them (`examples/preset-check`).

mod clean;
mod grooves;
mod lines;
mod skanks;

use crate::patch::Patch;

pub fn all(take: usize) -> Vec<Patch> {
    [grooves::all(take), skanks::all(take), lines::all(take), clean::all(take)].concat()
}
