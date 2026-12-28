//! How many cells there may be. Each one takes memory whether something is in it or not, and a few letters in a file
//! ask for thousands of them.

use crate::{Pattern, Song, MAX_ROWS};
use serde::de::IgnoredAny;
use serde::Deserialize;

/// In one pattern: 256 columns of the longest one.
const MOST_OF_PATTERN: u64 = 1 << 24;
/// In all patterns of a song, about 800 megabytes.
const MOST_OF_SONG: u64 = 1 << 26;

/// How many cells one pattern of this size has, if a pattern may have it.
pub(crate) fn check_size(name: &str, rows: u32, columns: usize) -> Result<u64, String> {
    let cells = u64::from(rows).saturating_mul(columns as u64);
    if cells > MOST_OF_PATTERN {
        return Err(format!("pattern \"{name}\" has {columns} columns of {rows} rows; a pattern holds at most {MOST_OF_PATTERN} cells"));
    }
    Ok(cells)
}

fn check_all(cells: u64) -> Result<(), String> {
    if cells > MOST_OF_SONG {
        return Err(format!("the patterns have {cells} cells together; a song holds at most {MOST_OF_SONG}"));
    }
    Ok(())
}

pub(crate) fn columns(pattern: &Pattern) -> usize {
    pattern.tracks.iter().map(|track| track.columns.len()).sum()
}

/// Whether the song may have a pattern of this size, instead of the one at this place or beside all others.
pub(crate) fn check_pattern(song: &Song, instead_of: Option<usize>, name: &str, rows: u32, columns: usize) -> Result<(), String> {
    let new = check_size(name, rows, columns)?;
    let cells = |pattern: &Pattern| u64::from(pattern.rows) * self::columns(pattern) as u64;
    let before = instead_of.map_or(0, |index| cells(&song.patterns[index]));
    // A song that has too many of them can still get smaller.
    if new <= before {
        return Ok(());
    }
    check_all(song.patterns.iter().map(|pattern| cells(pattern)).sum::<u64>() - before + new)
}

/// The text of a song, read only for the sizes of its patterns: no cell is made. What this cannot read is no song either.
#[derive(Deserialize)]
pub(crate) struct Sizes {
    #[serde(default)]
    patterns: Vec<PatternSize>,
}

#[derive(Deserialize)]
struct PatternSize {
    #[serde(default)]
    name: String,
    rows: u32,
    #[serde(default)]
    tracks: Vec<TrackSize>,
}

#[derive(Deserialize)]
struct TrackSize {
    #[serde(default)]
    columns: Vec<IgnoredAny>,
}

impl Sizes {
    pub fn check(&self) -> Result<(), String> {
        let mut all = 0;
        // Too many rows are refused with the pattern itself, and in words of their own.
        for pattern in self.patterns.iter().filter(|pattern| pattern.rows <= MAX_ROWS) {
            all += check_size(&pattern.name, pattern.rows, pattern.tracks.iter().map(|track| track.columns.len()).sum())?;
        }
        check_all(all)
    }
}
