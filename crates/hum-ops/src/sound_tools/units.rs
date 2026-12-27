//! Numbers with their units, as people write them.

use super::args::short;
use hum_song::{ClipContent, Note, Pattern, Sample, Song};
use serde_json::Value;

/// A number and what stands behind it: `-6 dB`, `50ms`, `3 beats`.
fn split(text: &str) -> Option<(f64, String)> {
    let text = text.trim();
    let number = |c: char| c.is_ascii_digit() || matches!(c, '.' | '-' | '+');
    let end = text.find(|c| !number(c)).unwrap_or(text.len());
    let value: f64 = text[..end].parse().ok()?;
    value.is_finite().then(|| (value, text[end..].trim().to_lowercase()))
}

/// A level in dB: a number, `-6 dB`, or `200%` as on the old amplifiers.
pub(super) fn db(value: &Value, name: &str) -> Result<f64, String> {
    let wrong = || format!("\"{name}\" is a level like 12, \"+12 dB\" or \"400%\", not {}.", super::args::shown(value));
    let (number, unit) = match value {
        Value::Number(number) => (number.as_f64().ok_or_else(wrong)?, String::new()),
        Value::String(text) => split(text).ok_or_else(wrong)?,
        _ => return Err(wrong()),
    };
    match unit.as_str() {
        "" | "db" | "dbfs" | "lufs" => Ok(number),
        "%" | "percent" if number > 0.0 => Ok(20.0 * (number / 100.0).log10()),
        _ => Err(wrong()),
    }
}

/// A key as a note or a MIDI number, with a fraction in semitones: `C-5`, `F#3`, 60, 60.25.
pub(super) fn key(value: &Value, name: &str) -> Result<f64, String> {
    let number = value.as_f64().or_else(|| value.as_str().and_then(|text| text.trim().parse().ok()));
    match (number, value.as_str().map(|text| text.trim().parse::<Note>())) {
        (Some(key), _) if (0.0..=127.0).contains(&key) => Ok(key),
        (None, Some(Ok(Note::Key(key)))) => Ok(f64::from(key)),
        _ => Err(format!("\"{name}\" is a key like \"C-5\" (middle C, 60) or \"F#3\", not {}.", super::args::shown(value))),
    }
}

/// How long times are in one sample.
pub(super) struct Clock {
    pub rate: f64,
    pub frames: usize,
    pub tempo: f64,
    pub lpb: f64,
    /// Where slices begin, the first one at 0 among them.
    pub slices: Vec<usize>,
}

const TIMES: &str = "seconds as a number, or text like \"50 ms\", \"1200 frames\", \"2 beats\", \"3 rows\" (at the song's tempo), \"25%\", \"slice 5\" \
                     or \"end\"";

impl Clock {
    pub fn new(song: &Song, sample: &Sample) -> Self {
        Self {
            rate: f64::from(sample.rate.max(1)),
            frames: sample.frames as usize,
            tempo: song.tempo(),
            lpb: f64::from(song.lpb.max(1)),
            slices: std::iter::once(0).chain(sample.slices.iter().map(|at| *at as usize)).collect(),
        }
    }

    /// A length or a place, in frames, not cut to the sample.
    pub fn frames_in(&self, value: &Value, name: &str) -> Result<usize, String> {
        let wrong = || format!("\"{name}\" is {TIMES}, not {}.", super::args::shown(value));
        let (number, unit) = match value {
            Value::Number(number) => (number.as_f64().ok_or_else(wrong)?, String::new()),
            Value::String(text) => match text.trim().to_lowercase().as_str() {
                "end" => return Ok(self.frames),
                "start" => return Ok(0),
                text => match text.strip_prefix("slice") {
                    Some(number) => {
                        let number: usize = number.trim().parse().map_err(|_| wrong())?;
                        return self.slice(number).map(|range| range.start);
                    }
                    None => split(text).ok_or_else(wrong)?,
                },
            },
            _ => return Err(wrong()),
        };
        let beat = 60.0 / self.tempo.max(1.0) * self.rate;
        let frames = match unit.as_str() {
            "" | "s" | "sec" | "seconds" | "second" => number * self.rate,
            "ms" => number * self.rate / 1000.0,
            "frames" | "frame" | "samples" => number,
            "beats" | "beat" => number * beat,
            "rows" | "row" => number * beat / self.lpb,
            "%" => number / 100.0 * self.frames as f64,
            _ => return Err(wrong()),
        };
        if !(0.0..1e12).contains(&frames) {
            return Err(format!("\"{name}\" cannot be {}.", super::args::shown(value)));
        }
        Ok(frames.round() as usize)
    }

    /// A slice by its number, from 1.
    pub fn slice(&self, number: usize) -> Result<std::ops::Range<usize>, String> {
        let count = self.slices.len();
        if !(1..=count).contains(&number) {
            let few = if count == 1 { "is not sliced yet: do that first" } else { "has fewer slices" };
            return Err(format!("There is no slice {number}: the sample {few} ({count})."));
        }
        Ok(self.slices[number - 1]..self.slices.get(number).copied().unwrap_or(self.frames))
    }
}

/// Beats per bar of the song.
pub(super) fn bar(song: &Song) -> f64 {
    f64::from(song.beats_per_bar.max(1))
}

/// A beat as people count: `bar 17`, `bar 17 beat 3.5`.
pub(super) fn place(song: &Song, beat: f64) -> String {
    // Rounded first, so that a hair before a bar is that bar.
    let beat = (beat.max(0.0) * 100.0).round() / 100.0;
    let bar = bar(song);
    let (number, rest) = ((beat / bar).floor(), beat % bar);
    if rest == 0.0 { format!("bar {}", number + 1.0) } else { format!("bar {} beat {}", number + 1.0, ((rest + 1.0) * 100.0).round() / 100.0) }
}

/// A place in the song, in beats from its start: a number of beats, `bar 17`, `bar 17 beat 3`, `90 s`, `1:30`
/// (minutes and seconds), `Beat A:16` (a row of a pattern, where it is first played), `end` or the name of a marker.
pub(super) fn beat(song: &Song, value: &Value, name: &str) -> Result<f64, String> {
    let wrong = || {
        let markers = song.markers.iter().take(8).map(|marker| format!("\"{}\"", short(&marker.name))).collect::<Vec<_>>().join(", ");
        let markers = if markers.is_empty() { String::new() } else { format!(", or a marker ({markers})") };
        let shown = super::args::shown(value);
        format!("\"{name}\" is a beat counted from 0, or \"bar 17\", \"bar 17 beat 3\", \"90 s\", \"1:30\", \"Pattern:row\", \"end\"{markers}, not {shown}.")
    };
    let text = match value {
        Value::Number(number) => return number.as_f64().filter(|beat| *beat >= 0.0).ok_or_else(wrong),
        Value::String(text) => text.trim().to_lowercase(),
        _ => return Err(wrong()),
    };
    if let Some(marker) = song.markers.iter().find(|marker| marker.name.to_lowercase() == text) {
        return Ok(marker.at);
    }
    if let Some((name, row)) = text.rsplit_once(':') {
        let pattern = song.patterns.iter().find(|pattern| pattern.name.to_lowercase() == name.trim());
        if let (Some(pattern), Ok(row)) = (pattern, row.trim().parse::<u32>()) {
            return first_play(song, pattern, row);
        }
    }
    let from_one = |text: &str| text.trim().parse::<f64>().ok().filter(|number| *number >= 1.0 && number.is_finite()).map(|number| number - 1.0);
    let beat = if text == "end" {
        Some(song.length())
    } else if text == "start" {
        Some(0.0)
    } else if let Some(rest) = text.strip_prefix("bar") {
        let (bars, beats) = rest.split_once("beat").unwrap_or((rest, "1"));
        from_one(bars).zip(from_one(beats)).map(|(bars, beats)| bars * bar(song) + beats)
    } else if let Some((minutes, seconds)) = text.split_once(':') {
        let time = minutes.parse::<u32>().ok().zip(seconds.parse::<f64>().ok().filter(|seconds| (0.0..60.0).contains(seconds)));
        time.map(|(minutes, seconds)| beat_at(song, f64::from(minutes) * 60.0 + seconds))
    } else {
        match split(&text) {
            Some((beat, unit)) if beat >= 0.0 => match unit.as_str() {
                "" | "beats" | "beat" => Some(beat),
                "bars" => Some(beat * bar(song)),
                "s" | "sec" | "seconds" => Some(beat_at(song, beat)),
                _ => None,
            },
            _ => None,
        }
    };
    beat.filter(|beat| beat.is_finite() && *beat < 1e6).ok_or_else(wrong)
}

/// Where a row of a pattern is heard for the first time.
fn first_play(song: &Song, pattern: &Pattern, row: u32) -> Result<f64, String> {
    let lpb = f64::from(song.lpb_of(pattern));
    let rows = pattern.rows.max(1);
    if row > rows {
        return Err(format!("Pattern \"{}\" has only {rows} rows.", short(&pattern.name)));
    }
    let clips = song.lanes.iter().flat_map(|lane| &lane.clips);
    let starts = clips.filter_map(|clip| match clip.content {
        ClipContent::Pattern { pattern: id, first_row } if id == pattern.id => {
            // A clip that begins inside the pattern comes to the rows before that after its first turn.
            let rows = (row + rows - first_row % rows) % rows + if row == rows && first_row % rows == 0 { rows } else { 0 };
            Some(clip.start + f64::from(rows) / lpb).filter(|beat| *beat <= clip.end())
        }
        _ => None,
    });
    let first = starts.fold(f64::INFINITY, f64::min);
    if first.is_finite() { Ok(first) } else { Err(format!("Pattern \"{}\" is not played in the song, or not as far as row {row}.", short(&pattern.name))) }
}

/// The beat that is reached some seconds after the start, by the tempo that hum-song knows of.
pub(super) fn beat_at(song: &Song, seconds: f64) -> f64 {
    beat_after(song, 0.0, seconds)
}

pub(super) fn beat_after(song: &Song, from: f64, seconds: f64) -> f64 {
    let (mut low, mut high) = (from, from + 1.0);
    while song.seconds_between(from, high) < seconds && high < 1e6 {
        (low, high) = (high, from + (high - from) * 2.0);
    }
    for _ in 0..40 {
        let middle = (low + high) / 2.0;
        if song.seconds_between(from, middle) < seconds { low = middle } else { high = middle }
    }
    (high * 1e6).round() / 1e6
}

#[cfg(test)]
mod tests {
    use super::*;
    use hum_song::Builder;
    use serde_json::json;

    fn clock() -> Clock {
        Clock { rate: 48_000.0, frames: 96_000, tempo: 120.0, lpb: 4.0, slices: vec![0, 24_000, 48_000] }
    }

    #[test]
    fn levels_and_keys_are_read_as_people_write_them() {
        let near = |value: Value, want: f64| assert!((db(&value, "db").unwrap() - want).abs() < 0.01, "{value}");
        near(json!(12), 12.0);
        near(json!("+12dB"), 12.0);
        near(json!("-3.5 db"), -3.5);
        near(json!("400%"), 12.04);
        for value in [json!("loud"), json!("0%"), json!([1]), json!("5 Hz")] {
            assert!(db(&value, "db").unwrap_err().contains("+12 dB"));
        }
        assert_eq!((key(&json!("C-5"), "root"), key(&json!("f#3"), "root"), key(&json!(60.25), "root")), (Ok(60.0), Ok(42.0), Ok(60.25)));
        assert!(key(&json!("H-5"), "root").is_err() && key(&json!(200), "root").is_err());
    }

    #[test]
    fn times_in_a_sample_have_many_units() {
        let frames = |value: Value| clock().frames_in(&value, "from").unwrap();
        assert_eq!((frames(json!(0.5)), frames(json!("50 ms")), frames(json!("1200 frames"))), (24_000, 2400, 1200));
        assert_eq!((frames(json!("1 beat")), frames(json!("2 rows")), frames(json!("25%"))), (24_000, 12_000, 24_000));
        assert_eq!((frames(json!("slice 3")), frames(json!("end")), frames(json!("start"))), (48_000, 96_000, 0));
        assert_eq!(clock().slice(3), Ok(48_000..96_000));
        assert!(clock().slice(4).unwrap_err().contains("fewer slices (3)"));
        assert!(clock().frames_in(&json!("5 bananas"), "from").unwrap_err().contains("50 ms"));
        assert!(clock().frames_in(&json!(-1), "from").is_err());
    }

    #[test]
    fn places_in_a_song_are_beats_bars_times_and_markers() {
        let mut b = Builder::new("", 120.0);
        b.song.add_marker(64.0, "Drop").unwrap();
        let of = |value: Value| beat(&b.song, &value, "from").unwrap();
        assert_eq!((of(json!(12.5)), of(json!("bar 17")), of(json!("bar 2 beat 3")), of(json!("drop"))), (12.5, 64.0, 6.0, 64.0));
        assert_eq!((of(json!("90 s")), of(json!("1:30")), of(json!("8 bars")), of(json!("end"))), (180.0, 180.0, 32.0, 0.0));
        let why = beat(&b.song, &json!("the chorus"), "from").unwrap_err();
        assert!(why.contains("bar 17") && why.contains("\"Drop\""), "{why}");
        assert!(beat(&b.song, &json!("bar 0"), "from").is_err());
        let pattern = b.pattern("Beat: A", 16, &[], "");
        assert!(beat(&b.song, &json!("Beat: A:4"), "from").unwrap_err().contains("not played"));
        b.play(pattern, 8.0);
        assert_eq!((beat(&b.song, &json!("beat: a:4"), "from"), beat(&b.song, &json!("Beat: A:16"), "to")), (Ok(9.0), Ok(12.0)));
        assert!(beat(&b.song, &json!("Beat: A:17"), "from").unwrap_err().contains("only 16 rows"));
        assert_eq!((place(&b.song, 64.0), place(&b.song, 65.5), place(&b.song, 63.999_999)), ("bar 17".into(), "bar 17 beat 2.5".into(), "bar 17".into()));
    }

    #[test]
    fn random_text_is_refused_and_never_breaks_anything() {
        let song = Song::new();
        let letters: Vec<char> = "0123456789.-+%: abdeimnorstC#é\u{0}~∞".chars().collect();
        let mut seed = 5u32;
        for _ in 0..20_000 {
            let mut next = |n: usize| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 8) as usize % n
            };
            let text: String = (0..next(9)).map(|_| letters[next(letters.len())]).collect();
            let value = json!(text);
            let _ = (db(&value, "a"), key(&value, "a"), clock().frames_in(&value, "a"));
            if let Ok(beat) = beat(&song, &value, "a") {
                assert!(beat.is_finite() && beat >= 0.0, "{text:?} gave {beat}");
                place(&song, beat);
            }
        }
    }
}
