//! Wacka: the funk guitars of the seventies, most of them with a foot on the pedal.
//!
//! The hand runs in sixteenths, down on the eighths and up between them, whether it hits anything
//! or not; what makes the groove is where the fingers press. In patterns with a drawn wah line the
//! pedal opens where the chord is. Volumes are measured: a chord at a velocity of 0.8 is near
//! -18 LUFS in all of them (`examples/preset-check`).

mod clean;
mod funk;
mod grooves;
mod leads;

use crate::patch::Patch;

pub fn all(take: usize) -> Vec<Patch> {
    [grooves::all(take), funk::all(take), leads::all(take), clean::all(take)].concat()
}
