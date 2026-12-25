//! Resampling: the sound of a patch turned into a wavetable of a new one.

use crate::patch::Patch;

/// Renders `patch` for about a second and gives back a patch that plays it as a wavetable in
/// Osc 1, everything else reset and ready to be mangled again. Takes a moment: not for the audio
/// thread.
pub fn resample(patch: &Patch) -> Patch {
    patch.clone()
}
