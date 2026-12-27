//! Gains, pans, keys, times, rows and steps as people write them.

use super::names::{cut, short, unquote};
use hum_song::{Note, Song, TOP_KEY};

/// The shortest number with which `is_fine` is content, near `value`.
pub fn shortest(value: f64, is_fine: impl Fn(f64) -> bool) -> f64 {
    let rounded = (0..17).filter_map(|digits| format!("{value:.digits$e}").parse::<f64>().ok());
    rounded.into_iter().find(|&number| is_fine(number)).unwrap_or(value)
}

/// A number with at most so many digits behind the point, and none that say nothing.
pub fn number(value: f64, digits: usize) -> String {
    let text = format!("{value:.digits$}");
    let text = if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.') } else { &text };
    if text == "-0" { "0" } else { text }.to_owned()
}

pub fn parse_number(text: &str) -> Option<f64> {
    let text = text.trim().replace('\u{2212}', "-");
    // `parse` would also take "inf", "nan" and "1e5".
    let is_number = text.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'-' | b'+'));
    text.parse::<f64>().ok().filter(|number| is_number && number.is_finite())
}

/// The part before an `@` and the exact number behind it.
pub fn split_exact(text: &str) -> Option<(&str, f64)> {
    let (words, exact) = text.rsplit_once('@')?;
    Some((words.trim(), parse_number(exact)?))
}

const NO_GAIN: &str = "write a gain in decibels, like -6dB, 0dB or +3dB, or off for silence";

fn db_to_linear(db: f64) -> f32 {
    10f64.powf(db / 20.0) as f32
}

/// `-6dB`, `-6`, `off`, `50%`; with `@0.5` behind it exactly that. Linear.
pub fn read_gain(text: &str) -> Result<f32, String> {
    if let Some((words, exact)) = split_exact(text) {
        if read_gain(words).is_ok_and(|gain| words_for_gain(gain) == words_for_gain(exact as f32)) || words.is_empty() {
            return Ok(exact as f32);
        }
        return read_gain(words);
    }
    let lower = text.trim().to_lowercase();
    if ["off", "silent", "-inf", "-infdb", "-inf db"].contains(&lower.as_str()) {
        return Ok(0.0);
    }
    if let Some(share) = lower.strip_suffix('%').and_then(parse_number) {
        return Ok((share / 100.0) as f32);
    }
    let db = parse_number(lower.strip_suffix("db").unwrap_or(&lower));
    match db {
        Some(db) if (-200.0..=60.0).contains(&db) => Ok(db_to_linear(db)),
        _ => Err(format!("\"{}\" is not a gain: {NO_GAIN}.", short(text, 40))),
    }
}

/// Without the sign of a wave turned upside down, which is written as a word of its own.
fn words_for_gain(gain: f32) -> String {
    match gain.abs() {
        0.0 => "off".to_owned(),
        gain => format!("{}dB", number(20.0 * f64::from(gain).log10(), 1)),
    }
}

/// Reads back as the same number.
pub fn show_gain(gain: f32) -> String {
    let (gain, words) = (gain.abs(), words_for_gain(gain));
    if read_gain(&words) == Ok(gain) {
        return words;
    }
    format!("{words}@{}", shortest(gain.into(), |number| number as f32 == gain))
}

/// For people: `-6 dB`.
pub fn gain_in_words(gain: f32) -> String {
    let turned = if gain < 0.0 { " inverted" } else { "" };
    format!("{}{turned}", words_for_gain(gain).replace("dB", " dB"))
}

/// -1 left, 0 middle, 1 right; or `-30%`, `L30`, `R30`.
pub fn read_pan(text: &str) -> Result<f32, String> {
    let lower = text.trim().to_lowercase();
    let side = |letter: char, sign: f64| lower.strip_prefix(letter).and_then(parse_number).map(|number| sign * number / 100.0);
    let share = lower.strip_suffix('%').and_then(parse_number).map(|number| number / 100.0);
    let middle = ["c", "center", "centre", "middle"].contains(&lower.as_str()).then_some(0.0);
    let pan = side('l', -1.0).or(side('r', 1.0)).or(share).or(middle).or(parse_number(&lower));
    match pan {
        Some(pan) if (-1.0..=1.0).contains(&pan) => Ok(pan as f32),
        _ => Err(format!("\"{}\" is not a pan: from -1 (left) over 0 (middle) to 1 (right), like -0.3.", short(text, 40))),
    }
}

/// A key by its name in the patterns (`C-5` is MIDI 60), or by its MIDI number.
pub fn read_key(text: &str) -> Result<u8, String> {
    match text.trim().parse::<Note>() {
        Ok(Note::Key(key)) => Ok(key),
        _ => match text.trim().parse::<u8>() {
            Ok(key) if key <= 127 => Ok(key),
            _ => Err(format!("\"{}\" is not a key: write C-5 for middle C (MIDI 60), or a number from 0 to 127.", short(text, 40))),
        },
    }
}

pub fn show_key(key: u8) -> String {
    if key <= TOP_KEY {
        Note::Key(key).to_string()
    } else {
        key.to_string()
    }
}

/// Beats in a bar.
fn bar(song: &Song) -> f64 {
    f64::from(song.beats_per_bar.max(1))
}

const NO_TIME: &str = "write beats from the song's start (0, 64, 66.5), a bar counted from 1 (b17), or a bar and beats behind \
                       it (b17+2)";

/// A place in the song, in beats: `64`, `b17`, `b17+2.5`, or the name of a marker, also with beats behind it.
pub fn read_time(song: &Song, text: &str) -> Result<f64, String> {
    let wrong = || format!("\"{}\" is not a time: {NO_TIME}.", short(text, 40));
    let place = |text: &str| {
        let name = unquote(text);
        let lower = name.to_lowercase();
        let number = lower.strip_prefix("bar").or(lower.strip_prefix('b')).and_then(|rest| rest.trim().parse::<u32>().ok());
        let marker = || song.markers.iter().find(|marker| marker.name.eq_ignore_ascii_case(&name)).map(|marker| marker.at);
        match number {
            Some(number) if number > 0 => Some(f64::from(number - 1) * bar(song)),
            Some(_) => None,
            None => parse_number(&name).or_else(marker),
        }
    };
    let beat = match place(text) {
        Some(beat) => Some(beat),
        None => cut(text, "+").and_then(|(text, more)| Some(place(text)? + parse_number(more)?)),
    };
    beat.filter(|beat| (0.0..1e7).contains(beat)).ok_or_else(wrong)
}

/// `bar 17`, `bar 17 beat 3`: for the reader's eye, beside the exact beats.
pub fn bar_in_words(song: &Song, beat: f64) -> String {
    let bars = (beat / bar(song)).floor();
    match beat - bars * bar(song) {
        0.0 => format!("bar {}", bars + 1.0),
        rest => format!("bar {} beat {}", bars + 1.0, number(rest + 1.0, 2)),
    }
}

/// Minutes and seconds.
pub fn clock(seconds: f64) -> String {
    let seconds = seconds.max(0.0).round() as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

pub fn hex(text: &str) -> Option<u32> {
    let is_hex = !text.is_empty() && text.len() <= 4 && text.bytes().all(|b| b.is_ascii_hexdigit());
    u32::from_str_radix(text, 16).ok().filter(|_| is_hex)
}

/// The number of a row, in hex as on the screen.
pub fn read_row(text: &str, rows: u32) -> Result<u32, String> {
    let row = hex(text.trim()).ok_or_else(|| format!("\"{}\" is not a row: row numbers are hex, like 00, 0C or 1F.", short(text, 40)))?;
    if row >= rows {
        let last = rows.max(1) - 1;
        return Err(format!("There is no row {row:02X}: the pattern has {rows} rows, 00 to {last:02X}. Row numbers are hex: the 17th row is 10."));
    }
    Ok(row)
}

/// `10-1F`, both ends included; `08` alone is one row.
pub fn read_rows(text: &str, rows: u32) -> Result<std::ops::Range<u32>, String> {
    let (first, last) = text.split_once('-').unwrap_or((text, text));
    let (first, last) = (read_row(first, rows)?, read_row(last, rows)?);
    if first > last {
        return Err(format!("Rows go from the first to the last, like 00-0F, not {first:02X}-{last:02X}."));
    }
    Ok(first..last + 1)
}

/// An instrument's number, in hex as in the patterns. 0 stands for none.
pub fn read_instrument(text: &str) -> Result<u8, String> {
    let number = hex(text.trim()).filter(|&number| number <= 0xFF);
    number.map(|number| number as u8).ok_or_else(|| {
        format!("\"{}\" is not an instrument number: two hex digits, like 01 or 0A.", short(text, 40))
    })
}

/// How many rows one mark or note stands for: `1`, `2`, `0.5`, `4/3`.
pub fn read_step(text: &str) -> Result<f64, String> {
    let step = match text.split_once('/') {
        Some((a, b)) => parse_number(a).zip(parse_number(b)).map(|(a, b)| a / b),
        None => parse_number(text),
    };
    step.filter(|step| (0.01..=65536.0).contains(step)).ok_or_else(|| {
        format!("\"{}\" is not a step: write how many rows one mark takes, like 1, 2 or 4/3 (three marks in four rows).", short(text, 40))
    })
}

pub fn read_switch(text: &str) -> Result<bool, String> {
    match text.trim().to_lowercase().as_str() {
        "on" | "yes" | "true" | "1" => Ok(true),
        "off" | "no" | "false" | "0" => Ok(false),
        _ => Err(format!("\"{}\" is neither on nor off.", short(text, 40))),
    }
}

/// `3 notes`, `1 note`
pub fn count(number: usize, what: &str) -> String {
    format!("{number} {what}{}", if number == 1 { "" } else { "s" })
}

/// A time that reads back as the same: `b17`, `b17+2.5`, or beats where that would not be exact.
pub fn time_text(song: &Song, beat: f64) -> String {
    let bars = (beat / bar(song)).floor();
    let rest = shortest(beat - bars * bar(song), |rest| bars * bar(song) + rest == beat);
    if !(0.0..1e6).contains(&bars) || bars * bar(song) + rest != beat {
        beat.to_string()
    } else if rest == 0.0 {
        format!("b{}", bars + 1.0)
    } else {
        format!("b{}+{rest}", bars + 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gains_are_written_in_decibels_and_read_back_exactly() {
        assert_eq!(show_gain(1.0), "0dB");
        assert_eq!(read_gain("-6 dB"), Ok(db_to_linear(-6.0)));
        assert_eq!(read_gain("-6"), read_gain("-6dB"));
        assert_eq!(show_gain(read_gain("-14.5dB").unwrap()), "-14.5dB");
        for gain in [0.0, 1.0, 0.5, 0.123_456_7, 3.981, 1e-5, 0.7071] {
            let text = show_gain(gain);
            assert_eq!(read_gain(&text), Ok(gain), "{text}");
        }
        assert_eq!(show_gain(0.5), "-6dB@0.5");
        assert_eq!(read_gain("-3dB@0.5"), read_gain("-3dB"), "somebody changed the words and forgot the rest");
        assert!(read_gain("loud").unwrap_err().contains("-6dB"));
    }

    #[test]
    fn a_time_is_beats_or_a_bar_or_a_marker() {
        let mut song = Song::new();
        song.add_marker(64.0, "The Drop").unwrap();
        for (text, beat) in [("0", 0.0), ("66.5", 66.5), ("b1", 0.0), ("b17", 64.0), ("b17+2.5", 66.5), ("bar 2", 4.0), ("\"the drop\"", 64.0), ("The Drop+1", 65.0)] {
            assert_eq!(read_time(&song, text), Ok(beat), "{text}");
        }
        for text in ["b0", "-1", "later", "", "+", "b", "1e9", "nan", "99999999999"] {
            assert!(read_time(&song, text).is_err(), "{text}");
        }
        assert_eq!(bar_in_words(&song, 66.5), "bar 17 beat 3.5");
        assert_eq!((time_text(&song, 64.0), time_text(&song, 66.5)), ("b17".into(), "b17+2.5".into()));
        for beat in [0.0, 0.1, 63.3, 1.0 / 3.0, 1234.567, 1e6 + 0.1] {
            assert_eq!(read_time(&song, &time_text(&song, beat)), Ok(beat), "{}", time_text(&song, beat));
        }
    }

    #[test]
    fn rows_are_hex_and_a_row_too_many_says_so() {
        assert_eq!(read_rows("10-1F", 64), Ok(16..32));
        assert_eq!(read_rows("0C", 64), Ok(12..13));
        assert!(read_rows("40", 64).unwrap_err().contains("00 to 3F"));
        assert!(read_rows("1F-10", 64).is_err());
    }

    #[test]
    fn steps_can_be_fractions() {
        assert_eq!(read_step("4/3").unwrap(), 4.0 / 3.0);
        assert!(read_step("0").is_err() && read_step("1/0").is_err() && read_step("x").is_err());
    }

    #[test]
    fn keys_go_by_their_names_in_the_patterns() {
        assert_eq!(read_key("C-5"), Ok(60));
        assert_eq!(read_key("60"), Ok(60));
        assert_eq!((show_key(60), show_key(125)), ("C-5".into(), "125".into()));
        assert!(read_key("200").is_err());
    }

    #[test]
    fn numbers_are_as_short_as_they_can_be() {
        assert_eq!(shortest(0.300_000_011_920_928_96, |x| x as f32 == 0.3), 0.3);
        assert_eq!((number(12.50, 2), number(-0.001, 2), number(100.0, 0)), ("12.5".into(), "0".into(), "100".into()));
    }
}
