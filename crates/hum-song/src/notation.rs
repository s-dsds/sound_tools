//! Cells as text, the way a tracker shows them: `C-5 01 7F .. .. O40 ...` and `80~`.
//!
//! Writing is exact: what is written reads back as the same cell. Reading is forgiving, because people and
//! assistants write this by hand: empty parts at the end may be left out, an effect may follow the note directly,
//! lower case is fine, and `Db5`, `C5` and `off` are understood.

use crate::{Fx, Note, NoteCell, ParamCell};
use std::fmt;
use std::str::FromStr;

/// The highest key that has a name: B-9.
pub const TOP_KEY: u8 = 119;

const NAMES: [&str; 12] = ["C-", "C#", "D-", "D#", "E-", "F-", "F#", "G-", "G#", "A-", "A#", "B-"];

/// What could not be read, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotationError {
    /// From 1.
    pub line: usize,
    /// In characters, from 1.
    pub column: usize,
    pub message: String,
}

impl fmt::Display for NotationError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "line {}, column {}: {}", self.line, self.column, self.message)
    }
}

impl std::error::Error for NotationError {}

/// A word of a line and where it stands.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Word<'a> {
    pub text: &'a str,
    /// In characters, from 1.
    pub column: usize,
    /// More than one space before it: what follows belongs to the next column.
    pub gap: bool,
}

/// `first_column` is where `text` begins in its line.
pub(crate) fn words(text: &str, first_column: usize) -> Vec<Word<'_>> {
    let mut words = Vec::new();
    let mut spaces = 0;
    let mut open: Option<(usize, usize, bool)> = None;
    for (column, (at, letter)) in (first_column..).zip(text.char_indices()) {
        if letter.is_whitespace() {
            if let Some((start, column, gap)) = open.take() {
                words.push(Word { text: &text[start..at], column, gap });
                spaces = 0;
            }
            spaces += if letter == '\t' { 2 } else { 1 };
        } else if open.is_none() {
            open = Some((at, column, spaces > 1));
        }
    }
    if let Some((start, column, gap)) = open {
        words.push(Word { text: &text[start..], column, gap });
    }
    words
}

impl fmt::Display for Note {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match *self {
            Note::Empty => f.write_str("..."),
            Note::Key(key) if key <= TOP_KEY => write!(f, "{}{}", NAMES[usize::from(key % 12)], key / 12),
            Note::Key(_) => f.write_str("???"),
            Note::Off => f.write_str("==="),
            Note::Cut => f.write_str("^^^"),
            Note::Fade => f.write_str("~~~"),
        }
    }
}

fn is_run_of(text: &str, letter: char) -> bool {
    !text.is_empty() && text.len() <= 4 && text.chars().all(|c| c == letter)
}

/// One to four dots.
fn is_empty_part(text: &str) -> bool {
    is_run_of(text, '.')
}

impl FromStr for Note {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let upper = text.to_ascii_uppercase();
        match upper.as_str() {
            "OFF" => return Ok(Note::Off),
            "CUT" => return Ok(Note::Cut),
            "FADE" => return Ok(Note::Fade),
            _ if is_empty_part(text) => return Ok(Note::Empty),
            _ if is_run_of(text, '=') => return Ok(Note::Off),
            _ if is_run_of(text, '^') => return Ok(Note::Cut),
            _ if is_run_of(text, '~') => return Ok(Note::Fade),
            _ => {}
        }
        let wrong = || format!("\"{text}\" is not a note; write one like C-5 or F#4, or === (off), ^^^ (cut), ~~~ (fade), ...");
        let mut letters = upper.chars();
        let name = letters.next().ok_or_else(wrong)?;
        let step = NAMES.iter().position(|n| n.starts_with(name)).ok_or_else(wrong)? as i32;
        let rest = letters.as_str();
        let (shift, octave) = match rest.as_bytes().first() {
            Some(b'-') => (0, &rest[1..]),
            Some(b'#') => (1, &rest[1..]),
            Some(b'B') => (-1, &rest[1..]),
            _ => (0, rest),
        };
        if octave.is_empty() || !octave.bytes().all(|b| b.is_ascii_digit()) {
            return Err(wrong());
        }
        let key = octave.parse::<i32>().ok().filter(|&octave| octave <= 9).map(|octave| octave * 12 + step + shift);
        match key {
            Some(key) if (0..=i32::from(TOP_KEY)).contains(&key) => Ok(Note::Key(key as u8)),
            _ => Err(format!("\"{text}\" is out of range; notes go from C-0 to B-9, and C-5 is middle C")),
        }
    }
}

impl fmt::Display for Fx {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self.command {
            0 => f.write_str("..."),
            command if command.is_ascii_alphanumeric() => write!(f, "{}{:02X}", command as char, self.value),
            _ => write!(f, "?{:02X}", self.value),
        }
    }
}

impl FromStr for Fx {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        if is_empty_part(text) {
            return Ok(Fx::default());
        }
        let is_effect = text.len() == 3 && text.is_ascii() && text.as_bytes()[0].is_ascii_alphanumeric();
        match text.get(1..).and_then(hex).filter(|_| is_effect) {
            Some(value) => Ok(Fx { command: text.as_bytes()[0].to_ascii_uppercase(), value: value as u8 }),
            None => Err(format!("\"{text}\" is not an effect; write a letter and two hex digits, like O40")),
        }
    }
}

/// Hex digits and nothing else: `from_str_radix` alone would take a sign.
pub(crate) fn hex(text: &str) -> Option<u32> {
    let digits = !text.is_empty() && text.bytes().all(|b| b.is_ascii_hexdigit());
    u32::from_str_radix(text, 16).ok().filter(|_| digits)
}

/// One of the parts with two hex digits.
fn part(text: &str, what: &str, highest: u8) -> Result<Option<u8>, String> {
    if is_empty_part(text) {
        return Ok(None);
    }
    match hex(text) {
        Some(value) if text.len() <= 2 && value <= u32::from(highest) => Ok(Some(value as u8)),
        Some(_) if text.len() <= 2 => Err(format!("the {what} goes from 00 to {highest:02X}, not \"{text}\"")),
        _ => Err(format!("\"{text}\" is not the {what}: two hex digits or .. for none")),
    }
}

impl NoteCell {
    /// Parts of the cell up to the last one that is not empty: 0 to 7.
    pub(crate) fn parts(&self) -> usize {
        let there = [
            self.note != Note::Empty,
            self.instrument != 0,
            self.volume.is_some(),
            self.pan.is_some(),
            self.delay != 0,
            self.fx[0].command != 0,
            self.fx[1].command != 0,
        ];
        there.iter().rposition(|&there| there).map_or(0, |last| last + 1)
    }

    /// Without the empty parts at the end, but always with the note: `C-5 01`, `...`.
    pub fn short_text(&self) -> String {
        self.text_of(self.parts().max(1))
    }

    fn text_of(&self, parts: usize) -> String {
        let hex = |value: Option<u8>| value.map_or("..".to_owned(), |value| format!("{value:02X}"));
        let all = [
            self.note.to_string(),
            hex(Some(self.instrument).filter(|&i| i != 0)),
            hex(self.volume),
            hex(self.pan),
            hex(Some(self.delay).filter(|&d| d != 0)),
            self.fx[0].to_string(),
            self.fx[1].to_string(),
        ];
        all[..parts].join(" ")
    }

    /// Reads one cell from the front of the words and says how many it took. It ends where the cell is full, or
    /// where another note begins.
    pub(crate) fn read(words: &[Word]) -> Result<(Self, usize), (usize, String)> {
        let mut cell = Self::default();
        let mut place = 0;
        for (taken, word) in words.iter().enumerate() {
            let text = word.text;
            let is_effect = text.len() == 3 && text.is_ascii() && !text.as_bytes()[0].is_ascii_digit();
            if place > 0 && text.contains(['-', '#', '=', '^', '~']) && text.parse::<Note>().is_ok() {
                return Ok((cell, taken));
            }
            if (1..5).contains(&place) && is_effect {
                place = 5;
            }
            let wrong = |message| (word.column, message);
            match place {
                0 => cell.note = text.parse().map_err(wrong)?,
                1 => cell.instrument = part(text, "instrument", 0xFF).map_err(wrong)?.unwrap_or(0),
                2 => cell.volume = part(text, "volume", 0x7F).map_err(wrong)?,
                3 => cell.pan = part(text, "pan", 0x80).map_err(wrong)?,
                4 => cell.delay = part(text, "delay", 0xFF).map_err(wrong)?.unwrap_or(0),
                5 | 6 => cell.fx[place - 5] = text.parse().map_err(wrong)?,
                _ => return Ok((cell, taken)),
            }
            place += 1;
        }
        Ok((cell, words.len()))
    }
}

/// All seven parts: `C-5 01 7F .. .. O40 ...`.
impl fmt::Display for NoteCell {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.text_of(7))
    }
}

impl FromStr for NoteCell {
    type Err = NotationError;

    fn from_str(text: &str) -> Result<Self, NotationError> {
        let fail = |(column, message)| NotationError { line: 1, column, message };
        let words = words(text, 1);
        let (cell, taken) = Self::read(&words).map_err(fail)?;
        match words.get(taken) {
            Some(word) => Err(fail((word.column, format!("\"{}\" is too much for one cell", word.text)))),
            None => Ok(cell),
        }
    }
}

impl ParamCell {
    /// Two digits stand for the same two twice: `80` is 8080. A value that is not of that kind is written with four
    /// digits even in a column of two, so that nothing is lost.
    pub fn text(&self, digits: u8) -> String {
        let glide = if self.glide { "~" } else { "" };
        match self.value {
            None => format!("{}{glide}", if digits == 2 { ".." } else { "...." }),
            Some(value) if digits == 2 && value >> 8 == value & 0xFF => format!("{:02X}{glide}", value & 0xFF),
            Some(value) => format!("{value:04X}{glide}"),
        }
    }
}

/// Reads `80`, `8000`, `80~`, `..`.
impl FromStr for ParamCell {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let (digits, glide) = match text.strip_suffix('~') {
            Some(digits) => (digits, true),
            None => (text, false),
        };
        let value = match (digits.len(), hex(digits)) {
            (0, _) if glide => None,
            _ if is_empty_part(digits) => None,
            (1 | 2, Some(value)) => Some(value as u16 * 0x101),
            (4, Some(value)) => Some(value as u16),
            _ => return Err(format!("\"{text}\" is not a value: two or four hex digits, with ~ behind to glide, or .. for none")),
        };
        Ok(Self { value, glide })
    }
}
