//! A short phrase for every kind of sound: to hear the presets with, and to measure them.

use crate::params::{ROTARY_SPEED, SWELL};
use crate::RenderNote;

/// What a sound is played with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phrase {
    /// Left hand on the "and"s, right hand between: the reggae bubble.
    Bubble,
    Shuffle,
    OneDrop,
    Skank,
    Comp,
    Gospel,
    Ballad,
    Lead,
    Bass,
    HouseBass,
    Stab,
    Drone,
}

/// Notes, parameters that change on the way (beat, place, value), tempo and length.
pub struct Line {
    pub notes: Vec<RenderNote>,
    pub changes: Vec<(f64, usize, f32)>,
    pub bpm: f64,
    pub beats: f64,
}

/// Every key of `keys` from `beat` on.
fn chord(notes: &mut Vec<RenderNote>, beat: f64, beats: f64, keys: &[u8], velocity: f32) {
    notes.extend(keys.iter().map(|key| RenderNote { key: *key, beat, beats, velocity }));
}

impl Phrase {
    /// Two or four bars.
    pub fn line(self) -> Line {
        let mut n = Vec::new();
        let mut changes = Vec::new();
        // A minor and G, or what goes with them.
        let (am, g): ([u8; 3], [u8; 3]) = ([57, 60, 64], [55, 59, 62]);
        let (bpm, beats) = match self {
            Self::Bubble => {
                for beat in 0..16 {
                    let c = if beat % 8 < 4 { am } else { g };
                    let b = f64::from(beat);
                    // The left hand plays in the gaps the right one leaves.
                    chord(&mut n, b + 0.25, 0.16, &c.map(|k| k - 12), 0.55);
                    chord(&mut n, b + 0.5, 0.2, &c, 0.9);
                    chord(&mut n, b + 0.75, 0.14, &c.map(|k| k - 12), 0.5);
                }
                (76.0, 16.0)
            }
            Self::Shuffle => {
                for beat in 0..16 {
                    let c = if beat % 8 < 4 { am } else { g };
                    let b = f64::from(beat);
                    chord(&mut n, b + 0.02, 0.2, &[c[0] - 12, c[2] - 12], 0.5);
                    chord(&mut n, b + 0.34, 0.2, &c, 0.7);
                    chord(&mut n, b + 0.67, 0.28, &c, 0.95);
                }
                (124.0, 16.0)
            }
            Self::OneDrop => {
                for (bar, c) in [[57, 60, 64, 69], [55, 59, 62, 67], [53, 57, 60, 65], [55, 59, 62, 67]].iter().enumerate() {
                    chord(&mut n, 4.0 * bar as f64, 2.9, c, 0.7);
                    chord(&mut n, 4.0 * bar as f64 + 3.5, 0.3, c, 0.8);
                }
                (72.0, 16.0)
            }
            Self::Skank => {
                for beat in 0..16 {
                    let c = match beat / 4 {
                        0 | 2 => [60, 64, 67],
                        1 => [57, 60, 65],
                        _ => [59, 62, 67],
                    };
                    chord(&mut n, f64::from(beat) + 0.5, 0.26, &c, 0.95);
                }
                (152.0, 16.0)
            }
            Self::Comp => {
                let c = [58, 62, 64, 69];
                for bar in 0..4 {
                    let b = 4.0 * f64::from(bar);
                    for (at, long) in [(0.0, 0.2), (0.75, 0.15), (1.5, 0.4), (2.25, 0.12), (2.75, 0.2), (3.5, 0.35)] {
                        let up = u8::from(bar % 2 == 1 && at > 2.0);
                        chord(&mut n, b + at, long, &c.map(|k| k + up), 0.9);
                    }
                }
                (104.0, 16.0)
            }
            Self::Gospel => {
                for (i, c) in [[48, 60, 64, 67, 72], [53, 60, 65, 69, 72], [50, 60, 66, 69, 74], [55, 59, 65, 67, 74]].iter().enumerate() {
                    chord(&mut n, 2.0 * i as f64, 1.96, c, 0.9);
                }
                chord(&mut n, 8.0, 3.8, &[48, 55, 64, 67, 72, 76], 1.0);
                changes.extend([(6.0, ROTARY_SPEED, 2.0), (10.0, ROTARY_SPEED, 1.0)]);
                changes.extend((0..16).map(|i| (6.0 + 0.125 * f64::from(i), SWELL, 0.8 + 0.0125 * i as f32)));
                (66.0, 12.0)
            }
            Self::Ballad => {
                for (i, c) in [[50, 57, 60, 65], [55, 59, 65, 69], [48, 59, 64, 67], [57, 60, 64, 67]].iter().enumerate() {
                    chord(&mut n, 3.0 * i as f64, 2.8, c, 0.5);
                }
                (72.0, 12.0)
            }
            Self::Lead => {
                let tune = [(0.0, 69, 0.45), (0.5, 72, 0.45), (1.0, 74, 0.95), (2.0, 76, 0.3), (2.33, 74, 0.3), (2.67, 72, 0.3), (3.0, 69, 0.9), (4.0, 67, 0.7)];
                let more = [(4.75, 69, 0.2), (5.0, 72, 1.4), (6.5, 70, 0.22), (6.75, 69, 0.22), (7.0, 67, 0.9)];
                for (at, key, long) in tune.into_iter().chain(more) {
                    chord(&mut n, at, long, &[key], 0.9);
                }
                (112.0, 8.0)
            }
            Self::Bass => {
                for (at, key, long) in [(0.0, 33, 0.9), (1.0, 40, 0.4), (1.5, 43, 0.4), (2.0, 45, 0.9), (3.0, 43, 0.45), (3.5, 40, 0.45)] {
                    chord(&mut n, at, long, &[key], 0.8);
                    chord(&mut n, at + 4.0, long, &[key - 2], 0.8);
                }
                (92.0, 8.0)
            }
            Self::HouseBass => {
                for (at, key) in [(0.0, 41), (0.75, 41), (1.5, 44), (2.25, 41), (2.75, 39), (3.5, 36)] {
                    for bar in 0..2 {
                        chord(&mut n, at + 4.0 * f64::from(bar), 0.3, &[key], 0.95);
                    }
                }
                (124.0, 8.0)
            }
            Self::Stab => {
                for bar in 0..2 {
                    for (i, at) in [0.0, 0.75, 1.5, 2.5, 3.25].into_iter().enumerate() {
                        let up = [0, 0, 3, 5, 3][i];
                        chord(&mut n, at + 4.0 * f64::from(bar), 0.35, &[53, 56, 60, 65].map(|k| k + up), 1.0);
                    }
                }
                (128.0, 8.0)
            }
            Self::Drone => {
                chord(&mut n, 0.0, 3.9, &[45, 57, 60, 64], 0.7);
                chord(&mut n, 4.0, 3.9, &[41, 57, 60, 65], 0.7);
                (60.0, 8.0)
            }
        };
        Line { notes: n, changes, bpm, beats }
    }
}
