//! How a song is written down for assistants and scripts, on top of hum-song's notation for cells.
//!
//! * [`names`]: quotes, words and comments of a line; the nearest right names for a wrong one.
//! * [`find`]: from a name to a part of the song and back.
//! * [`units`] and [`value`]: gains, times, rows, and the values of parameters in their own words.
//! * [`head`], [`grid`], [`pattern`] and [`strokes`]: the text of a pattern.
//! * [`emptied`]: what a line of such a text took away.
//! * [`ringing`]: chords that a line of it half ends.
//! * [`points`] and [`sequence`]: curves over time, and lanes of clips.
//! * [`song_out`], [`song_in`] and [`settings`]: the text of a whole song.
//!
//! What is written here reads back as the same song. Reading is forgiving where that cannot mislead.

pub(crate) mod cable;
pub(crate) mod emptied;
pub(crate) mod find;
pub(crate) mod grid;
pub(crate) mod head;
pub(crate) mod machine;
pub(crate) mod names;
pub(crate) mod pattern;
pub(crate) mod points;
pub(crate) mod ringing;
pub(crate) mod sequence;
pub(crate) mod settings;
pub(crate) mod song_in;
pub(crate) mod song_out;
pub(crate) mod strokes;
pub(crate) mod units;
pub(crate) mod value;

#[cfg(test)]
pub(crate) mod samples;
#[cfg(test)]
mod test_pattern;
#[cfg(test)]
mod test_song;
