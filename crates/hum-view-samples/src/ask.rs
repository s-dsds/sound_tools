//! What is asked before a command can run, and what may be typed as an answer.

use hum_screen::input::{Key, KeyEvent};
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    GoTo,
    InsertSilence,
    Amplify,
    Gain,
    NormaliseTo,
    Bits,
    Pitch,
    Shift,
    Stretch,
    StretchBeats,
    Rate,
    LoopFade,
    SliceEven,
    SliceBeats,
    Rename,
    Root,
    Tune,
}

impl Ask {
    pub fn title(self) -> &'static str {
        match self {
            Ask::GoTo => "Go to",
            Ask::InsertSilence => "Insert silence",
            Ask::Amplify => "Amplify",
            Ask::Gain => "Gain",
            Ask::NormaliseTo => "Normalise",
            Ask::Bits => "Reduce bits",
            Ask::Pitch => "Speed",
            Ask::Shift => "Pitch",
            Ask::Stretch | Ask::StretchBeats => "Time-stretch",
            Ask::Rate => "Resample",
            Ask::LoopFade => "Crossfade the loop",
            Ask::SliceEven => "Slice evenly",
            Ask::SliceBeats => "Slice by beats",
            Ask::Rename => "Name of the sample",
            Ask::Root => "Root key",
            Ask::Tune => "Fine tune",
        }
    }

    pub fn message(self) -> &'static str {
        match self {
            Ask::GoTo => "A frame, 1.5s or 4b (beats from the start). Two places select what lies between them.",
            Ask::InsertSilence => "Seconds, or beats as 2b.",
            Ask::Amplify => "Percent. The number shown just does not clip; anything above cuts the tops off flat, 1000 and more as you like.",
            Ask::Gain => "dB, up or down.",
            Ask::NormaliseTo => "The new peak in dB; 0 is full level.",
            Ask::Bits => "2 to 16 bits.",
            Ask::Pitch => "Semitones, faster or slower like a record.",
            Ask::Shift => "Semitones. The length stays.",
            Ask::Stretch => "Percent of the length: 200 is twice as long. The pitch stays.",
            Ask::StretchBeats => "Beats that it shall last at the song's tempo. The pitch stays.",
            Ask::Rate => "Samples in a second. It sounds the same, less the highs that no longer fit.",
            Ask::LoopFade => "Milliseconds.",
            Ask::SliceEven => "How many slices.",
            Ask::SliceBeats => "Beats in a slice at the song's tempo: 1, 0.5, 1/4.",
            Ask::Rename => "",
            Ask::Root => "The key at which it plays at its own speed: C-5, F#3.",
            Ask::Tune => "Hundredths of a semitone.",
        }
    }

    /// Digits then count by their place too, for layouts that type them with shift.
    pub fn is_number(self) -> bool {
        !matches!(self, Ask::Rename | Ask::Root)
    }
}

/// The key as a number field reads it: the digit of its place, unless it types something a number may hold.
pub fn as_number_key(event: &KeyEvent) -> KeyEvent {
    let plain = matches!(event.key, Key::Char(ch) if ch.is_ascii_alphanumeric() || "-+.,/ ".contains(ch));
    match event.digit().and_then(|digit| char::from_digit(digit, 10)) {
        Some(digit) if !plain && event.typed_text().is_some() => KeyEvent { down: event.down, ..KeyEvent::typed(digit) },
        _ => event.clone(),
    }
}

/// A number as people type them: with a point or a comma, or as a fraction.
pub fn number(text: &str) -> Option<f64> {
    let text = text.trim().trim_end_matches(['%', ' ']).replace(',', ".");
    let value = match text.split_once('/') {
        Some((a, b)) => a.trim().parse::<f64>().ok()? / b.trim().parse::<f64>().ok()?,
        None => text.parse().ok()?,
    };
    value.is_finite().then_some(value)
}

/// A place or a length in a sound.
#[derive(Clone, Copy, Debug)]
pub struct Clock {
    pub rate: f64,
    pub tempo: f64,
}

impl Clock {
    pub fn seconds(&self, frames: usize) -> f64 {
        frames as f64 / self.rate
    }

    pub fn beats(&self, frames: usize) -> f64 {
        self.seconds(frames) * self.tempo / 60.0
    }

    pub fn beats_to_seconds(&self, beats: f64) -> f64 {
        beats * 60.0 / self.tempo
    }

    /// Seconds as "1.5", "1.5s", "1500ms" or beats as "2b".
    pub fn length(&self, text: &str) -> Option<f64> {
        let text = text.trim();
        if let Some(beats) = text.strip_suffix('b') {
            return Some(self.beats_to_seconds(number(beats)?));
        }
        if let Some(ms) = text.strip_suffix("ms") {
            return Some(number(ms)? / 1000.0);
        }
        number(text.strip_suffix('s').unwrap_or(text))
    }

    /// A frame: a plain number is one, "1.5s" and "4b" are times.
    fn frame(&self, text: &str) -> Option<usize> {
        let time = text.ends_with(['s', 'b']);
        let frame = if time { self.length(text)? * self.rate } else { number(text)? };
        (frame >= 0.0).then(|| frame.round() as usize)
    }

    /// One place, or two as what lies between them.
    pub fn places(&self, text: &str) -> Option<Range<usize>> {
        let places = text.split_whitespace().map(|text| self.frame(text)).collect::<Option<Vec<_>>>()?;
        match places[..] {
            [at] => Some(at..at),
            [a, b] => Some(a.min(b)..a.max(b)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hum_screen::input::{Mods, Physical};

    #[test]
    fn numbers_are_read_as_people_type_them() {
        let read = ["400", " 6,5 ", "1/4", "-3.2", "200 %"].map(number);
        assert_eq!(read, [Some(400.0), Some(6.5), Some(0.25), Some(-3.2), Some(200.0)]);
        assert_eq!(["", "abc", "1/0", "inf"].map(number), [None; 4]);
    }

    #[test]
    fn places_are_frames_seconds_or_beats() {
        let clock = Clock { rate: 1000.0, tempo: 120.0 };
        assert_eq!(clock.places("250"), Some(250..250));
        assert_eq!(clock.places("1.5s 4b"), Some(1500..2000));
        assert_eq!(clock.places("900 100"), Some(100..900));
        assert_eq!((clock.places("x"), clock.places(""), clock.places("-4")), (None, None, None));
        assert_eq!((clock.length("20ms"), clock.length("1b"), clock.length("2")), (Some(0.02), Some(0.5), Some(2.0)));
    }

    #[test]
    fn a_french_top_row_types_digits_into_a_number() {
        let key = |ch, place| as_number_key(&KeyEvent::typed(ch).at(place)).text;
        assert_eq!(key('é', Physical::Digit2).as_deref(), Some("2"));
        assert_eq!(key('-', Physical::Digit6).as_deref(), Some("-"));
        assert_eq!(key('b', Physical::KeyB).as_deref(), Some("b"));
        let select_all = KeyEvent::typed('a').at(Physical::KeyQ).with(Mods::CTRL);
        assert_eq!(as_number_key(&select_all), select_all);
    }
}
