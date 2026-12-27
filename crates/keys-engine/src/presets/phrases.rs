//! Short phrases, one for each use a preset is made for: what the example plays and the tests measure.
//! Written for this, not quoted from anywhere.

use super::use_of;
use crate::patch::Patch;
use crate::render::RenderNote;

#[derive(Clone, Debug)]
pub struct Phrase {
    pub notes: Vec<RenderNote>,
    pub bpm: f64,
    pub seconds: f64,
}

/// What a preset is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Use {
    /// Slow, wide chords.
    Ballad,
    /// Sixteenths with holes in them, thumbs and chords.
    Comp,
    /// Short chords between the beats.
    Chop,
    /// Two hands taking turns under the chops.
    Bubble,
    /// Hard chords, each with room behind it.
    Stab,
    /// Single notes high up.
    Bell,
    /// A riff down in the bass.
    Riff,
}

/// Times and lengths in sixteenths, key, velocity.
type Step = (f64, f64, &'static [u8], f32);

const BALLAD: &[Step] = &[
    (0.0, 7.5, &[41, 57, 60, 64, 67], 0.55),
    (6.0, 1.5, &[72], 0.62),
    (8.0, 7.5, &[40, 55, 59, 62, 66], 0.5),
    (14.0, 2.0, &[71], 0.7),
    (16.0, 12.0, &[38, 53, 57, 60, 64], 0.6),
    (20.0, 2.0, &[69], 0.6),
    (22.0, 6.0, &[72, 76], 0.66),
];
const COMP: &[Step] = &[
    (0.0, 0.8, &[40], 0.9),
    (2.0, 0.5, &[62, 67], 0.75),
    (3.0, 0.4, &[52], 0.6),
    (4.5, 0.5, &[64, 69], 0.95),
    (6.0, 0.8, &[43], 0.85),
    (7.0, 0.4, &[62, 67], 0.7),
    (9.0, 0.4, &[52], 0.6),
    (10.0, 1.2, &[62, 67], 0.95),
    (12.0, 0.6, &[45], 0.9),
    (13.0, 0.4, &[59, 64], 0.65),
    (14.0, 0.5, &[46], 0.85),
    (15.0, 0.4, &[62, 67], 0.8),
    (16.0, 0.8, &[40], 0.95),
    (18.0, 0.5, &[62, 67], 0.75),
    (19.0, 0.4, &[52], 0.6),
    (20.5, 0.5, &[64, 69], 1.0),
    (22.5, 0.4, &[67, 71], 0.8),
    (24.0, 3.0, &[40, 64, 69], 0.95),
];
const CHOP: &[Step] = &[
    (2.0, 0.9, &[57, 60, 64], 0.8),
    (6.0, 0.9, &[57, 60, 64], 0.85),
    (10.0, 0.9, &[57, 60, 64], 0.78),
    (14.0, 0.9, &[57, 60, 64], 0.85),
    (18.0, 0.9, &[55, 59, 62], 0.8),
    (22.0, 0.9, &[55, 59, 62], 0.85),
    (26.0, 0.9, &[53, 57, 60], 0.8),
    (30.0, 0.9, &[55, 59, 62], 0.88),
];
const BUBBLE: &[Step] = &[
    (1.0, 0.7, &[45], 0.6),
    (2.0, 0.8, &[60, 64, 69], 0.72),
    (3.0, 0.7, &[45], 0.55),
    (5.0, 0.7, &[45], 0.6),
    (6.0, 0.8, &[60, 64, 69], 0.75),
    (7.0, 0.7, &[45], 0.55),
    (9.0, 0.7, &[43], 0.6),
    (10.0, 0.8, &[59, 62, 67], 0.72),
    (11.0, 0.7, &[43], 0.55),
    (13.0, 0.7, &[43], 0.6),
    (14.0, 0.8, &[59, 62, 67], 0.78),
    (15.0, 0.7, &[43], 0.55),
];
const STAB: &[Step] = &[
    (0.0, 1.6, &[50, 60, 65, 69], 0.95),
    (3.0, 0.7, &[60, 65, 69], 0.8),
    (6.0, 1.8, &[48, 59, 64, 67], 0.9),
    (10.0, 0.7, &[59, 64, 67], 0.75),
    (12.0, 3.5, &[46, 57, 62, 65], 1.0),
    (16.0, 5.0, &[50, 60, 65, 69, 74], 0.95),
];
const BELL: &[Step] = &[
    (0.0, 3.5, &[76], 0.8),
    (2.0, 3.5, &[79], 0.7),
    (4.0, 3.5, &[83], 0.85),
    (6.0, 5.5, &[86], 0.8),
    (8.0, 7.0, &[60, 67, 71], 0.6),
    (10.0, 3.5, &[88], 0.9),
    (14.0, 6.0, &[84, 91], 0.75),
];
const RIFF: &[Step] = &[
    (0.0, 1.5, &[28], 0.95),
    (2.0, 0.6, &[28], 0.7),
    (3.0, 0.9, &[31], 0.8),
    (5.0, 0.6, &[33], 0.85),
    (6.0, 1.4, &[34], 0.95),
    (8.0, 0.6, &[33], 0.7),
    (10.0, 1.2, &[31], 0.9),
    (12.0, 0.6, &[40], 0.8),
    (13.0, 0.6, &[38], 0.75),
    (14.0, 1.5, &[33], 0.9),
    (16.0, 4.0, &[28], 1.0),
];

/// The phrase that suits a preset; for a patch that is none of the factory's, chords.
pub fn phrase(patch: &Patch) -> Phrase {
    let (steps, bpm, sixteenths) = match use_of(patch) {
        Use::Ballad => (BALLAD, 72.0, 32.0),
        Use::Comp => (COMP, 104.0, 28.0),
        Use::Chop => (CHOP, 152.0, 34.0),
        Use::Bubble => (BUBBLE, 100.0, 18.0),
        Use::Stab => (STAB, 100.0, 24.0),
        Use::Bell => (BELL, 90.0, 24.0),
        Use::Riff => (RIFF, 100.0, 22.0),
    };
    let notes = steps.iter().flat_map(|&(at, long, keys, velocity)| {
        keys.iter().map(move |&key| RenderNote { beat: at / 4.0, beats: long / 4.0, key, velocity })
    });
    Phrase { notes: notes.collect(), bpm, seconds: sixteenths / 4.0 * 60.0 / bpm + 0.6 }
}
