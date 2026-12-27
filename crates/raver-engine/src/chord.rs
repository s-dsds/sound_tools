//! Chord memory: one key plays a stored chord, and the chord moves with the key as a whole. That
//! parallel motion is the sound of a sampled stab.

use crate::params::{self, Values, ADDED};

/// Most notes one key plays.
pub const NOTES: usize = 1 + ADDED;

pub const NAMES: [&str; 13] = [
    "Off", "Fifth", "Octave", "Minor", "Major", "Sus 2", "Sus 4", "Minor 7", "Major 7", "Dominant 7", "Minor 9", "Fifths", "Yours",
];
/// The last kind: the notes come from the four note parameters.
pub const YOURS: usize = NAMES.len() - 1;

/// What each kind adds to the key, in semitones; 0 is no note.
const ADDS: [[i8; ADDED]; NAMES.len() - 1] = [
    [0, 0, 0, 0],
    [7, 12, 0, 0],
    [12, 0, 0, 0],
    [3, 7, 12, 0],
    [4, 7, 12, 0],
    [2, 7, 12, 0],
    [5, 7, 12, 0],
    [3, 7, 10, 0],
    [4, 7, 11, 0],
    [4, 7, 10, 0],
    [3, 7, 10, 14],
    [7, 14, 21, 0],
];

/// The notes a key plays, in semitones from it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Chord {
    notes: [i8; NOTES],
    len: usize,
}

impl Chord {
    pub fn of(values: &Values) -> Self {
        let kind = params::index(values, params::CHORD_KIND);
        let adds = ADDS.get(kind).copied().unwrap_or_else(|| std::array::from_fn(|i| values[params::CHORD_NOTES + i] as i8));
        let mut chord = Self { notes: [0; NOTES], len: 1 };
        for add in adds {
            // The same note twice would only be louder.
            if !chord.notes().contains(&add) {
                chord.notes[chord.len] = add;
                chord.len += 1;
            }
        }
        chord
    }

    /// The key itself (0) comes first.
    pub fn notes(&self) -> &[i8] {
        &self.notes[..self.len]
    }

    /// Whether `add` is in it.
    pub fn has(&self, add: i8) -> bool {
        self.notes().contains(&add)
    }

    /// The parameter values of this chord with note `add` put in or taken out: a chord of your
    /// own. None if it is the key itself or the chord is full.
    pub fn toggled(&self, add: i8) -> Option<[f32; ADDED]> {
        if add == 0 {
            return None;
        }
        let mut notes: Vec<i8> = self.notes()[1..].to_vec();
        if self.has(add) {
            notes.retain(|n| *n != add);
        } else if notes.len() < ADDED {
            notes.push(add);
            notes.sort_unstable();
        } else {
            return None;
        }
        Some(std::array::from_fn(|i| notes.get(i).copied().map_or(0.0, f32::from)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(kind: &str, yours: [f32; ADDED]) -> Vec<i8> {
        let mut v = params::defaults();
        v[params::CHORD_KIND] = NAMES.iter().position(|n| *n == kind).unwrap() as f32;
        v[params::CHORD_NOTES..params::CHORD_NOTES + ADDED].copy_from_slice(&yours);
        Chord::of(&v).notes().to_vec()
    }

    #[test]
    fn the_named_chords_have_their_intervals() {
        assert_eq!(of("Off", [5.0; 4]), [0], "your own notes only count for your own chord");
        assert_eq!(of("Minor", [0.0; 4]), [0, 3, 7, 12]);
        assert_eq!(of("Major", [0.0; 4]), [0, 4, 7, 12]);
        assert_eq!(of("Sus 4", [0.0; 4]), [0, 5, 7, 12]);
        assert_eq!(of("Minor 9", [0.0; 4]), [0, 3, 7, 10, 14]);
    }

    #[test]
    fn your_own_chord_leaves_out_empty_and_double_notes() {
        assert_eq!(of("Yours", [7.0, 0.0, 7.0, -12.0]), [0, 7, -12]);
        assert_eq!(of("Yours", [0.0; 4]), [0]);
    }

    #[test]
    fn a_click_on_a_key_puts_a_note_in_or_takes_it_out() {
        let mut v = params::defaults();
        v[params::CHORD_KIND] = 3.0;
        let minor = Chord::of(&v);
        assert_eq!(minor.toggled(3), Some([7.0, 12.0, 0.0, 0.0]));
        assert_eq!(minor.toggled(10), Some([3.0, 7.0, 10.0, 12.0]));
        assert_eq!(minor.toggled(0), None, "the key itself always plays");
        v[params::CHORD_KIND] = 10.0;
        assert_eq!(Chord::of(&v).toggled(17), None, "five notes are all there are");
    }
}
