use hum_song::{CableId, LaneId, MachineId, PatternId, SampleId, Song};

/// What the views share and no song file holds: where one is, and what typing does.
#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    /// The pattern that the pattern editor shows and "play pattern" plays.
    pub pattern: Option<PatternId>,
    /// The number of the instrument that typed notes get and that the piano keys play.
    pub instrument: u8,
    /// The octave of the lower piano row: its first key plays the C of this octave. C-5 is MIDI key 60.
    pub octave: u8,
    /// Rows the cursor moves down after a note or a value was typed. 0 stays.
    pub step: u8,
    /// How hard notes played on the computer keyboard are struck, 0 to 1.
    pub velocity: f32,
    /// Notes played while the song runs are written into the pattern that plays.
    pub record: bool,
    /// Views keep the place that plays in sight.
    pub follow: bool,
    /// What is selected in the machine view.
    pub machine: Option<MachineId>,
    pub cable: Option<CableId>,
    /// The sample that the sample editor shows.
    pub sample: Option<SampleId>,
    /// The cursor of the arrangement: a lane and a beat.
    pub lane: Option<LaneId>,
    pub beat: f64,
    /// The arrangement lies on its side (time runs to the right) instead of running down as in a tracker.
    pub horizontal: bool,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            pattern: None,
            instrument: 1,
            octave: 4,
            step: 1,
            velocity: 0.8,
            record: false,
            follow: true,
            machine: None,
            cable: None,
            sample: None,
            lane: None,
            beat: 0.0,
            horizontal: false,
        }
    }
}

impl Session {
    pub const MAX_OCTAVE: u8 = 9;

    /// Lets go of what the song no longer has, and picks a pattern, an instrument and a lane where none is
    /// chosen and the song has one. The program calls this whenever the song changed.
    pub fn settle(&mut self, song: &Song) {
        if self.pattern.is_none_or(|id| song.pattern(id).is_none()) {
            self.pattern = song.patterns.first().map(|pattern| pattern.id);
        }
        if song.instrument(self.instrument).is_none() {
            if let Some(first) = song.instruments.iter().map(|instrument| instrument.number).min() {
                self.instrument = first;
            }
        }
        if self.machine.is_some_and(|id| song.machine(id).is_none()) {
            self.machine = None;
        }
        if self.cable.is_some_and(|id| !song.cables.iter().any(|cable| cable.id == id)) {
            self.cable = None;
        }
        if self.sample.is_none_or(|id| song.sample(id).is_none()) {
            self.sample = song.samples.first().map(|sample| sample.id);
        }
        if self.lane.is_none_or(|id| song.lane(id).is_none()) {
            self.lane = song.lanes.first().map(|lane| lane.id);
        }
        self.octave = self.octave.min(Self::MAX_OCTAVE);
        self.beat = self.beat.max(0.0);
    }
}
