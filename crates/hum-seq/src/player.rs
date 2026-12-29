//! The audio thread's side.

use crate::plan::Plan;
use crate::state::{Mode, State};
use crate::strip::Out;
use crate::{Event, EventKind, Sink};
use hum_song::{ParamTarget, PatternId};
use plugin_host::{LoopRange, Transport};
use std::sync::Arc;

/// Plays a [`Plan`]. It belongs on the audio thread: after [`new`](Self::new) nothing in it allocates, frees or waits.
///
/// Time goes on in [`segment`](Self::segment) only. Everything else happens between two segments, at the frame where
/// the next one begins; events sent then have frame 0 of it.
pub struct Player {
    pub(crate) plan: Arc<Plan>,
    pub(crate) state: State,
}

/// A stretch of time in which the tempo stays and the song does not jump.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Segment {
    pub frames: usize,
    /// Where the song is at the segment's first frame, with the tempo of the whole segment. This is the transport to
    /// give to devices: only the segment itself finds out that the song jumps or changes its tempo at its first frame.
    pub transport: Transport,
}

impl Player {
    /// Stopped, at the start of the song. Allocates all that will be needed for this and later plans.
    pub fn new(plan: Arc<Plan>, sample_rate: f64) -> Self {
        let state = State::new(&plan, sample_rate);
        Self { plan, state }
    }

    pub fn plan(&self) -> &Arc<Plan> {
        &self.plan
    }

    /// Goes on with the song as it is after an edit. The old plan is given back, to be dropped on another thread.
    ///
    /// The position stays. Notes sound on while the cell they came from is there and can be heard; the others are
    /// released at the next frame. The row that plays goes on with the cell it began with. If the song's own tempo,
    /// master volume or loop is another one, it is taken over; else what was set since stays.
    pub fn swap_plan(&mut self, new: Arc<Plan>) -> Arc<Plan> {
        self.state.follow(&self.plan, &new);
        std::mem::replace(&mut self.plan, new)
    }

    /// Plays the song from where it is, with the tempo and master volume it starts with. Does nothing if something
    /// plays already.
    pub fn play(&mut self) {
        if !self.state.playing {
            self.start_song();
        }
    }

    /// Ends the pattern that plays by itself and plays the song from where it was. Starts it if nothing plays.
    pub fn play_song(&mut self) {
        if !self.state.playing || self.state.mode != Mode::Song {
            self.start_song();
        }
    }

    /// Starts the song at a beat, whatever plays: it begins as after a stop, with the tempo and master volume it starts
    /// with, and not with what a command has left behind.
    pub fn play_song_from(&mut self, beat: f64) {
        let state = &mut self.state;
        state.let_go();
        state.mode = Mode::Song;
        state.begin(sane(beat));
    }

    fn start_song(&mut self) {
        let state = &mut self.state;
        let beat = if state.mode == Mode::Song { state.position() } else { state.song_beat };
        state.let_go();
        state.mode = Mode::Song;
        state.begin(beat);
    }

    /// Plays one pattern by itself, without the envelopes of the song, from a row on: once and then stops, or again and
    /// again. False if the song has no such pattern; then nothing changes.
    ///
    /// Beat 0 is the pattern's first row. The beats go on over the repeats.
    pub fn play_pattern(&mut self, pattern: PatternId, from_row: u32, looped: bool) -> bool {
        let Some(index) = self.plan.pattern(pattern) else { return false };
        let (rows, rows_per_beat) = (self.plan.patterns[index].score.source.rows, self.plan.patterns[index].rows_per_beat);
        let state = &mut self.state;
        if state.mode == Mode::Song {
            state.song_beat = state.position();
        }
        state.let_go();
        state.mode = Mode::Pattern { id: pattern, looped };
        state.begin(f64::from(from_row % rows) / rows_per_beat);
        true
    }

    /// Releases every note. A pattern that played by itself is left: the song is where it was before.
    pub fn stop(&mut self, sink: &mut dyn Sink) {
        self.state.frame = 0;
        self.state.stop(&self.plan, sink);
    }

    /// Moves the song to a beat. If it plays, it releases its notes there and goes on with the notes that start from
    /// the beat on; parameters get the values they have there. A pattern that plays by itself is not disturbed.
    pub fn seek(&mut self, beat: f64) {
        let (state, beat) = (&mut self.state, sane(beat));
        if state.mode != Mode::Song {
            state.song_beat = beat;
            return;
        }
        state.let_go();
        state.go_to(beat);
    }

    /// The part of the song to repeat, in beats. It counts from the next time the end is reached; a song that is
    /// already past the end plays on. Loops shorter than 1/64 of a beat are not played. Holds until a plan comes whose
    /// song has another loop than the plan before.
    pub fn set_loop(&mut self, range: Option<(f64, f64)>) {
        let state = &mut self.state;
        state.loop_range = range;
        if state.playing && state.start.is_none() {
            state.edge = state.find_edge(&self.plan).unwrap_or(crate::clock::NEVER);
            state.find_soonest(&self.plan);
        }
    }

    /// Sets a parameter as the user or a controller does, to a plain value, and what hangs on it through control cables.
    /// The events are marked `live`. The tempo set in this way is also the one the song starts with next time.
    pub fn set_param(&mut self, target: ParamTarget, value: f64, sink: &mut dyn Sink) {
        self.state.frame = 0;
        match self.plan.slot(target) {
            Some(slot) => {
                let value = self.plan.slots[slot].within(value);
                self.state.send(&self.plan, slot, value, true, sink);
                if self.state.playing && self.state.start.is_none() {
                    self.state.find_soonest(&self.plan);
                }
            }
            // Nothing in the song moves it or hangs on it.
            None => sink.event(target.machine, Event { frame: 0, live: true, kind: EventKind::ParamValue { id: target.param, value } }),
        }
    }

    pub fn is_playing(&self) -> bool {
        self.state.playing
    }

    /// The pattern that plays by itself, and the row it is at.
    pub fn audition(&self) -> Option<(PatternId, f64)> {
        let Mode::Pattern { id, .. } = self.state.mode else { return None };
        let pattern = &self.plan.patterns[self.plan.pattern(id)?];
        Some((id, (self.state.position() * pattern.rows_per_beat) % f64::from(pattern.score.source.rows)))
    }

    /// Where the song is at the next frame, as far as that is known before it is played: a change of tempo or a jump at
    /// that very frame is only in the transport of its [`Segment`].
    pub fn transport(&self) -> Transport {
        self.state.transport(&self.plan, self.state.now)
    }

    /// How often something found no room in the fixed lists and did not play or was not sent: more than
    /// [`MAX_COLUMNS`](crate::MAX_COLUMNS) note columns at one time, and the other `MAX_` numbers.
    pub fn lost(&self) -> u32 {
        self.state.lost
    }

    /// Plays on for at least one and at most `max_frames` frames, and says how many. It covers less than asked for where
    /// the tempo may change and where the song jumps: call it again for the rest.
    ///
    /// The events do not depend on how the time is cut into segments.
    pub fn segment(&mut self, max_frames: usize, sink: &mut dyn Sink) -> Segment {
        let (plan, state) = (&*self.plan, &mut self.state);
        let max_frames = max_frames.clamp(1, 1 << 30);
        let start = state.now;
        let mut end = start + max_frames as i64;
        state.frame = 0;
        if matches!(state.mode, Mode::Pattern { id, .. } if plan.pattern(id).is_none()) {
            state.stop(plan, sink);
        }
        if state.playing {
            if let Some(beat) = state.start.take() {
                state.seed(plan, beat);
                state.soonest = start;
            }
        }
        while state.playing && state.soonest < end {
            let due = state.soonest;
            if due > start && state.breaks_at(plan, due) {
                end = due;
                break;
            }
            (state.now, state.frame) = (due, (due - start) as u32);
            if state.edge == due && state.mode != Mode::Song {
                state.stop(plan, sink);
            } else {
                state.play_frame(plan, sink);
            }
        }
        if !state.playing {
            return Segment { frames: max_frames, transport: state.transport(plan, state.now) };
        }
        state.now = end;
        Segment { frames: (end - start) as usize, transport: state.transport(plan, start) }
    }
}

/// A beat that a song has.
fn sane(beat: f64) -> f64 {
    if beat.is_finite() { beat.max(0.0) } else { 0.0 }
}

impl State {
    pub fn position(&self) -> f64 {
        self.start.unwrap_or_else(|| self.clock.beat_at(self.now))
    }

    fn go_to(&mut self, beat: f64) {
        self.clock.place(self.now, beat);
        self.start = self.playing.then_some(beat);
    }

    fn begin(&mut self, beat: f64) {
        self.restore_master();
        self.playing = true;
        self.go_to(beat);
    }

    /// Events go to the present frame.
    fn stop(&mut self, plan: &Plan, sink: &mut dyn Sink) {
        self.take_back_offsets(plan, sink);
        self.let_go();
        let mut out = Out { sink, frame: self.frame, last_id: &mut self.last_id };
        for voice in self.leaving.drain(..) {
            out.release(&voice);
        }
        let beat = if self.mode == Mode::Song { self.position() } else { self.song_beat };
        self.strips.clear();
        self.lines.clear();
        self.envelopes.clear();
        self.mode = Mode::Song;
        self.playing = false;
        self.go_to(beat);
    }

    fn transport(&self, plan: &Plan, frame: i64) -> Transport {
        let beats_per_bar = f64::from(plan.beats_per_bar);
        let beats = self.clock.beat_at(frame);
        // The first frame of a bar may lie a hair before it.
        let bar = (beats / beats_per_bar + 1e-9).floor();
        let loop_range = self.valid_loop().filter(|_| self.mode == Mode::Song).map(|(start, end)| LoopRange {
            start_beats: start,
            end_beats: end,
            start_seconds: self.clock.seconds_in(start),
            end_seconds: self.clock.seconds_in(end),
        });
        Transport {
            playing: self.playing,
            recording: false,
            tempo: self.clock.tempo(),
            time_signature: (u16::from(plan.beats_per_bar), 4),
            position_beats: beats,
            position_seconds: self.clock.seconds_at(frame),
            bar_start_beats: bar * beats_per_bar,
            bar_number: bar as i32,
            loop_range,
        }
    }
}
