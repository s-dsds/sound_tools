//! Listening: what is sent to be played, and where in the sound that is by now.

use hum_song::LoopMode;
use sample_kit::SampleData;
use std::ops::Range;
use std::sync::Arc;

/// A looped note lasts this many seconds if its key is held that long.
const LONGEST: f64 = 20.0;

/// Something that sounds. The engine does not say how far it is, so the clock does.
#[derive(Clone, Debug, PartialEq)]
pub struct Playing {
    /// The frame it began at.
    from: usize,
    /// Where it turns or ends.
    turn: Range<usize>,
    mode: Option<LoopMode>,
    /// Frames of the sound in a second.
    speed: f64,
    began: f64,
}

impl Playing {
    pub fn new(from: usize, turn: Range<usize>, mode: Option<LoopMode>, speed: f64, now: f64) -> Self {
        Self { from, turn, mode, speed, began: now }
    }

    /// The frame that sounds now; None once it is over.
    pub fn at(&self, now: f64) -> Option<usize> {
        let at = self.from + ((now - self.began).max(0.0) * self.speed) as usize;
        if at < self.turn.end {
            return Some(at);
        }
        let long = self.turn.len();
        let beyond = at - self.turn.start;
        match self.mode {
            Some(_) if long == 0 => None,
            Some(LoopMode::Forward) => Some(self.turn.start + beyond % long),
            Some(LoopMode::PingPong) => match beyond % (2 * long) {
                way if way < long => Some(self.turn.start + way),
                way => Some(self.turn.end - 1 - (way - long)),
            },
            None => None,
        }
    }
}

/// A part of a sound that plays `ratio` times as fast: the same samples, said to be at another rate.
pub fn pitched(data: &SampleData, range: Range<usize>, ratio: f64) -> Arc<SampleData> {
    let channels = data.channels().iter().map(|c| c[range.clone()].to_vec()).collect();
    Arc::new(SampleData::new(channels, data.sample_rate() * ratio))
}

/// From a frame into a loop and round it, written out for as long as a key may be held.
pub fn unrolled(data: &SampleData, from: usize, turn: Range<usize>, mode: LoopMode, ratio: f64) -> Arc<SampleData> {
    let wanted = (LONGEST * data.sample_rate() * ratio) as usize;
    let around = |c: &Vec<f32>| {
        let mut out = c[from.min(turn.end)..turn.end].to_vec();
        while out.len() < wanted && !turn.is_empty() {
            if mode == LoopMode::PingPong {
                out.extend(c[turn.clone()].iter().rev());
            }
            out.extend_from_slice(&c[turn.clone()]);
        }
        out
    };
    Arc::new(SampleData::new(data.channels().iter().map(around).collect(), data.sample_rate() * ratio))
}

/// There and back once, to be played round and round.
pub fn there_and_back(data: &SampleData, turn: Range<usize>) -> Arc<SampleData> {
    let both = |c: &Vec<f32>| c[turn.clone()].iter().chain(c[turn.clone()].iter().rev()).copied().collect();
    Arc::new(SampleData::new(data.channels().iter().map(both).collect(), data.sample_rate()))
}

/// What is around a range, without it: how it will sound once that is cut out.
pub fn joined(data: &SampleData, gap: Range<usize>, seconds: f64) -> Arc<SampleData> {
    let around = (seconds * data.sample_rate()) as usize;
    let end = (gap.end + around).min(data.frames());
    let join = |c: &Vec<f32>| [&c[gap.start.saturating_sub(around)..gap.start], &c[gap.end..end]].concat();
    Arc::new(SampleData::new(data.channels().iter().map(join).collect(), data.sample_rate()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> SampleData {
        SampleData::new(vec![(0..10).map(|i| i as f32).collect()], 10.0)
    }

    #[test]
    fn the_play_position_follows_the_clock_and_ends() {
        let playing = Playing::new(100, 100..200, None, 50.0, 3.0);
        assert_eq!(playing.at(3.0), Some(100));
        assert_eq!(playing.at(4.0), Some(150));
        assert_eq!(playing.at(5.1), None);
    }

    #[test]
    fn in_a_loop_the_position_goes_round_or_back_and_forth() {
        let round = Playing::new(0, 10..20, Some(LoopMode::Forward), 1.0, 0.0);
        assert_eq!([0.0, 19.0, 20.0, 35.0].map(|t| round.at(t)), [Some(0), Some(19), Some(10), Some(15)]);
        let back = Playing::new(0, 10..20, Some(LoopMode::PingPong), 1.0, 0.0);
        assert_eq!([19.0, 20.0, 29.0, 30.0].map(|t| back.at(t)), [Some(19), Some(19), Some(10), Some(10)]);
    }

    #[test]
    fn a_pitched_part_is_the_same_samples_at_another_rate() {
        let up = pitched(&data(), 2..5, 2.0);
        assert_eq!((up.channels()[0].as_slice(), up.sample_rate()), (&[2.0, 3.0, 4.0][..], 20.0));
    }

    #[test]
    fn a_held_note_runs_into_its_loop_and_round_it() {
        let held = unrolled(&data(), 0, 3..5, LoopMode::Forward, 1.0);
        assert_eq!(held.channels()[0][..9], [0.0, 1.0, 2.0, 3.0, 4.0, 3.0, 4.0, 3.0, 4.0]);
        assert!(held.duration() >= LONGEST);
        let held = unrolled(&data(), 0, 3..5, LoopMode::PingPong, 1.0);
        assert_eq!(held.channels()[0][..9], [0.0, 1.0, 2.0, 3.0, 4.0, 4.0, 3.0, 3.0, 4.0]);
        assert_eq!(there_and_back(&data(), 3..5).channels()[0], [3.0, 4.0, 4.0, 3.0]);
    }

    #[test]
    fn the_join_leaves_the_gap_out() {
        assert_eq!(joined(&data(), 3..6, 0.2).channels()[0], [1.0, 2.0, 6.0, 7.0]);
        assert_eq!(joined(&data(), 1..9, 1.0).channels()[0], [0.0, 9.0]);
    }
}
