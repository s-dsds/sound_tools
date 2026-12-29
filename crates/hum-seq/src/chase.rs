//! Beginning in the middle of a song as if it had been played up to there.
//!
//! [`Arrival::at`] lets a player of its own go through the song without a sound, on any thread but the audio thread, up
//! to a beat. What that player then knows is all there: the notes that are held, how far they were bent and faded, what the
//! columns remember, the tempo and the master volume, where every parameter was left. [`Player::arrive`] takes it over.
//!
//! A note that is held begins again at the beat, for no machine can be put into the middle of one. Who renders lets the
//! song begin a while before the place that is asked for ([`Arrival::run_up`]), so that this is over by then, and
//! echoes, rooms and compressors are where they would be.

use crate::plan::Plan;
use crate::state::{Mode, State};
use crate::strip::{Out, Voice};
use crate::{Event, EventKind, Expression, Player, Sink, Transport};
use hum_song::{CableId, MachineId, ParamTarget};
use std::collections::HashMap;
use std::sync::Arc;

/// Frames that the silent player goes at one time.
const STEP: usize = 512;
/// How many times faster than now a song may become from one frame to the next, as in the engine.
const FASTER: i64 = 50;

/// A player that goes through a song without a sound, and what it sent.
pub(crate) struct Silent {
    pub player: Player,
    pub log: Log,
    sample_rate: f64,
    /// The beats and seconds on the way.
    way: Vec<(f64, f64)>,
}

/// What the player sent, as far as it matters later.
#[derive(Default)]
pub(crate) struct Log {
    params: HashMap<ParamTarget, f64>,
    cables: HashMap<CableId, f32>,
    /// Notes that began in this segment: their ids, and the frames.
    fresh: Vec<(i32, u32)>,
    over: Vec<(i32, u32)>,
    /// The beat at which each note began that has not ended.
    pub began: HashMap<i32, f64>,
    /// Beats from and to which the notes sounded that have ended.
    past: Vec<(f64, f64)>,
    /// The beats at which notes ended, for whoever asks. To be emptied by them.
    pub ended: Option<HashMap<i32, f64>>,
}

impl Sink for Log {
    fn event(&mut self, machine: MachineId, event: Event) {
        match event.kind {
            EventKind::ParamValue { id, value } => _ = self.params.insert(ParamTarget { machine, param: id }, value),
            EventKind::NoteOn { note, .. } => self.fresh.push((note.id, event.frame)),
            EventKind::NoteOff { note, .. } | EventKind::NoteChoke { note } => self.over.push((note.id, event.frame)),
            _ => {}
        }
    }

    fn cable_gain(&mut self, cable: CableId, _frame: u32, gain: f32) {
        self.cables.insert(cable, gain);
    }
}

impl Silent {
    /// At the start of the song, which has no loop now.
    pub fn new(plan: &Arc<Plan>, sample_rate: f64) -> Self {
        let mut player = Player::new(plan.clone(), sample_rate);
        player.set_loop(None);
        player.play_song_from(0.0);
        Self { player, log: Log::default(), sample_rate, way: Vec::new() }
    }

    /// Plays on to the first frame that is not before the beat. What happens at the beat itself is still to come.
    pub fn go(&mut self, beat: f64) {
        let mut probed = false;
        loop {
            let place = self.player.transport();
            self.way.push((place.position_beats, place.position_seconds));
            let ahead = frames_between(&place, beat, self.sample_rate);
            if ahead == 0 {
                break;
            }
            // Whether the tempo changes at the very next frame is only known once that one is played.
            let near = ahead <= FASTER * STEP as i64;
            let most = if near && !probed { 1 } else { ahead.min(STEP as i64) as usize };
            probed = near && !probed;
            let place = self.player.segment(most, &mut self.log).transport;
            let at = |frame: u32| place.position_beats + f64::from(frame) / self.sample_rate * place.tempo / 60.0;
            for (id, frame) in self.log.fresh.drain(..) {
                self.log.began.insert(id, at(frame));
            }
            for (id, frame) in self.log.over.drain(..) {
                if let Some(began) = self.log.began.remove(&id) {
                    self.log.past.push((began, at(frame)));
                }
                if let Some(ended) = &mut self.log.ended {
                    ended.insert(id, at(frame));
                }
            }
        }
    }
}

struct Nowhere;

impl Sink for Nowhere {
    fn event(&mut self, _machine: MachineId, _event: Event) {}
}

/// A song that was played, unheard, up to a beat.
pub struct Arrival {
    plan: Arc<Plan>,
    state: State,
    beat: f64,
    params: Vec<(ParamTarget, f64)>,
    cables: Vec<(CableId, f32)>,
    /// Beats from and to which every note sounded; to infinity those that are held.
    notes: Vec<(f64, f64)>,
    /// The beats and seconds on the way here.
    way: Vec<(f64, f64)>,
}

impl Arrival {
    /// Plays the song from its start, without its loop, to the first frame that is not before the beat. What happens at the
    /// beat itself is still to come.
    pub fn at(plan: &Arc<Plan>, sample_rate: f64, beat: f64) -> Self {
        let beat = if beat.is_finite() { beat.max(0.0) } else { 0.0 };
        let mut silent = Silent::new(plan, sample_rate);
        silent.go(beat);
        let Silent { player, log, way, .. } = silent;
        let mut state = player.into_state();
        drop_ending(plan, &mut state);
        let held = state.voices().filter_map(|voice| log.began.get(&voice.note.id));
        let notes = log.past.into_iter().chain(held.map(|began| (*began, f64::INFINITY))).collect();
        let mut params: Vec<_> = log.params.into_iter().collect();
        params.sort_by_key(|(target, _)| (target.machine.0, target.param));
        let mut cables: Vec<_> = log.cables.into_iter().collect();
        cables.sort_by_key(|(cable, _)| cable.0);
        Self { plan: plan.clone(), state, beat, params, cables, notes, way }
    }

    pub fn beat(&self) -> f64 {
        self.beat
    }

    /// Where the song has to begin so that it runs for at least so many seconds before this beat, and the notes that are
    /// held here, or were until shortly before and still ring in a room, begin as they were written. For those it goes
    /// back up to `most` seconds. At the start of a bar.
    pub fn run_up(&self, least: f64, most: f64) -> f64 {
        let end = self.way.last().map_or(0.0, |(_, seconds)| *seconds);
        let ago = |seconds: f64| {
            let place = self.way.partition_point(|(_, at)| *at <= end - seconds);
            if place == 0 { 0.0 } else { self.way[place - 1].0 }
        };
        let bar = f64::from(self.plan.beats_per_bar.max(1));
        let bar_of = |beat: f64| ((beat + 1e-6) / bar).floor() as i64;
        // Half of the least time is enough for a room to forget a note.
        let heard = ago(least / 2.0);
        let is_cut = |start: f64, (began, ended): &(f64, f64)| *began < start - 1e-3 && *ended > heard.max(start);
        let cut = |start: f64| self.notes.iter().filter(|note| is_cut(start, note)).count();
        // The nearest bar that cuts no such note in two, or else the farthest one of those that cut the fewest.
        let mut best = (usize::MAX, 0.0);
        for number in (bar_of(ago(most))..=bar_of(ago(least))).rev() {
            let start = number as f64 * bar;
            let count = cut(start);
            if count <= best.0 {
                best = (count, start);
            }
            if count == 0 {
                break;
            }
        }
        best.1
    }

    /// Leaves out the notes of these machines: what they play goes on by itself, and is over or would come at the wrong time.
    pub fn without(mut self, machines: impl Fn(MachineId) -> bool) -> Self {
        for strip in &mut self.state.strips {
            strip.voice.take_if(|voice| machines(voice.machine));
        }
        self
    }
}

/// The first frame that is not before the beat, counted from this place.
fn frames_between(place: &Transport, beat: f64, sample_rate: f64) -> i64 {
    let frames = (beat - place.position_beats) * 60.0 * sample_rate / place.tempo - 1e-4;
    frames.ceil().max(0.0) as i64
}

/// Lets go of the notes that end with the very next frame: to begin them there would be heard as a click.
fn drop_ending(plan: &Arc<Plan>, state: &mut State) {
    let mut next = Player::with_state(plan.clone(), state.clone());
    next.segment(1, &mut Nowhere);
    let after = next.into_state();
    for strip in &mut state.strips {
        strip.voice.take_if(|voice| !after.voices().any(|other| other.origin == voice.origin));
    }
}

impl Player {
    /// Plays the song on from where `arrival` got to, whatever plays: its notes are released, those that are held there
    /// begin, and every parameter that the song has moved until there gets its value. For the audio thread; the box is to be
    /// dropped on another one. False, and nothing happens, if it was made for another plan.
    pub fn arrive(&mut self, arrival: &mut Arrival, sink: &mut dyn Sink) -> bool {
        if !Arc::ptr_eq(&arrival.plan, &self.plan) {
            return false;
        }
        self.state.let_go();
        std::mem::swap(&mut self.state, &mut arrival.state);
        let (state, past) = (&mut self.state, &mut arrival.state);
        (state.last_id, state.lost, state.loop_range) = (past.last_id, past.lost, past.loop_range);
        (state.first_tempo, state.first_volume) = (past.first_tempo, past.first_volume);
        state.frame = 0;
        let mut out = Out { sink, frame: 0, last_id: &mut state.last_id };
        for &(target, value) in &arrival.params {
            out.send(target.machine, EventKind::ParamValue { id: target.param, value });
        }
        for &(cable, gain) in &arrival.cables {
            out.sink.cable_gain(cable, 0, gain);
        }
        for voice in past.leaving.drain(..) {
            out.release(&voice);
        }
        for voice in state.strips.iter_mut().filter_map(|strip| strip.voice.as_mut()) {
            voice.begin_again(&mut out);
        }
        let is_known = |slot: Option<usize>| slot.is_none_or(|slot| arrival.params.iter().any(|(target, _)| *target == self.plan.slots[slot].target));
        state.settle_after(past, !is_known(self.plan.master.tempo_slot), !is_known(self.plan.master.volume_slot));
        let edge = state.find_edge(&self.plan).filter(|edge| *edge > state.now);
        state.edge = edge.unwrap_or(crate::clock::NEVER);
        state.soonest = state.soonest.min(state.edge);
        true
    }

    fn with_state(plan: Arc<Plan>, state: State) -> Self {
        Self { plan, state }
    }

    fn into_state(self) -> State {
        self.state
    }
}

impl Voice {
    /// Strikes it as it was struck, and bends it to where it is.
    fn begin_again(&mut self, out: &mut Out) {
        self.note.id = out.fresh_id();
        let note = self.note;
        out.send(self.machine, EventKind::NoteOn { note, velocity: self.struck });
        let kinds = [Expression::Tuning, Expression::Volume, Expression::Pan];
        for ((expression, value), usual) in kinds.into_iter().zip(self.sent).zip([0.0, 1.0, 0.5]) {
            if value != usual {
                out.send(self.machine, EventKind::NoteExpression { note, expression, value });
            }
        }
    }
}

impl State {
    pub fn voices(&self) -> impl Iterator<Item = &Voice> {
        debug_assert!(self.mode == Mode::Song);
        self.strips.iter().filter_map(|strip| strip.voice.as_ref())
    }

    /// What the state before had moved and nothing here has.
    fn settle_after(&mut self, past: &mut State, tempo: bool, volume: bool) {
        for target in past.offsets.drain(..) {
            if !self.offsets.contains(&target) && self.offsets.len() < self.offsets.capacity() {
                self.offsets.push(target);
            }
        }
        if tempo && past.clock.tempo() != self.clock.tempo() {
            self.owed_tempo = Some(self.clock.tempo());
        }
        if volume && past.volume != self.volume {
            self.owed_volume = Some(self.volume);
        }
        if self.owed_tempo.is_some() || self.owed_volume.is_some() {
            self.soonest = self.now;
        }
    }
}
