//! What the editor shows of a running engine.

use crate::kind::MAX_STRINGS;
use crate::rig::RigView;

pub const SCOPE: usize = 512;
/// Longest chord name, in bytes.
pub const CHORD: usize = 16;

/// What one string is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StringView {
    /// Where the left hand stops it, in frets from the nut; moves smoothly in slides. 0 is open.
    pub fret: f32,
    /// What it is pulled up or let down by at this moment, in semitones: by a finger that bends it or rocks
    /// on it (vibrato) and by the pitch wheel, all together. `fret` and `bend` together say how high it sounds
    /// (a harmonic is higher), so the finger of a Bend is at the lower fret it pushes up from. Whatever goes to other frets is not in
    /// here but in `fret`: slides, falls, dives and the Shake of a chord. Tuners that slipped (Drift) are in
    /// neither. 0 for a string at rest, wherever the wheel is.
    pub bend: f32,
    /// Whether a finger or a chord holds it (an open string of a chord too).
    pub held: bool,
    /// How far it swings, 0..=1.
    pub level: f32,
    /// How much it is damped, 0..=1: palm, resting fingers.
    pub damped: f32,
    /// Counts up (and wraps) each time it is struck.
    pub hits: u8,
}

/// Strokes that are remembered.
pub const HITS: usize = 8;

/// One stroke of the hand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// As the key or the step asked for it, 0..=1.
    pub velocity: f32,
    /// What it became, index into `Kind::styles`.
    pub style: u8,
    /// Seconds since then.
    pub age: f32,
}

/// What is held down on the desk of the effect.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pads {
    pub drop: bool,
    pub hold: bool,
    pub throw: bool,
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
    /// The last strokes, the newest first.
    pub hits: [Option<Hit>; HITS],
    /// When each string of the last stroke was struck, in seconds after its first; None: not part of
    /// it, or not yet.
    pub strum: [Option<f32>; MAX_STRINGS],
    /// The style in play now, index into `Kind::styles`.
    pub style: u8,
    /// Name of the chord held, padded with 0; see [`Telemetry::chord`].
    pub chord: [u8; CHORD],
    /// The pattern playing and the step it is at.
    pub groove: Option<(u8, u8)>,
    /// Where the foot has the wah pedal, 0..=1.
    pub wah: f32,
    /// How much the compressors of the rig take away, in dB, 0 or less.
    pub squeeze: f32,
    /// What the boxes and cables do.
    pub rig: RigView,
    /// Effects: peak of what goes into the rig, after Input, in the last 10 ms or so, left and right.
    pub input: [f32; 2],
    pub pads: Pads,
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
            hits: [None; HITS],
            strum: [None; MAX_STRINGS],
            style: 0,
            chord: [0; CHORD],
            groove: None,
            wah: 0.0,
            squeeze: 0.0,
            rig: RigView::default(),
            input: [0.0; 2],
            pads: Pads::default(),
            peak: [0.0; 2],
            scope: [0.0; SCOPE],
        }
    }
}
