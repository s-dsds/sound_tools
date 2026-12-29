//! What the engine reports to an editor: small enough to copy, whole or not at all.

use crate::pieces::PIECES;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Telemetry {
    /// Strokes on each piece so far, and how hard the last one was: a new number is a new stroke.
    pub strokes: [(u32, f32); PIECES],
    /// How far the foot is off the hats, 0 to 1.
    pub foot: f32,
    /// Highest output since the last report.
    pub peak: [f32; 2],
}
