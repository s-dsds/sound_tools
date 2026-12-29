//! How many beats have gone by.

/// Differences from what the host says that are only its rounding.
const ROUNDING: f64 = 1e-6;
/// A song that is this many beats from where it should be has been moved.
const JUMP: f64 = 0.05;

/// Where the host's song is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Song {
    /// None while it stands still.
    pub beat: Option<f64>,
    pub bpm: f64,
}

/// What the song has done since it was last heard of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum News {
    None,
    Stopped,
    Moved,
}

/// Counts beats that never jump: at the tempo of the song, and put right by its beats while it plays. It counts
/// from anchors, so that it does not matter how often it is asked.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Clock {
    rate: f64,
    pub bpm: f64,
    /// Beats in a frame.
    pub step: f64,
    beats: f64,
    /// The song's own beat at the anchor.
    song: Option<f64>,
    frames: u64,
}

impl Clock {
    pub fn new(rate: f64) -> Self {
        Self { rate, bpm: 120.0, step: 2.0 / rate, beats: 0.0, song: None, frames: 0 }
    }

    fn gone(&self) -> f64 {
        self.frames as f64 * self.step
    }

    pub fn now(&self) -> f64 {
        self.at(0)
    }

    /// The beat `ahead` frames from now: the same to the last bit whenever it is asked for.
    #[inline]
    pub fn at(&self, ahead: u64) -> f64 {
        self.beats + (self.frames + ahead) as f64 * self.step
    }

    /// Seconds in a beat.
    pub fn spb(&self) -> f64 {
        60.0 / self.bpm
    }

    /// The beat of the song that goes with beat `own` of this clock, while it plays.
    pub fn offset(&self) -> Option<f64> {
        self.song.map(|song| song - self.beats)
    }

    pub fn pass(&mut self, frames: usize) {
        self.frames += frames as u64;
    }

    pub fn hear(&mut self, song: Song) -> News {
        let bpm = if song.bpm.is_finite() && song.bpm > 0.0 { song.bpm.clamp(10.0, 999.0) } else { self.bpm };
        let beat = song.beat.filter(|b| b.is_finite());
        if bpm != self.bpm {
            self.anchor();
            (self.bpm, self.step) = (bpm, bpm / 60.0 / self.rate);
        }
        match (self.song, beat) {
            (None, None) => News::None,
            (Some(_), None) => {
                self.song = None;
                News::Stopped
            }
            (None, Some(_)) => {
                self.anchor();
                self.song = beat;
                News::None
            }
            (Some(was), Some(beat)) => {
                let off = beat - (was + self.gone());
                if off.abs() <= ROUNDING {
                    return News::None;
                }
                self.anchor();
                self.song = Some(beat);
                if off.abs() > JUMP {
                    return News::Moved;
                }
                self.beats += off;
                News::None
            }
        }
    }

    fn anchor(&mut self) {
        let gone = self.gone();
        self.beats += gone;
        self.song = self.song.map(|song| song + gone);
        self.frames = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_follows_the_song_and_says_when_that_jumps_or_stops() {
        let mut clock = Clock::new(48_000.0);
        assert_eq!(clock.hear(Song { beat: Some(8.0), bpm: 120.0 }), News::None);
        clock.pass(24_000);
        assert!((clock.now() - 1.0).abs() < 1e-12);
        assert_eq!(clock.offset(), Some(8.0));
        // A host that reports its tempo a little late puts it right with its beats.
        assert_eq!(clock.hear(Song { beat: Some(9.01), bpm: 180.0 }), News::None);
        assert!((clock.now() - 1.01).abs() < 1e-12);
        clock.pass(16_000);
        assert!((clock.now() - 2.01).abs() < 1e-12);
        assert_eq!(clock.hear(Song { beat: Some(4.0), bpm: 180.0 }), News::Moved);
        assert!((clock.now() - 2.01).abs() < 1e-12, "it does not jump with it");
        assert_eq!(clock.hear(Song { beat: None, bpm: 180.0 }), News::Stopped);
        assert_eq!(clock.hear(Song { beat: None, bpm: f64::NAN }), News::None);
        assert_eq!((clock.offset(), clock.bpm), (None, 180.0));
    }
}
