//! The computer keyboard as a piano, by the place of the keys, so that it is the same on every layout.
//!
//! Two rows of keys make one octave each, as on the DOS trackers: the bottom letter row with the row above it for
//! the sharps, and the top letter row with the digits for the sharps. The bottom row's first key plays the C of
//! the session's octave.

use hum_link::Link;
use hum_screen::input::Physical;

/// Semitones above the C of the session's octave.
pub fn semitone(key: Physical) -> Option<u8> {
    use Physical::*;
    Some(match key {
        KeyZ => 0,
        KeyS => 1,
        KeyX => 2,
        KeyD => 3,
        KeyC => 4,
        KeyV => 5,
        KeyG => 6,
        KeyB => 7,
        KeyH => 8,
        KeyN => 9,
        KeyJ => 10,
        KeyM => 11,
        Comma => 12,
        KeyL => 13,
        Period => 14,
        Semicolon => 15,
        Slash => 16,
        KeyQ => 12,
        Digit2 => 13,
        KeyW => 14,
        Digit3 => 15,
        KeyE => 16,
        KeyR => 17,
        Digit5 => 18,
        KeyT => 19,
        Digit6 => 20,
        KeyY => 21,
        Digit7 => 22,
        KeyU => 23,
        KeyI => 24,
        Digit9 => 25,
        KeyO => 26,
        Digit0 => 27,
        KeyP => 28,
        BracketLeft => 29,
        Equal => 30,
        BracketRight => 31,
        _ => return None,
    })
}

/// The MIDI key a piano key plays in an octave. None for other keys and above the highest key.
pub fn key_of(key: Physical, octave: u8) -> Option<u8> {
    let midi = u32::from(octave) * 12 + u32::from(semitone(key)?);
    u8::try_from(midi).ok().filter(|midi| *midi <= 127)
}

/// "C-5", "F#3": the trackers' way. C-5 is MIDI key 60.
pub fn name(midi: u8) -> String {
    const NAMES: [&str; 12] = ["C-", "C#", "D-", "D#", "E-", "F-", "F#", "G-", "G#", "A-", "A#", "B-"];
    format!("{}{}", NAMES[usize::from(midi % 12)], midi / 12)
}

/// The other way round. Takes "C-5", "c5", "F#3", "Db4".
pub fn parse(text: &str) -> Option<u8> {
    let mut chars = text.trim().chars();
    let letter = chars.next()?.to_ascii_uppercase();
    let mut semitone: i32 = match letter {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    let rest: String = chars.collect();
    let rest = match rest.chars().next() {
        Some('#') => {
            semitone += 1;
            &rest[1..]
        }
        Some('b') => {
            semitone -= 1;
            &rest[1..]
        }
        Some('-') => &rest[1..],
        _ => &rest[..],
    };
    let octave: i32 = rest.parse().ok()?;
    u8::try_from(octave * 12 + semitone).ok().filter(|midi| *midi <= 127)
}

/// The notes that sound because keys are held down, so that each ends when its key comes up, whatever happened
/// to the octave or the instrument in between.
#[derive(Clone, Debug, Default)]
pub struct Held {
    notes: Vec<(Physical, u8, u8)>,
}

impl Held {
    /// A key went down: starts the note unless that key already holds one (the system repeats held keys).
    pub fn press(&mut self, link: &mut dyn Link, key: Physical, instrument: u8, midi: u8, velocity: f32) -> bool {
        if self.notes.iter().any(|(held, ..)| *held == key) {
            return false;
        }
        self.notes.push((key, instrument, midi));
        link.note_on(instrument, midi, velocity);
        true
    }

    /// A key came up: ends its note. False if it held none.
    pub fn release(&mut self, link: &mut dyn Link, key: Physical) -> bool {
        let Some(at) = self.notes.iter().position(|(held, ..)| *held == key) else {
            return false;
        };
        let (_, instrument, midi) = self.notes.remove(at);
        link.note_off(instrument, midi);
        true
    }

    /// Ends all of them: when the view is left or the window loses the keyboard.
    pub fn release_all(&mut self, link: &mut dyn Link) {
        for (_, instrument, midi) in self.notes.drain(..) {
            link.note_off(instrument, midi);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.notes.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hum_link::Fake;

    #[test]
    fn the_bottom_row_starts_at_c_and_the_top_row_an_octave_higher() {
        assert_eq!(key_of(Physical::KeyZ, 5), Some(60));
        assert_eq!(key_of(Physical::KeyS, 5), Some(61));
        assert_eq!(key_of(Physical::KeyM, 5), Some(71));
        assert_eq!(key_of(Physical::KeyQ, 4), Some(60));
        assert_eq!(key_of(Physical::Digit2, 4), Some(61));
        assert_eq!(key_of(Physical::Comma, 4), key_of(Physical::KeyQ, 4), "the bottom row runs on into the next octave");
    }

    #[test]
    fn keys_that_are_no_piano_keys_and_keys_above_the_top_play_nothing() {
        assert_eq!(key_of(Physical::KeyA, 5), None);
        assert_eq!(key_of(Physical::Digit1, 5), None);
        assert_eq!(key_of(Physical::KeyP, 9), None, "above MIDI key 127");
        assert_eq!(key_of(Physical::KeyZ, 9), Some(108));
    }

    #[test]
    fn notes_are_named_as_trackers_name_them() {
        assert_eq!(name(60), "C-5");
        assert_eq!(name(61), "C#5");
        assert_eq!(name(0), "C-0");
        assert_eq!(name(127), "G-10");
        for midi in 0..=127 {
            assert_eq!(parse(&name(midi)), Some(midi));
        }
        assert_eq!(parse("c5"), Some(60));
        assert_eq!(parse("Db4"), Some(49));
        assert_eq!(parse("H-2"), None);
        assert_eq!(parse("C-99"), None);
    }

    #[test]
    fn a_held_key_sounds_once_and_ends_the_note_it_started() {
        let mut fake = Fake::new();
        let mut held = Held::default();
        assert!(held.press(&mut fake, Physical::KeyZ, 3, 60, 0.8));
        assert!(!held.press(&mut fake, Physical::KeyZ, 3, 60, 0.8), "the system's repeat starts nothing");
        // The instrument changed while the key was down: the note that ends is still the one that began.
        assert!(held.release(&mut fake, Physical::KeyZ));
        assert!(!held.release(&mut fake, Physical::KeyZ));
        assert_eq!(fake.calls, ["note_on 3 60", "note_off 3 60"]);
    }

    #[test]
    fn leaving_ends_every_held_note() {
        let mut fake = Fake::new();
        let mut held = Held::default();
        held.press(&mut fake, Physical::KeyZ, 1, 60, 0.8);
        held.press(&mut fake, Physical::KeyX, 1, 62, 0.8);
        held.release_all(&mut fake);
        assert!(held.is_empty());
        assert_eq!(&fake.calls[2..], ["note_off 1 60", "note_off 1 62"]);
    }
}
