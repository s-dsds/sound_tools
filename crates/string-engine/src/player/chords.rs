//! Chords: what they are made of, what they are called, and which one is meant.
//!
//! Pitch classes are 0..12 from C; a set of them is a mask, bit 0 is C.

use crate::params::chord::{self as cp};
use crate::patch::Degree;

/// One kind of chord.
#[derive(Debug)]
pub struct Quality {
    /// After the root: "m7".
    pub suffix: &'static str,
    /// Semitones over the root, and how much is lost if a hand leaves that note out.
    pub tones: &'static [(u8, f32)],
    /// The scale lines take the other notes from, seven semitones numbers from the root up. The
    /// chord's own notes are in it, so its 3 is the third of the chord.
    pub scale: [u8; 7],
}

const fn quality(suffix: &'static str, tones: &'static [(u8, f32)], scale: [u8; 7]) -> Quality {
    Quality { suffix, tones, scale }
}

/// What a chord cannot do without.
const THIRD: f32 = 40.0;
const SEVENTH: f32 = 30.0;
const COLOUR: f32 = 26.0;
/// Root of a triad; larger chords leave it to the bass.
const ROOT: f32 = 20.0;
const LOOSE_ROOT: f32 = 2.0;
const FIFTH: f32 = 1.0;

// A plain major chord takes the flat seventh: the whole step under the root that roots and funk
// lines use. Who wants the half step has maj7 and Degree::Below.
const MIXOLYDIAN: [u8; 7] = [0, 2, 4, 5, 7, 9, 10];
const IONIAN: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];
const DORIAN: [u8; 7] = [0, 2, 3, 5, 7, 9, 10];
const AEOLIAN: [u8; 7] = [0, 2, 3, 5, 7, 8, 10];

/// The ones the parameters offer first and in their order, then those only a hand of keys or a
/// key of a song can ask for.
pub static ALL: [Quality; 27] = [
    quality("", &[(4, THIRD), (0, ROOT), (7, 8.0)], MIXOLYDIAN),
    quality("m", &[(3, THIRD), (0, ROOT), (7, 8.0)], AEOLIAN),
    quality("7", &[(4, THIRD), (10, SEVENTH), (0, 8.0), (7, 3.0)], MIXOLYDIAN),
    quality("m7", &[(3, THIRD), (10, SEVENTH), (0, 8.0), (7, 4.0)], DORIAN),
    quality("maj7", &[(4, THIRD), (11, SEVENTH), (0, 8.0), (7, 4.0)], IONIAN),
    quality("9", &[(4, THIRD), (10, SEVENTH), (2, COLOUR), (0, LOOSE_ROOT), (7, FIFTH)], MIXOLYDIAN),
    quality("m9", &[(3, THIRD), (10, SEVENTH), (2, COLOUR), (0, LOOSE_ROOT), (7, FIFTH)], DORIAN),
    quality("6", &[(4, THIRD), (9, SEVENTH), (0, 10.0), (7, 5.0)], IONIAN),
    quality("m6", &[(3, THIRD), (9, SEVENTH), (0, 10.0), (7, 5.0)], DORIAN),
    quality("13", &[(4, THIRD), (10, SEVENTH), (9, COLOUR), (2, 7.0), (0, LOOSE_ROOT), (7, 0.5)], MIXOLYDIAN),
    quality("7#9", &[(4, THIRD), (10, SEVENTH), (3, COLOUR), (0, LOOSE_ROOT), (7, 1.0)], [0, 3, 4, 5, 7, 9, 10]),
    quality("sus4", &[(5, THIRD), (0, ROOT), (7, 12.0)], [0, 2, 5, 5, 7, 9, 10]),
    quality("dim", &[(3, THIRD), (6, THIRD), (0, ROOT)], [0, 2, 3, 5, 6, 8, 9]),
    // No third in the chord, so none in its lines either: the fifth never argues.
    quality("5", &[(0, THIRD), (7, THIRD)], [0, 2, 7, 5, 7, 9, 10]),
    quality("m7b5", &[(3, THIRD), (6, SEVENTH), (10, SEVENTH), (0, 8.0)], [0, 1, 3, 5, 6, 8, 10]),
    quality("dim7", &[(3, THIRD), (6, SEVENTH), (9, SEVENTH), (0, 10.0)], [0, 2, 3, 5, 6, 8, 9]),
    quality("+", &[(4, THIRD), (8, THIRD), (0, ROOT)], [0, 2, 4, 6, 8, 9, 10]),
    quality("add9", &[(4, THIRD), (2, COLOUR), (0, 12.0), (7, 5.0)], IONIAN),
    quality("madd9", &[(3, THIRD), (2, COLOUR), (0, 12.0), (7, 5.0)], AEOLIAN),
    quality("maj9", &[(4, THIRD), (11, SEVENTH), (2, COLOUR), (0, LOOSE_ROOT), (7, FIFTH)], IONIAN),
    quality("sus2", &[(2, THIRD), (0, ROOT), (7, 12.0)], [0, 2, 2, 5, 7, 9, 10]),
    quality("7sus4", &[(5, THIRD), (10, SEVENTH), (0, 8.0), (7, 4.0)], [0, 2, 5, 5, 7, 9, 10]),
    quality("9sus4", &[(5, THIRD), (10, SEVENTH), (2, COLOUR), (0, LOOSE_ROOT), (7, FIFTH)], [0, 2, 5, 5, 7, 9, 10]),
    quality("7b9", &[(4, THIRD), (10, SEVENTH), (1, COLOUR), (0, LOOSE_ROOT), (7, 3.0)], [0, 1, 4, 5, 7, 8, 10]),
    quality("6/9", &[(4, THIRD), (9, SEVENTH), (2, COLOUR), (0, LOOSE_ROOT), (7, FIFTH)], IONIAN),
    quality("m11", &[(3, THIRD), (10, SEVENTH), (5, COLOUR), (2, 7.0), (0, LOOSE_ROOT), (7, FIFTH)], DORIAN),
    quality("mM7", &[(3, THIRD), (11, SEVENTH), (0, 8.0), (7, 4.0)], [0, 2, 3, 5, 7, 9, 11]),
];

/// Positions in [`ALL`] that code asks for.
pub const MAJOR: u8 = 0;
pub const MINOR: u8 = 1;
pub const DIM: u8 = 12;
pub const FIVE: u8 = 13;
const SUS4: u8 = 11;
/// No name for it: every note counts.
const CLUSTER: u8 = u8::MAX;

/// Longest name, in bytes: what the display takes.
pub const NAME: usize = crate::telemetry::CHORD;

/// A chord, in no register.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chord {
    /// Pitch class.
    pub root: u8,
    /// The pitch class to have lowest, if there is a choice.
    pub bass: u8,
    quality: u8,
    /// Its notes.
    pub notes: u16,
}

/// `mask` moved up by `by` semitones.
const fn turned(mask: u16, by: u8) -> u16 {
    let by = by % 12;
    ((mask << by) | (mask >> (12 - by))) & 0xFFF
}

impl Quality {
    /// Its notes as seen from the root.
    fn mask(&self) -> u16 {
        self.tones.iter().fold(0, |m, t| m | 1 << t.0)
    }
}

impl Chord {
    /// `quality` counts in [`ALL`], whose first ones are those of the parameters.
    pub fn new(root: u8, quality: u8) -> Self {
        let quality = quality.min(ALL.len() as u8 - 1);
        let root = root % 12;
        Self { root, bass: root, quality, notes: turned(ALL[quality as usize].mask(), root) }
    }

    /// What somebody who holds the pitch classes `notes`, with `bass` lowest, means by it.
    pub fn recognize(notes: u16, bass: u8) -> Self {
        let (notes, bass) = (notes & 0xFFF, bass % 12);
        let mut best = (f32::INFINITY, bass, CLUSTER);
        for root in (0..12).filter(|r| notes & 1 << r != 0) {
            let seen = turned(notes, 12 - root);
            for (i, q) in ALL.iter().enumerate() {
                let all = q.mask();
                if seen & !all != 0 {
                    continue;
                }
                // Hands leave out fifths, and of a 13 or an 11 the ninth; nothing else.
                let left_out = all & !seen;
                let loose = if matches!(q.suffix, "13" | "m11") { 1 << 7 | 1 << 2 } else { 1 << 7 };
                // Without its fifth a fourth is just a fourth.
                let bare = matches!(i as u8, SUS4 | FIVE) || q.suffix == "sus2" || q.suffix == "7sus4" && seen.count_ones() < 3;
                if left_out & !loose != 0 || left_out != 0 && bare {
                    continue;
                }
                // C E A is Am/C and not a C6 without its fifth; with the G it is C6.
                let cost = left_out.count_ones() as f32 + if root == bass { 0.0 } else { 0.9 } + i as f32 * 0.01;
                if cost < best.0 {
                    best = (cost, root, i as u8);
                }
            }
        }
        Self { root: best.1, bass, quality: best.2, notes }
    }

    /// The chord that belongs on `note` (pitch class) in the key; `rich` adds sevenths and ninths
    /// where the scale has nice ones. Outside the scale it is a passing chord: the shape of its
    /// neighbour above, half a step early.
    pub fn in_key(key: u8, scale: usize, note: u8, rich: bool) -> Self {
        const SCALES: [[u8; 7]; cp::SCALES.len()] = [
            IONIAN,
            AEOLIAN,
            DORIAN,
            MIXOLYDIAN,
            // Songs in harmonic minor are in minor, with a major chord on the fifth and a
            // diminished one on the raised seventh; see below.
            AEOLIAN,
            [0, 1, 3, 5, 7, 8, 10],
        ];
        const HARMONIC: usize = 4;
        let steps = &SCALES[scale.min(SCALES.len() - 1)];
        let at = (note + 12 - key % 12) % 12;
        let up = |from: usize, by: usize| (steps[(from + by) % 7] + 12 - steps[from]) % 12;
        let of_degree = |d: usize| {
            let (third, fifth, seventh, ninth) = (up(d, 2), up(d, 4), up(d, 6), up(d, 1));
            let name = match (third, fifth, seventh, ninth) {
                (4, 7, _, _) if !rich => "",
                (3, 7, _, _) if !rich => "m",
                (3, ..) if !rich => "dim",
                (4, _, 11, 2) => "maj9",
                (4, _, 11, _) => "maj7",
                (4, _, 10, 2) => "9",
                (4, ..) => "7",
                (3, 7, 10, 2) => "m9",
                (3, 7, ..) => "m7",
                (3, 6, ..) => "m7b5",
                _ => "",
            };
            named(name)
        };
        let belongs = |at: u8| match at {
            7 if scale == HARMONIC => Some(named(if rich { "7b9" } else { "" })),
            11 if scale == HARMONIC => Some(named(if rich { "dim7" } else { "dim" })),
            _ => steps.iter().position(|s| *s == at).map(of_degree),
        };
        // Every scale here has a note half a step over each gap; the last gap is under the root.
        let quality = belongs(at).or_else(|| belongs(at + 1)).unwrap_or_else(|| of_degree(0));
        Self::new(note, quality)
    }

    pub fn quality(&self) -> Option<&'static Quality> {
        ALL.get(self.quality as usize)
    }
    pub fn has(&self, pitch: u8) -> bool {
        self.notes & 1 << (pitch % 12) != 0
    }
    /// The chord moved by semitones.
    pub fn shifted(mut self, by: i8) -> Self {
        let by = by.rem_euclid(12) as u8;
        self.root = (self.root + by) % 12;
        self.bass = (self.bass + by) % 12;
        self.notes = turned(self.notes, by);
        self
    }
    /// How much is lost without this pitch class; 0 if it is not in the chord.
    pub fn need(&self, note: u8) -> f32 {
        match self.quality() {
            _ if !self.has(note) => 0.0,
            Some(q) => q.tones.iter().find(|t| t.0 == (note + 12 - self.root) % 12).map_or(0.0, |t| t.1),
            // Unknown company: nobody can be spared, the lowest and the rest alike.
            None => 25.0,
        }
    }

    /// Semitones from the root to a step of a line over this chord.
    pub fn degree(&self, degree: Degree) -> i8 {
        let scale = self.quality().map_or(&MIXOLYDIAN, |q| &q.scale);
        let at = |i: usize| scale[i] as i8;
        match degree {
            Degree::Root | Degree::Walk => 0,
            Degree::Second => at(1),
            Degree::Third => at(2),
            Degree::Fourth => at(3),
            Degree::Fifth => at(4),
            Degree::Sixth => at(5),
            Degree::Seventh => at(6),
            Degree::Octave => 12,
            Degree::Tenth => 12 + at(2),
            Degree::LowFifth => at(4) - 12,
            Degree::LowSeventh => at(6) - 12,
            Degree::Below => -1,
            Degree::Above => 1,
        }
    }

    /// Its name: "Am7", "C/E", or the notes if it has none.
    pub fn name(&self) -> [u8; NAME] {
        let mut out = Text::default();
        match self.quality() {
            Some(q) => {
                out.add(note_name(self.root)).add(q.suffix);
                if self.bass != self.root {
                    out.add("/").add(note_name(self.bass));
                }
            }
            None => {
                // From the lowest up, as many as fit.
                for note in (0..12).map(|i| (self.bass + i) % 12).filter(|n| self.has(*n)) {
                    if out.len > 0 {
                        out.add(" ");
                    }
                    out.add(note_name(note));
                }
            }
        }
        out.bytes
    }
}

/// Position in [`ALL`] of a chord with this suffix.
fn named(suffix: &str) -> u8 {
    ALL.iter().position(|q| q.suffix == suffix).unwrap_or(0) as u8
}

pub fn note_name(note: u8) -> &'static str {
    cp::NOTES[note as usize % 12]
}

/// A single key for the display: "A2".
pub fn key_name(key: u8) -> [u8; NAME] {
    const OCTAVES: [&str; 11] = ["-1", "0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
    let mut out = Text::default();
    out.add(note_name(key)).add(OCTAVES[(key / 12) as usize % OCTAVES.len()]);
    out.bytes
}

#[derive(Default)]
struct Text {
    bytes: [u8; NAME],
    len: usize,
}

impl Text {
    /// Adds a word if there is room for all of it.
    fn add(&mut self, word: &str) -> &mut Self {
        if let Some(room) = self.bytes.get_mut(self.len..self.len + word.len()) {
            room.copy_from_slice(word.as_bytes());
            self.len += word.len();
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(name: [u8; NAME]) -> String {
        String::from_utf8(name.iter().copied().take_while(|b| *b != 0).collect()).unwrap()
    }
    fn meant(keys: &[u8]) -> String {
        let notes = keys.iter().fold(0, |m, k| m | 1 << (k % 12));
        text(Chord::recognize(notes, *keys.iter().min().unwrap()).name())
    }

    #[test]
    fn the_parameters_choose_from_the_same_list() {
        let suffix = |q: &str| match q {
            "Major" => String::new(),
            "Minor" => "m".into(),
            q => q.into(),
        };
        for (i, q) in cp::QUALITIES.iter().enumerate() {
            assert_eq!(ALL[i].suffix, suffix(q));
        }
    }

    #[test]
    fn chords_are_called_what_musicians_call_them() {
        for (keys, name) in [
            (&[57, 60, 64][..], "Am"),
            (&[60, 64, 69], "Am/C"),
            (&[48, 52, 55], "C"),
            (&[52, 55, 60], "C/E"),
            (&[48, 52], "C"),
            (&[48, 55], "C5"),
            // A fourth is a fifth upside down.
            (&[55, 60], "C5/G"),
            (&[48, 52, 58], "C7"),
            (&[48, 52, 55, 57], "C6"),
            (&[45, 48, 52, 55], "Am7"),
            (&[52, 56, 62, 66], "E9"),
            (&[52, 56, 62, 67], "E7#9"),
            (&[52, 56, 62, 61], "E13"),
            (&[50, 55, 57], "Dsus4"),
            (&[47, 50, 53], "Bdim"),
            (&[47, 50, 53, 57], "Bm7b5"),
            (&[47, 50, 53, 56], "Bdim7"),
            (&[60, 64, 68], "C+"),
            (&[53, 57, 60, 64], "Fmaj7"),
            (&[50, 53, 57, 60, 64], "Dm9"),
            (&[60, 61], "C C#"),
            (&[60, 61, 62], "C C# D"),
        ] {
            assert_eq!(meant(keys), name, "{keys:?}");
        }
        assert_eq!((text(key_name(45)), text(key_name(24))), ("A2".into(), "C1".into()));
    }

    #[test]
    fn every_chord_is_recognized_from_its_own_notes() {
        for root in 0..12 {
            for (i, q) in ALL.iter().enumerate() {
                let chord = Chord::new(root, i as u8);
                let again = Chord::recognize(chord.notes, root);
                assert_eq!(again.root, root, "{}{}", note_name(root), q.suffix);
                assert_eq!(again.quality().map(|q| q.suffix), Some(q.suffix), "{}{}", note_name(root), q.suffix);
            }
        }
    }

    #[test]
    fn any_keys_at_all_give_a_chord_with_exactly_those_notes() {
        for notes in 1u16..1 << 12 {
            let bass = notes.trailing_zeros() as u8;
            let c = Chord::recognize(notes, bass);
            assert_eq!(c.notes, notes);
            assert!(c.has(c.root) && std::str::from_utf8(&c.name()).is_ok());
            assert!((0..12).all(|n| c.need(n) > 0.0 || !c.has(n)));
        }
    }

    #[test]
    fn one_finger_in_a_key_finds_the_chords_of_the_song() {
        let row = |key: u8, scale: usize, rich: bool| -> Vec<String> {
            (0..12).map(|i| text(Chord::in_key(key, scale, key + i, rich).name())).collect()
        };
        // A minor, as roots songs are: Am, G, F; the others slide in from half a step below.
        let am = row(9, 1, false);
        assert_eq!([&am[0], &am[2], &am[3], &am[5], &am[7], &am[8], &am[10]], ["Am", "Bdim", "C", "Dm", "Em", "F", "G"]);
        assert_eq!((am[11].as_str(), am[4].as_str(), am[6].as_str()), ("Abm", "C#m", "Ebm"));
        // D dorian on a funk guitar: Dm9 to G9.
        let d = row(2, 2, true);
        assert_eq!([&d[0], &d[5], &d[10]], ["Dm9", "G9", "Cmaj9"]);
        // Harmonic minor: E major resolves to A minor, and G is still there.
        let h = row(9, 4, false);
        assert_eq!([&h[0], &h[7], &h[10], &h[11]], ["Am", "E", "G", "Abdim"]);
        assert_eq!(row(9, 4, true)[7], "E7b9");
        // Half a step under a chord of its own is that very chord.
        assert_eq!((h[6].as_str(), row(9, 4, true)[6].as_str(), h[4].as_str()), ("Eb", "Eb7b9", "C#m"));
    }

    #[test]
    fn lines_know_the_scale_of_their_chord() {
        let degrees = |quality: &str| -> Vec<i8> {
            let c = Chord::new(4, named(quality));
            Degree::ALL.iter().map(|d| c.degree(*d)).collect()
        };
        assert_eq!(degrees("m7"), [0, 2, 3, 5, 7, 9, 10, 12, 15, -5, -2, -1, 1, 0]);
        assert_eq!(degrees("")[..7], [0, 2, 4, 5, 7, 9, 10]);
        assert_eq!(degrees("maj7")[6], 11);
        for q in &ALL {
            assert!(q.tones.iter().all(|t| t.1 > 0.0 && (q.scale.contains(&t.0) || q.suffix == "+" || t.0 == 3)), "{}", q.suffix);
            assert!(q.scale[0] == 0 && q.scale.iter().all(|s| *s < 12));
        }
    }
}
