//! Frames to beats and back.

/// "Never", as a frame.
pub(crate) const NEVER: i64 = i64::MAX;

/// Part of a frame by which a beat may be late and still count as on time. It has to be larger than the rounding of
/// hours of counting, or a row that falls exactly on a frame would now and then come one frame late.
const SLACK: f64 = 1e-4;

/// Counts from an anchor: the last start, jump or change of tempo. Nothing is ever added up between anchors, so the
/// answers do not depend on how often it is asked.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Clock {
    rate: f64,
    tempo: f64,
    frames_per_beat: f64,
    /// The anchor. Frames are the player's own count, which never goes back.
    frame: i64,
    beat: f64,
    seconds: f64,
}

impl Clock {
    pub fn new(rate: f64, tempo: f64) -> Self {
        let mut clock = Self { rate, tempo: 0.0, frames_per_beat: 1.0, frame: 0, beat: 0.0, seconds: 0.0 };
        clock.take(tempo);
        clock
    }

    fn take(&mut self, tempo: f64) {
        // A song file can hold anything; a tempo of zero would never end.
        self.tempo = if tempo.is_finite() { tempo.clamp(1.0, 10_000.0) } else { 120.0 };
        self.frames_per_beat = 60.0 * self.rate / self.tempo;
    }

    pub fn tempo(&self) -> f64 {
        self.tempo
    }

    pub fn beat_at(&self, frame: i64) -> f64 {
        self.beat + (frame - self.frame) as f64 / self.frames_per_beat
    }

    pub fn seconds_at(&self, frame: i64) -> f64 {
        self.seconds + (frame - self.frame) as f64 / self.rate
    }

    /// How long a stretch of beats takes at the tempo of now.
    pub fn seconds_in(&self, beats: f64) -> f64 {
        beats * 60.0 / self.tempo
    }

    /// The first frame that is not before the beat.
    pub fn frame_of(&self, beat: f64) -> i64 {
        let frames = (beat - self.beat) * self.frames_per_beat - SLACK;
        // Rounds up by hand: `ceil` is a call on plain x86-64. The cast stops at the ends, so a beat at infinity is
        // `NEVER`.
        let whole = frames as i64;
        self.frame.saturating_add(if frames > whole as f64 { whole.saturating_add(1) } else { whole })
    }

    /// The beat up to which things are due before `frame`: `frame_of(beat) >= frame` for all later ones.
    pub fn due_before(&self, frame: i64) -> f64 {
        self.beat + ((frame - 1 - self.frame) as f64 + SLACK) / self.frames_per_beat
    }

    /// The song is at `beat` at `frame`. Its seconds are those of a song that has always had the tempo of now.
    pub fn place(&mut self, frame: i64, beat: f64) {
        self.frame = frame;
        self.beat = beat;
        self.seconds = self.seconds_in(beat);
    }

    /// `from` becomes `to`, at a frame that may lie a part of a frame after `from`. That part is kept: a loop whose
    /// length is no whole number of frames does not drift.
    pub fn jump(&mut self, frame: i64, from: f64, to: f64) {
        self.place(frame, to + (self.beat_at(frame) - from));
    }

    pub fn set_tempo(&mut self, frame: i64, tempo: f64) {
        (self.beat, self.seconds) = (self.beat_at(frame), self.seconds_at(frame));
        self.frame = frame;
        self.take(tempo);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_beat_falls_on_the_first_frame_that_is_not_before_it() {
        // 23040 frames in a beat.
        let clock = Clock::new(48_000.0, 125.0);
        assert_eq!(clock.frame_of(1.0), 23_040);
        assert_eq!(clock.frame_of(1.0 + 0.5 / 23_040.0), 23_041);
        assert_eq!(clock.frame_of(f64::INFINITY), NEVER);
    }

    #[test]
    fn rows_stay_on_their_frame_after_hours() {
        let mut clock = Clock::new(44_100.0, 147.0);
        // 18000 frames in a beat.
        clock.place(12_345, 3.0);
        for beat in (0..100_000).map(f64::from) {
            assert_eq!(clock.frame_of(3.0 + beat / 3.0), 12_345 + beat as i64 * 6_000);
        }
    }

    #[test]
    fn a_change_of_tempo_keeps_the_beat_and_the_seconds_of_its_frame() {
        let mut clock = Clock::new(48_000.0, 120.0);
        clock.set_tempo(36_000, 60.0);
        assert_eq!((clock.beat_at(36_000), clock.seconds_at(36_000)), (1.5, 0.75));
        assert_eq!((clock.beat_at(84_000), clock.seconds_at(84_000)), (2.5, 1.75));
    }

    #[test]
    fn a_loop_of_a_broken_number_of_frames_does_not_drift() {
        // A beat is 22153.846 frames.
        let mut clock = Clock::new(48_000.0, 130.0);
        for _ in 0..1000 {
            clock.jump(clock.frame_of(1.0), 1.0, 0.0);
        }
        assert_eq!(clock.frame_of(0.5), Clock::new(48_000.0, 130.0).frame_of(1000.5));
    }

    #[test]
    fn what_is_due_before_a_frame_and_what_is_not_meet_at_one_beat() {
        let clock = Clock::new(48_000.0, 133.0);
        for frame in [1, 77, 5_000, 900_001] {
            let edge = clock.due_before(frame);
            assert!(clock.frame_of(edge - 1e-9) < frame);
            assert_eq!(clock.frame_of(edge + 1e-9), frame);
        }
    }
}
