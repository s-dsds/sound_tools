//! Notes as a hand would play them, for the pattern editor: `feel`, `spread` and `phrase` of the tool `pattern_edit`, on any
//! columns and rows of a pattern.

use crate::song_tools::by_hand;
use hum_song::{Pattern, PatternId, Song};
use serde_json::json;
use std::ops::Range;

/// The feels there are.
pub const FEELS: [&str; 6] = ["Straight", "Pocket", "Laid Back", "Evening", "Upstroke", "Shuffle Light"];

/// What is done, and how much of it. Times are in milliseconds, shares in percent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum How<'a> {
    /// When and how hard each sixteenth comes.
    Feel { name: &'a str, push: f64, loose: f64, drift: f64, depth: f64, accent: f64, seed: f64 },
    /// The notes of a chord one after the other: `up`, `down` or `alternate`.
    Spread { ms: f64, direction: &'a str, seed: f64 },
    /// Volumes that swell to the middle of the rows and fall back.
    Phrase { ends: f64, middle: f64 },
}

/// The pattern as it is then, and what became of it in words. `places` are tracks and columns.
pub fn play(song: &Song, id: PatternId, places: &[(usize, usize)], rows: Range<u32>, how: &How) -> Result<(Pattern, String), String> {
    let (op, amount, args) = match *how {
        How::Feel { name, push, loose, drift, depth, accent, seed } => {
            let args = json!({"push": push, "loose": loose, "drift": drift, "depth": depth, "accent": accent, "seed": seed});
            ("feel", name.to_owned(), args)
        }
        How::Spread { ms, direction, seed } => ("spread", ms.to_string(), json!({"direction": direction, "seed": seed})),
        How::Phrase { ends, middle } => ("phrase", format!("{ends}-{middle}%"), json!({})),
    };
    by_hand(song, id, places, rows, op, &amount, &args)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hum_song::{Builder, Column, TrackSpec};

    #[test]
    fn a_part_of_a_pattern_is_played_by_hand_and_the_rest_stays() {
        let mut b = Builder::new("Hand", 120.0);
        let synth = b.synth("Keys", &[]);
        let number = b.instrument(synth);
        let text = "00: C-4  E-4  G-4\n04: C-4  E-4  G-4\n08: C-4  E-4  G-4";
        let id = b.pattern("A", 16, &[TrackSpec::notes("Keys", number, 3)], text);
        let song = b.song;
        let pattern = song.pattern(id).unwrap();
        let places = pattern.places();
        let cell = |pattern: &Pattern, column: usize, row: usize| match &pattern.tracks[0].columns[column] {
            Column::Notes(notes) => notes.cells[row],
            Column::Param(_) => unreachable!(),
        };
        for name in FEELS {
            let how = How::Feel { name, push: 5.0, loose: 0.0, drift: 0.0, depth: 100.0, accent: 100.0, seed: 1.0 };
            let (new, said) = play(&song, id, &places[..1], 4..8, &how).unwrap();
            assert!(said.contains(name) && cell(&new, 0, 4) != cell(pattern, 0, 4), "{said}");
            assert_eq!((cell(&new, 0, 0), cell(&new, 1, 4)), (cell(pattern, 0, 0), cell(pattern, 1, 4)));
        }
        let (new, said) = play(&song, id, &places, 0..16, &How::Spread { ms: 20.0, direction: "up", seed: 1.0 }).unwrap();
        assert!(cell(&new, 0, 0).delay == 0 && cell(&new, 1, 0).delay > 0 && cell(&new, 2, 0).delay > cell(&new, 1, 0).delay, "{said}");
        let (new, _) = play(&song, id, &places, 0..9, &How::Phrase { ends: 50.0, middle: 100.0 }).unwrap();
        assert_eq!([0, 4, 8].map(|row| cell(&new, 0, row).volume), [Some(64), Some(127), Some(64)]);
        assert!(play(&song, id, &places, 0..16, &How::Spread { ms: 400.0, direction: "up", seed: 1.0 }).is_err());
    }
}
