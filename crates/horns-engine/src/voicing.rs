//! What each player plays for one key.

use crate::params::{sect, PLAYERS, SAX, TROMBONE, TRUMPET};

/// The voicings, in the order of their parameter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Voicing {
    Unison,
    Octaves,
    Fifths,
    Major,
    Minor,
    Seventh,
    MinorSeventh,
    Ninth,
    Sixth,
    /// Every key goes to one player.
    Divide,
}

impl Voicing {
    pub const ALL: [Voicing; sect::VOICINGS.len()] = {
        use Voicing::*;
        [Unison, Octaves, Fifths, Major, Minor, Seventh, MinorSeventh, Ninth, Sixth, Divide]
    };

    pub fn from_value(v: f32) -> Self {
        Self::ALL.get(v.max(0.0).round() as usize).copied().unwrap_or(Voicing::Unison)
    }

    /// Semitones from the key for each player. Trumpet on top, saxophone in the middle, trombone
    /// below, as sections are written.
    pub fn offsets(self) -> [i32; PLAYERS] {
        let (trumpet, sax, trombone) = match self {
            Voicing::Unison | Voicing::Divide => (0, 0, 0),
            Voicing::Octaves => (0, -12, -12),
            Voicing::Fifths => (0, -5, -12),
            // The key on top, the rest of the triad close under it.
            Voicing::Major => (0, -5, -8),
            Voicing::Minor => (0, -5, -9),
            // From the root up: the third and the seventh are what matters.
            Voicing::Seventh => (10, 4, 0),
            Voicing::MinorSeventh => (10, 3, 0),
            // The bass has the root.
            Voicing::Ninth => (14, 10, 4),
            Voicing::Sixth => (9, 4, 0),
        };
        let mut out = [0; PLAYERS];
        (out[TRUMPET], out[SAX], out[TROMBONE]) = (trumpet, sax, trombone);
        out
    }
}

/// Moves `key` by octaves into `low..=high` (at least an octave apart).
pub fn fold(mut key: i32, low: i32, high: i32) -> i32 {
    while key > high {
        key -= 12;
    }
    while key < low {
        key += 12;
    }
    key
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chords_are_the_chords_they_are_called() {
        let classes = |v: Voicing| {
            let mut c = v.offsets().map(|o| o.rem_euclid(12));
            c.sort_unstable();
            c
        };
        assert_eq!(classes(Voicing::Octaves), [0, 0, 0]);
        // The key on top is the root of the triad.
        assert_eq!((classes(Voicing::Major), classes(Voicing::Minor)), ([0, 4, 7], [0, 3, 7]));
        assert_eq!((classes(Voicing::Seventh), classes(Voicing::MinorSeventh)), ([0, 4, 10], [0, 3, 10]));
        assert_eq!((classes(Voicing::Ninth), classes(Voicing::Sixth)), ([2, 4, 10], [0, 4, 9]));
        assert_eq!(Voicing::ALL.len(), sect::VOICINGS.len());
    }

    #[test]
    fn a_key_the_instrument_does_not_have_is_moved_by_octaves() {
        assert_eq!([fold(100, 52, 84), fold(20, 52, 84), fold(60, 52, 84)], [76, 56, 60]);
    }
}
