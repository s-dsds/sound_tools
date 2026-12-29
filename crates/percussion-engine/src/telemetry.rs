//! What the engine reports to an editor: small enough to copy, whole or not at all.

use crate::keys::PIECES;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Telemetry {
    /// Strokes on each piece so far, and how hard the last one was: a new number is a new stroke.
    pub strokes: [(u32, f32); PIECES],
    /// Highest output since the last report.
    pub peak: [f32; 2],
}
