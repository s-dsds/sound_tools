//! Where the song is.

/// The part of the song that repeats.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LoopRange {
    pub start_beats: f64,
    pub end_beats: f64,
    pub start_seconds: f64,
    pub end_seconds: f64,
}

/// Tempo, position and what the transport does, at one frame. A beat is always a quarter note.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transport {
    pub playing: bool,
    pub recording: bool,
    /// Quarter notes per minute.
    pub tempo: f64,
    /// Upper and lower number.
    pub time_signature: (u16, u16),
    /// Stands still while the song is stopped.
    pub position_beats: f64,
    pub position_seconds: f64,
    /// Where the current bar began.
    pub bar_start_beats: f64,
    /// 0 is the first bar.
    pub bar_number: i32,
    /// Some while the loop is switched on.
    pub loop_range: Option<LoopRange>,
}

impl Default for Transport {
    fn default() -> Self {
        Self::at(0.0, 120.0, (4, 4))
    }
}

impl Transport {
    /// Stopped at a beat of a song that keeps one tempo and one time signature from its start.
    pub fn at(beats: f64, tempo: f64, time_signature: (u16, u16)) -> Self {
        let mut transport = Self {
            playing: false,
            recording: false,
            tempo,
            time_signature,
            position_beats: beats,
            position_seconds: beats * 60.0 / tempo,
            bar_start_beats: 0.0,
            bar_number: 0,
            loop_range: None,
        };
        transport.count_bars();
        transport
    }

    pub fn playing(self) -> Self {
        Self { playing: true, ..self }
    }

    pub fn beats_per_bar(&self) -> f64 {
        let (upper, lower) = self.time_signature;
        f64::from(upper.max(1)) * 4.0 / f64::from(lower.max(1))
    }

    /// The same some frames later. Does not jump at the end of the loop: a block ends there.
    pub fn after(mut self, frames: usize, sample_rate: f64) -> Self {
        if self.playing {
            let seconds = frames as f64 / sample_rate;
            self.position_seconds += seconds;
            self.position_beats += seconds * self.tempo / 60.0;
            self.count_bars();
        }
        self
    }

    /// The song is where it was to be by now, and does what it did: nobody started, stopped or moved it, and its tempo is
    /// the same.
    pub fn goes_on_from(&self, expected: &Self) -> bool {
        let state = |t: &Self| (t.playing, t.recording, t.tempo, t.time_signature, t.loop_range);
        (self.position_beats - expected.position_beats).abs() <= 1e-6 && state(self) == state(expected)
    }

    /// Moves on from the bar it has, so that earlier changes of the time signature do not matter.
    fn count_bars(&mut self) {
        let bars = ((self.position_beats - self.bar_start_beats) / self.beats_per_bar()).floor();
        self.bar_start_beats += bars * self.beats_per_bar();
        self.bar_number = self.bar_number.saturating_add(bars as i32);
    }
}
