//! Where the song was a while ago, for machines whose sound arrives late: what they are told of the song has to fit the
//! sound that reaches them, or an effect that follows the beat is ahead of the music by all that its sound was held up.

use plugin_host::Transport;
use std::collections::VecDeque;

/// Changes that are remembered: as many as a tempo that glides makes in the longest wait there is, and more.
const ROOM: usize = 4096;

/// On the audio thread, which writes down whenever the song did not just go on.
pub(crate) struct Songs {
    /// The frame of the graph, and where the song was at it.
    changes: VecDeque<(u64, Transport)>,
    sample_rate: f64,
}

impl Songs {
    pub fn new(sample_rate: f64) -> Self {
        Self { changes: VecDeque::with_capacity(ROOM), sample_rate }
    }

    /// The song from this frame on, until the next note.
    pub fn note(&mut self, frame: u64, song: &Transport) {
        if let Some((since, last)) = self.changes.back() {
            if song.goes_on_from(&last.after((frame - since) as usize, self.sample_rate)) {
                return;
            }
        }
        if self.changes.len() == ROOM {
            self.changes.pop_front();
        }
        self.changes.push_back((frame, *song));
    }

    /// Where the song was at a frame. Before the first one known it stood still where it was to begin.
    pub fn at(&self, frame: Option<u64>) -> Transport {
        let after = frame.map_or(0, |frame| self.changes.partition_point(|(since, _)| *since <= frame));
        match (after.checked_sub(1).and_then(|at| self.changes.get(at)), frame) {
            (Some((since, song)), Some(frame)) => song.after((frame - since) as usize, self.sample_rate),
            _ => self.changes.front().map_or(Transport::default(), |(_, song)| Transport { playing: false, ..*song }),
        }
    }

    /// What changed after one frame and before another.
    pub fn between(&self, after: Option<u64>, before: u64) -> impl Iterator<Item = &(u64, Transport)> {
        let first = after.map_or(0, |frame| self.changes.partition_point(|(since, _)| *since <= frame));
        self.changes.range(first..).take_while(move |(since, _)| *since < before)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    fn song(beat: f64, tempo: f64) -> Transport {
        Transport::at(beat, tempo, (4, 4)).playing()
    }

    #[test]
    fn a_song_that_goes_on_is_one_entry_and_every_change_is_another() {
        let mut songs = Songs::new(RATE);
        assert!(!songs.at(Some(7)).playing);
        (0..10).for_each(|n| songs.note(4_800 * n, &song(8.0 + 0.2 * n as f64, 120.0)));
        assert_eq!(songs.changes.len(), 1);
        songs.note(48_000, &song(0.0, 120.0));
        songs.note(72_000, &song(1.0, 240.0));
        let beat = |frame| songs.at(Some(frame)).position_beats;
        assert!([(0, 8.0), (24_000, 9.0), (48_000, 0.0), (60_000, 0.5), (84_000, 2.0)].iter().all(|(at, want)| (beat(*at) - want).abs() < 1e-9));
        let before = songs.at(None);
        assert_eq!((before.playing, before.position_beats), (false, 8.0));
        assert_eq!(songs.between(Some(0), 72_001).map(|(at, _)| *at).collect::<Vec<_>>(), [48_000, 72_000]);
        assert_eq!(songs.between(None, 72_000).map(|(at, _)| *at).collect::<Vec<_>>(), [0, 48_000]);
    }

    #[test]
    fn the_oldest_changes_go_and_nothing_grows() {
        let mut songs = Songs::new(RATE);
        let room = songs.changes.capacity();
        (0..2 * ROOM as u64).for_each(|n| songs.note(64 * n, &song(0.0, 100.0 + n as f64)));
        assert_eq!((songs.changes.len(), songs.changes.capacity()), (ROOM, room));
        assert_eq!(songs.at(Some(64 * 5_000)).tempo, 5_100.0);
    }
}
