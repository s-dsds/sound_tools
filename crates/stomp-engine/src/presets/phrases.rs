//! What to play on a sound so that it shows what it is for: two bars or so in its style. Key 31 is
//! 49 Hz.

use crate::render::RenderNote;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Phrase {
    pub bpm: f64,
    /// Beat, beats, key, velocity.
    pub notes: &'static [(f64, f64, u8, f32)],
    /// Length in beats, with the time to fade.
    pub beats: f64,
}

impl Phrase {
    pub fn seconds(&self) -> f64 {
        self.beats * 60.0 / self.bpm
    }

    pub fn notes(&self) -> Vec<RenderNote> {
        self.notes.iter().map(|&(beat, beats, key, velocity)| RenderNote { beat, beats, key, velocity }).collect()
    }
}

/// Four to the bar, the last bar moving.
pub const FOUR: Phrase = Phrase {
    bpm: 150.0,
    notes: &[
        (0.0, 0.9, 31, 1.0), (1.0, 0.9, 31, 1.0), (2.0, 0.9, 31, 1.0), (3.0, 0.9, 31, 1.0), (4.0, 0.9, 31, 1.0), (5.0, 0.9, 31, 1.0),
        (6.0, 0.9, 34, 1.0), (7.0, 0.9, 29, 1.0),
    ],
    beats: 9.0,
};
/// Kicks with room for a bass between them.
pub const OFF_BEAT: Phrase = Phrase {
    bpm: 150.0,
    notes: &[
        (0.0, 0.4, 31, 1.0), (1.0, 0.4, 31, 1.0), (2.0, 0.4, 31, 1.0), (3.0, 0.4, 31, 1.0), (3.5, 0.4, 31, 0.7), (4.0, 0.4, 31, 1.0),
        (5.0, 0.4, 31, 1.0), (6.0, 0.4, 31, 1.0), (7.0, 0.4, 31, 1.0),
    ],
    beats: 9.0,
};
pub const HELD: Phrase = Phrase { bpm: 150.0, notes: &[(0.0, 1.9, 31, 1.0), (2.0, 1.9, 34, 1.0), (4.0, 1.9, 29, 1.0), (6.0, 1.9, 31, 1.0)], beats: 9.0 };
pub const FAST: Phrase = Phrase {
    bpm: 200.0,
    notes: &[
        (0.0, 0.9, 31, 1.0), (1.0, 0.9, 31, 1.0), (2.0, 0.9, 31, 1.0), (3.0, 0.9, 31, 1.0), (4.0, 0.9, 31, 1.0), (5.0, 0.9, 31, 1.0),
        (6.0, 0.9, 34, 1.0), (7.0, 0.4, 29, 1.0), (7.5, 0.4, 29, 0.9),
    ],
    beats: 9.0,
};
pub const UPTEMPO: Phrase = Phrase {
    bpm: 230.0,
    notes: &[
        (0.0, 0.9, 31, 1.0), (1.0, 0.9, 31, 1.0), (2.0, 0.9, 31, 1.0), (3.0, 0.9, 31, 1.0), (4.0, 0.9, 31, 1.0), (5.0, 0.9, 31, 1.0),
        (6.0, 0.9, 31, 1.0), (7.0, 0.3, 31, 1.0), (7.333, 0.3, 31, 1.0), (7.667, 0.3, 31, 1.0),
    ],
    beats: 9.5,
};
/// Between the beats.
pub const REVERSE: Phrase = Phrase {
    bpm: 150.0,
    notes: &[
        (0.35, 0.6, 31, 1.0), (1.35, 0.6, 31, 1.0), (2.35, 0.6, 31, 1.0), (3.35, 0.6, 34, 1.0), (4.35, 0.6, 31, 1.0), (5.35, 0.6, 31, 1.0),
        (6.35, 0.6, 29, 1.0), (7.35, 0.6, 29, 1.0),
    ],
    beats: 9.0,
};
/// Some notes overlap, and slide.
pub const BASS: Phrase = Phrase {
    bpm: 150.0,
    notes: &[(0.0, 1.4, 31, 1.0), (1.5, 0.4, 31, 0.8), (2.0, 1.1, 34, 1.0), (3.0, 0.9, 29, 1.0), (4.0, 2.1, 31, 1.0), (6.0, 1.1, 36, 0.9), (7.0, 0.9, 34, 1.0)],
    beats: 9.0,
};
/// A tune an octave higher.
pub const TUNE: Phrase = Phrase {
    bpm: 150.0,
    notes: &[
        (0.0, 0.9, 43, 1.0), (1.0, 0.6, 46, 1.0), (1.5, 0.5, 45, 0.9), (2.0, 1.1, 41, 1.0), (3.0, 0.9, 38, 1.0), (4.0, 1.1, 43, 1.0),
        (5.0, 0.9, 48, 1.0), (6.0, 1.9, 46, 1.0),
    ],
    beats: 9.0,
};
