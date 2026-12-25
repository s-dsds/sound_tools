//! A patch compiled for the audio thread.

use crate::patch::Patch;

/// Everything the audio thread needs besides the parameter values. Make it off the audio thread.
pub struct Program {}

impl Program {
    pub fn new(_patch: &Patch) -> Self {
        Self {}
    }
}
