//! What the window shows of a rig at work.

use super::graph::{BOXES, CABLES};

/// One box.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BoxView {
    /// Peaks that fall in about 30 ms, before and after it. What goes past an echo is not counted as its own, and
    /// one that is held hears nothing.
    pub input: f32,
    pub output: f32,
    /// How much a compressor holds back now, in dB, 0 or less. Seen from outside: against the most it has
    /// given lately.
    pub held: f32,
    /// Where it is, 0..=1. Wah: the pedal, heel to toe. Echoes: the tape, round once in the time of one
    /// echo. Tremolo and phasers: the lamp, round once in a pulse.
    pub turn: f32,
    /// Seconds of one such round now, in the time of the song if it follows it; 0: nothing goes round.
    pub seconds: f32,
}

/// All of it. Cheap: made for being copied 60 times a second.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RigView {
    /// Peak of what comes out of each cable, by its place in the list.
    pub cables: [f32; CABLES],
    pub boxes: [BoxView; BOXES],
}
