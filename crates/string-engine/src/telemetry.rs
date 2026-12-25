//! What the editor shows of a running engine.

use crate::kind::MAX_STRINGS;

pub const SCOPE: usize = 512;
/// Longest chord name, in bytes.
pub const CHORD: usize = 16;

/// What one string is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StringView {
    /// Where the left hand stops it, in frets from the nut; moves smoothly in slides. 0 is open.
    pub fret: f32,
    /// Whether a finger or a chord holds it (an open string of a chord too).
    pub held: bool,
    /// How far it swings, 0..=1.
    pub level: f32,
    /// How much it is damped, 0..=1: palm, resting fingers.
    pub damped: f32,
    /// Counts up (and wraps) each time it is struck.
    pub hits: u8,
}

/// A snapshot. Take it at most about 100 times a second.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Telemetry {
    pub strings: [StringView; MAX_STRINGS],
    /// Where it was last struck, 0 at the nut, 1 at the bridge, of the open string.
    pub place: f32,
    /// Counts up (and wraps) with each stroke of the hand; and whether the last one went up.
    pub strokes: u8,
    pub up: bool,
    /// The style in play now, index into `Kind::styles`.
    pub style: u8,
    /// Name of the chord held, padded with 0; see [`Telemetry::chord`].
    pub chord: [u8; CHORD],
    /// The pattern playing and the step it is at.
    pub groove: Option<(u8, u8)>,
    /// Where the wah pedal is, 0..=1.
    pub wah: f32,
    /// How much the compressor takes away, in dB, 0 or less.
    pub squeeze: f32,
    /// Peak of the output since about the last 10 ms, left and right.
    pub peak: [f32; 2],
    /// About two cycles of the output (mono), starting at a cycle of the newest note.
    pub scope: [f32; SCOPE],
}

impl Telemetry {
    pub fn chord(&self) -> &str {
        let end = self.chord.iter().position(|b| *b == 0).unwrap_or(CHORD);
        std::str::from_utf8(&self.chord[..end]).unwrap_or("")
    }
}

impl Default for Telemetry {
    fn default() -> Self {
        Self {
            strings: [StringView::default(); MAX_STRINGS],
            place: 0.7,
            strokes: 0,
            up: false,
            style: 0,
            chord: [0; CHORD],
            groove: None,
            wah: 0.0,
            squeeze: 0.0,
            peak: [0.0; 2],
            scope: [0.0; SCOPE],
        }
    }
}
