//! Beats to frames.

use plugin_host::Transport;

/// Parts of a frame. Differences this small are rounding errors of whoever computed the position.
const NOISE: f64 = 1e-3;
/// Frames. A position further off than this is a jump.
const JUMP: f64 = 1.5;

/// Counts frames from the last start, jump or change of tempo, so that nothing adds up.
#[derive(Clone, Copy)]
pub(crate) struct Clock {
    anchor: f64,
    tempo: f64,
    /// Frames for each beat.
    per_beat: f64,
    /// Frames since the anchor.
    pub now: i64,
}

/// What a new transport means for a clock that runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    /// Goes on as expected.
    On,
    /// At the place that was expected, but frames count anew.
    Retimed,
    Jump,
}

impl Clock {
    /// None if the transport makes no sense.
    pub fn new(transport: &Transport, sample_rate: f64) -> Option<Self> {
        let (anchor, tempo) = (transport.position_beats, transport.tempo);
        let sound = anchor.is_finite() && tempo.is_finite() && tempo > 0.0;
        sound.then(|| Self { anchor, tempo, per_beat: 60.0 / tempo * sample_rate, now: 0 })
    }

    pub fn beats(&self) -> f64 {
        self.anchor + self.now as f64 / self.per_beat
    }

    /// From the anchor to the beat, not rounded.
    fn exact(&self, beat: f64) -> f64 {
        (beat - self.anchor) * self.per_beat
    }

    /// The nearest frame, counted like `now`. The noise makes half a frame the same frame every time.
    pub fn frame_of(&self, beat: f64) -> i64 {
        (self.exact(beat) + 0.5 - NOISE).floor() as i64
    }

    /// How far the frame is behind the beat, in frames.
    pub fn behind(&self, beat: f64, frame: i64) -> f64 {
        frame as f64 - self.exact(beat)
    }

    /// Where a sound that is copied frame by frame begins. The noise goes the other way than in `frame_of`: a clip
    /// whose beat is halfway between two frames still begins with its first frame.
    pub fn whole(place: f64) -> f64 {
        (place + 0.5 + NOISE).floor()
    }

    /// Compares with where the song is now, and follows it.
    pub fn follow(&mut self, transport: &Transport, new: Self) -> Step {
        let off = ((transport.position_beats - self.beats()) * new.per_beat).abs();
        if off > JUMP {
            *self = new;
            Step::Jump
        } else if transport.tempo != self.tempo || off > NOISE {
            *self = new;
            Step::Retimed
        } else {
            Step::On
        }
    }
}
