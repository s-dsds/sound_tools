//! What the player keeps, and the work of a single frame.

use crate::clock::{Clock, NEVER};
use crate::cursor::{Cursor, Ruler};
use crate::effects;
use crate::plan::{ClipPlan, Goal, Plan};
use crate::score::{Kind, Place};
use crate::strip::{Out, Run, Strip, Voice};
use crate::{cable_gain, Event, EventKind, Sink};
use hum_song::{ClipId, Fx, LaneId, ParamTarget, PatternId};

/// Note columns that play at one time, over all clips under the playhead.
pub const MAX_COLUMNS: usize = 1024;
/// Parameter columns and curves of patterns that play at one time.
pub const MAX_LINES: usize = 2048;
/// Envelopes of a song.
pub const MAX_ENVELOPES: usize = 2048;
/// Parameters that one change can move through control cables, the first one included.
pub const MAX_MOVED: usize = 256;
/// Control cables behind each other that are followed.
const CHAIN: u8 = 8;
/// Parameters that a start offset can wait in: more than there are instruments.
const MAX_OFFSETS: usize = 256;
/// Beats by which a start lies before its beat, so that the beat's own things are still to come.
const BEFORE: f64 = 1e-9;
/// Loops shorter than this, in beats, are taken for a slip of the hand.
const SHORTEST_LOOP: f64 = 1.0 / 64.0;

/// Stands for the clip and the lane of a pattern that plays by itself.
pub(crate) const AUDITION: (ClipId, LaneId) = (ClipId(u32::MAX), LaneId(u32::MAX));

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Song,
    Pattern { id: PatternId, looped: bool },
}

/// A curve or parameter column of a clip that plays.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Moving {
    pub run: Run,
    /// Index into the lines of the pattern.
    pub line: usize,
    pub slot: usize,
    pub cursor: Cursor,
    pub end: i64,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Due {
    strips: i64,
    lines: i64,
    envelopes: i64,
    /// A clip ends.
    ends: i64,
}

impl Due {
    /// Everything has to be looked at.
    pub const ALL: Self = Self { strips: i64::MIN, lines: i64::MIN, envelopes: i64::MIN, ends: i64::MIN };
}

/// All lists have the room they will ever have from the start. A copy has not: it is for a look ahead.
#[derive(Clone)]
pub(crate) struct State {
    pub clock: Clock,
    /// The frame that is played, or is next. Counted from the player's making; it stands still while stopped.
    pub now: i64,
    /// The last start or jump.
    pub origin: i64,
    /// From the segment's start to `now`, for the events.
    pub frame: u32,
    pub playing: bool,
    /// Started or moved, and the lists are not filled yet: the beat to begin at.
    pub start: Option<f64>,
    pub mode: Mode,
    /// Where the song waits while a pattern plays.
    pub song_beat: f64,
    pub loop_range: Option<(f64, f64)>,
    /// The frame of the loop's end, or of the end of a pattern that plays once.
    pub edge: i64,
    /// The next frame at which something happens.
    pub soonest: i64,
    /// The same for each list by itself, so that a frame looks only into those that have something to do.
    pub due: Due,
    pub strips: Vec<Strip>,
    pub lines: Vec<Moving>,
    /// One for each of the plan's, in its order.
    pub envelopes: Vec<Cursor>,
    /// The lists of the plan before, during a swap.
    pub old_strips: Vec<Strip>,
    pub old_lines: Vec<Moving>,
    pub old_envelopes: Vec<Cursor>,
    /// The first of the plan's clips that has not started.
    pub next_clip: usize,
    /// Notes to release at the next frame.
    pub leaving: Vec<Voice>,
    /// Offset parameters that are not at 0.
    pub offsets: Vec<ParamTarget>,
    moved: Vec<(usize, f64, u8)>,
    /// What a song starts with; the running tempo is the clock's.
    pub first_tempo: f64,
    pub first_volume: f64,
    pub volume: f64,
    /// To be sent at the next frame.
    pub owed_tempo: Option<f64>,
    pub owed_volume: Option<f64>,
    pub last_id: i32,
    pub lost: u32,
}

impl State {
    pub fn new(plan: &Plan, sample_rate: f64) -> Self {
        Self {
            clock: Clock::new(sample_rate, plan.master.tempo),
            now: 0,
            origin: 0,
            frame: 0,
            playing: false,
            start: None,
            mode: Mode::Song,
            song_beat: 0.0,
            loop_range: plan.loop_range,
            edge: NEVER,
            soonest: NEVER,
            due: Due::ALL,
            strips: Vec::with_capacity(MAX_COLUMNS),
            lines: Vec::with_capacity(MAX_LINES),
            envelopes: Vec::with_capacity(MAX_ENVELOPES),
            old_strips: Vec::with_capacity(MAX_COLUMNS),
            old_lines: Vec::with_capacity(MAX_LINES),
            old_envelopes: Vec::with_capacity(MAX_ENVELOPES),
            next_clip: 0,
            leaving: Vec::with_capacity(MAX_COLUMNS),
            offsets: Vec::with_capacity(MAX_OFFSETS),
            moved: Vec::with_capacity(MAX_MOVED),
            first_tempo: plan.master.tempo,
            first_volume: plan.master.volume,
            volume: plan.master.volume,
            owed_tempo: None,
            owed_volume: None,
            last_id: 0,
            lost: 0,
        }
    }

    /// Every note is released at the next frame.
    pub fn let_go(&mut self) {
        for n in 0..self.strips.len() {
            let voice = self.strips[n].voice.take();
            self.leave(voice);
        }
    }

    pub fn leave(&mut self, voice: Option<Voice>) {
        // There is always room: a voice comes from a column, and it holds as many as there are columns.
        if let Some(voice) = voice.filter(|_| self.leaving.len() < self.leaving.capacity()) {
            self.leaving.push(voice);
        }
    }

    /// The song starts and jumps with the values it began with.
    pub fn restore_master(&mut self) {
        if self.clock.tempo() != self.first_tempo {
            self.clock.set_tempo(self.now, self.first_tempo);
            self.owed_tempo = Some(self.first_tempo);
        }
        if self.volume != self.first_volume {
            self.owed_volume = Some(self.first_volume);
        }
    }

    /// Fills the lists for playing on from `beat` at the present frame.
    pub fn seed(&mut self, plan: &Plan, beat: f64) {
        self.origin = self.now;
        self.due = Due::ALL;
        self.strips.clear();
        self.lines.clear();
        self.envelopes.clear();
        // The clock may be a part of a frame behind the beat.
        let from = self.clock.due_before(self.now).min(beat - BEFORE);
        match self.mode {
            Mode::Song => {
                self.next_clip = plan.clips.partition_point(|clip| clip.start <= from);
                for clip in &plan.clips[..self.next_clip] {
                    if self.clock.frame_of(clip.end) > self.now {
                        self.enter(plan, run(plan, clip), from, false);
                    }
                }
                for envelope in plan.envelopes.iter().take(MAX_ENVELOPES) {
                    let mut cursor = Cursor::at(from, &plan.drawn(envelope).spots, &Ruler::SONG);
                    cursor.next = self.now;
                    self.envelopes.push(cursor);
                }
                self.lost += plan.envelopes.len().saturating_sub(MAX_ENVELOPES) as u32;
            }
            Mode::Pattern { id, looped } => {
                self.next_clip = plan.clips.len();
                if let Some(run) = audition(plan, id, looped) {
                    self.enter(plan, run, from, false);
                }
            }
        }
        self.edge = self.find_edge(plan).filter(|edge| *edge > self.now).unwrap_or(NEVER);
    }

    /// The frame at which the time jumps or the pattern is over, if that is still to come.
    pub fn find_edge(&self, plan: &Plan) -> Option<i64> {
        let edge = match self.mode {
            Mode::Song => self.valid_loop().map(|(_, end)| self.clock.frame_of(end)),
            Mode::Pattern { looped: true, .. } => None,
            Mode::Pattern { id, .. } => plan.pattern_length(id).map(|end| self.clock.frame_of(end)),
        };
        edge.filter(|edge| *edge >= self.now)
    }

    pub fn valid_loop(&self) -> Option<(f64, f64)> {
        self.loop_range.filter(|(start, end)| *start >= 0.0 && end - start >= SHORTEST_LOOP)
    }

    /// Starts the columns of a clip, with everything up to the beat `from` behind them. With `takes_over` they go on
    /// for the columns of a clip on the same lane that ends now: a note sounds on in the column with the same numbers. What
    /// comes in the column of its own machine ends it too, wherever that stands.
    pub fn enter(&mut self, plan: &Plan, run: Run, from: f64, takes_over: bool) {
        let pattern = &plan.patterns[run.pattern];
        let (first, now) = (self.strips.len(), self.now);
        let ends = |old: &Strip| old.end <= now && old.run.lane == run.lane;
        for &heard in &pattern.score.notes {
            if self.strips.len() == MAX_COLUMNS {
                self.lost += 1;
                continue;
            }
            let mut strip = Strip::new(plan, run, heard, from, self.now, &self.clock);
            if takes_over {
                let ours = |old: &&Strip| ends(old) && old.voice.is_some_and(|voice| voice.place == heard.place);
                let there = self.strips[..first].iter().find(ours).map(|old| (old.track, old.column));
                strip.away = there.filter(|there| *there != (heard.track, heard.column));
            }
            self.strips.push(strip);
        }
        let (before, new) = self.strips.split_at_mut(first);
        for (strip, heard) in new.iter_mut().zip(&pattern.score.notes).filter(|_| takes_over) {
            let same = |old: &&mut Strip| ends(old) && (old.track, old.column) == (strip.track, strip.column);
            let Some(old) = before.iter_mut().find(same) else { continue };
            // With no column of its machine, and nothing in this one, it would never end.
            let has = |place: Place| pattern.score.notes.iter().any(|other| other.place == place);
            if !heard.blank || old.voice.is_none_or(|voice| has(voice.place)) {
                let same_pattern = old.run.pattern == run.pattern;
                strip.take_over(old, same_pattern);
            }
        }
        let ruler = ruler(&run);
        for (line, slot) in pattern.slots.iter().enumerate().filter_map(|(line, slot)| Some((line, (*slot)?))) {
            if self.lines.len() == MAX_LINES {
                self.lost += 1;
                continue;
            }
            let mut cursor = Cursor::at(from, &pattern.score.lines[line].spots, &ruler);
            cursor.next = self.now;
            self.lines.push(Moving { run, line, slot, cursor, end: self.clock.frame_of(run.end) });
        }
    }

    /// Everything that happens at the present frame.
    pub fn play_frame(&mut self, plan: &Plan, sink: &mut dyn Sink) {
        if let (true, Mode::Song, Some((start, end))) = (self.edge == self.now, self.mode, self.valid_loop()) {
            self.let_go();
            self.clock.jump(self.now, end, start);
            self.seed(plan, start);
        }
        self.change_clips(plan);
        self.play_params(plan, sink);
        self.play_notes(plan, sink);
        self.find_soonest(plan);
    }

    fn change_clips(&mut self, plan: &Plan) {
        while let Some(clip) = plan.clips.get(self.next_clip).filter(|clip| self.clock.frame_of(clip.start) <= self.now) {
            self.next_clip += 1;
            self.due = Due::ALL;
            if self.clock.frame_of(clip.end) > self.now {
                self.enter(plan, run(plan, clip), clip.start - BEFORE, true);
            }
        }
        if self.due.ends > self.now {
            return;
        }
        for n in 0..self.strips.len() {
            if self.strips[n].end <= self.now {
                let voice = self.strips[n].voice.take();
                self.leave(voice);
            }
        }
        self.strips.retain(|strip| strip.end > self.now);
        self.lines.retain(|line| line.end > self.now);
    }

    /// Envelopes, curves, parameter columns, commands: of two that move one parameter the later stays.
    fn play_params(&mut self, plan: &Plan, sink: &mut dyn Sink) {
        if let (Some(tempo), Some(slot)) = (self.owed_tempo.take(), plan.master.tempo_slot) {
            self.send(plan, slot, tempo, false, sink);
        }
        if let (Some(volume), Some(slot)) = (self.owed_volume.take(), plan.master.volume_slot) {
            self.send(plan, slot, volume, false, sink);
        }
        if self.due.envelopes <= self.now {
            self.play_envelopes(plan, sink);
        }
        if self.due.lines <= self.now {
            self.play_lines(plan, Kind::Curve, sink);
            self.play_lines(plan, Kind::Column, sink);
        }
        if self.due.strips <= self.now {
            self.play_commands(plan, sink);
        }
    }

    fn play_envelopes(&mut self, plan: &Plan, sink: &mut dyn Sink) {
        for n in 0..self.envelopes.len() {
            if self.envelopes[n].next > self.now {
                continue;
            }
            let mut cursor = self.envelopes[n];
            let envelope = &plan.envelopes[n];
            let reading = cursor.read(self.now, &plan.drawn(envelope).spots, Kind::Curve, &Ruler::SONG, &self.clock, self.origin);
            let value = reading.map_or(cursor.last, |reading| match envelope.goal {
                Goal::Slot(slot) => plan.slots[slot].plain(reading.value),
                Goal::Cable(_) => cable_gain(reading.value),
            });
            let changed = value != cursor.last;
            cursor.last = value;
            self.envelopes[n] = cursor;
            match envelope.goal {
                Goal::Slot(slot) if changed => self.send(plan, slot, value, false, sink),
                Goal::Cable(cable) if changed => sink.cable_gain(cable, self.frame, value as f32),
                _ => {}
            }
        }
    }

    fn play_lines(&mut self, plan: &Plan, kind: Kind, sink: &mut dyn Sink) {
        for n in 0..self.lines.len() {
            if self.lines[n].cursor.next > self.now {
                continue;
            }
            let mut moving = self.lines[n];
            let line = &plan.patterns[moving.run.pattern].score.lines[moving.line];
            if line.kind != kind {
                continue;
            }
            let ruler = ruler(&moving.run);
            let reading = moving.cursor.read(self.now, &line.spots, kind, &ruler, &self.clock, self.origin);
            let value = reading.map(|reading| (plan.slots[moving.slot].plain(reading.value), reading.written));
            let send = value.filter(|(value, written)| *written || *value != moving.cursor.last).map(|(value, _)| value);
            moving.cursor.last = send.unwrap_or(moving.cursor.last);
            self.lines[n] = moving;
            if let Some(value) = send {
                self.send(plan, moving.slot, value, false, sink);
            }
        }
    }

    /// The commands of the note columns that set parameters.
    fn play_commands(&mut self, plan: &Plan, sink: &mut dyn Sink) {
        for n in 0..self.strips.len() {
            if self.strips[n].next > self.now {
                continue;
            }
            self.strips[n].load(plan);
            let fx = self.strips[n].fx;
            let offset = self.strips[n].starting(plan).and_then(|(_, _, voicing)| voicing.offset);
            if let Some(slot) = offset.filter(|_| !fx.iter().any(|fx| fx.command == b'O')) {
                self.take_back_offset(plan, slot, sink);
            }
        }
        for n in 0..self.strips.len() {
            if self.strips[n].next > self.now {
                continue;
            }
            for fx in self.strips[n].fx {
                self.command(plan, n, fx, sink);
            }
        }
    }

    fn command(&mut self, plan: &Plan, strip: usize, fx: Fx, sink: &mut dyn Sink) {
        let (value, tick) = (f64::from(fx.value), self.strips[strip].tick);
        match fx.command {
            b'T' => {
                let step = f64::from(fx.value & 0x0F);
                let tempo = match fx.value {
                    0x20.. if tick == 0 => value,
                    0x10..=0x1F if tick > 0 => self.clock.tempo() + step,
                    0x01..=0x0F if tick > 0 => self.clock.tempo() - step,
                    _ => return,
                };
                if let Some(slot) = plan.master.tempo_slot {
                    self.send(plan, slot, plan.slots[slot].within(tempo), false, sink);
                }
            }
            b'V' | b'W' => {
                let Some(slot) = plan.master.volume_slot else { return };
                let now = plan.slots[slot].normalized(self.volume);
                let volume = match fx.command {
                    b'V' if tick == 0 && fx.value <= 0x80 => value / 128.0,
                    b'W' if effects::slide(fx.value, tick) != 0.0 => now + effects::slide(fx.value, tick) / 128.0,
                    _ => return,
                };
                self.send(plan, slot, plan.slots[slot].plain(volume), false, sink);
            }
            b'Z' if tick == 0 => {
                if let Some(slot) = self.strips[strip].voicing(plan).and_then(|voicing| voicing.free) {
                    self.send(plan, slot, plan.slots[slot].plain(value / 127.0), false, sink);
                }
            }
            b'O' => {
                let Some(slot) = self.strips[strip].starting(plan).and_then(|(_, _, voicing)| voicing.offset) else { return };
                let target = plan.slots[slot].target;
                if !self.offsets.contains(&target) {
                    match self.offsets.len() < MAX_OFFSETS {
                        true => self.offsets.push(target),
                        false => self.lost += 1,
                    }
                }
                self.send(plan, slot, plan.slots[slot].plain(value / 256.0), false, sink);
            }
            _ => {}
        }
    }

    fn take_back_offset(&mut self, plan: &Plan, slot: usize, sink: &mut dyn Sink) {
        if let Some(n) = self.offsets.iter().position(|target| *target == plan.slots[slot].target) {
            self.offsets.swap_remove(n);
            self.send(plan, slot, plan.slots[slot].plain(0.0), false, sink);
        }
    }

    pub fn take_back_offsets(&mut self, plan: &Plan, sink: &mut dyn Sink) {
        while let Some(target) = self.offsets.pop() {
            if let Some(slot) = plan.slot(target) {
                self.send(plan, slot, plan.slots[slot].plain(0.0), false, sink);
            }
        }
    }

    fn play_notes(&mut self, plan: &Plan, sink: &mut dyn Sink) {
        let mut out = Out { sink, frame: self.frame, last_id: &mut self.last_id };
        for voice in self.leaving.drain(..) {
            out.release(&voice);
        }
        if self.due.strips > self.now {
            return;
        }
        for n in 0..self.strips.len() {
            if self.strips[n].next > self.now {
                continue;
            }
            if self.strips[n].away.is_some() && self.strips[n].ends_note() {
                let at_once = self.strips[n].cuts_note();
                if let Some(voice) = call_back(&mut self.strips, n) {
                    out.end(&voice, at_once);
                }
            }
            let strip = &mut self.strips[n];
            strip.play(plan, &mut out);
            strip.advance(plan, self.now, &self.clock);
        }
    }

    /// Sends a parameter's value, and those that follow from it through control cables: first the ones that hang on it,
    /// then the ones that hang on those.
    pub fn send(&mut self, plan: &Plan, slot: usize, value: f64, live: bool, sink: &mut dyn Sink) {
        self.moved.clear();
        self.moved.push((slot, value, 0));
        let mut n = 0;
        while let Some(&(slot, value, step)) = self.moved.get(n) {
            n += 1;
            let from = &plan.slots[slot];
            let kind = EventKind::ParamValue { id: from.target.param, value };
            sink.event(from.target.machine, Event { frame: self.frame, live, kind });
            if plan.master.volume_slot == Some(slot) {
                self.volume = value;
                self.first_volume = if live { value } else { self.first_volume };
            }
            if plan.master.tempo_slot == Some(slot) {
                self.first_tempo = if live { value } else { self.first_tempo };
                self.set_tempo(plan, value);
            }
            if step == CHAIN {
                continue;
            }
            let x = from.normalized(value) as f32;
            for wire in &plan.wires[from.wires.clone()] {
                if self.moved.len() == MAX_MOVED {
                    self.lost += 1;
                    break;
                }
                let value = plan.slots[wire.to].plain(f64::from(wire.transfer.at(x)));
                self.moved.push((wire.to, value, step + 1));
            }
        }
    }

    pub fn set_tempo(&mut self, plan: &Plan, tempo: f64) {
        let (now, origin) = (self.now, self.origin);
        self.clock.set_tempo(now, tempo);
        if !self.playing || self.start.is_some() {
            self.clock.place(now, self.clock.beat_at(now));
        }
        self.due = Due::ALL;
        // What is due now stays due now.
        for strip in &mut self.strips {
            strip.retime(now, &self.clock);
        }
        for line in &mut self.lines {
            line.cursor.retime(now, &self.clock, origin);
            if line.end > now {
                line.end = self.clock.frame_of(line.run.end).max(now + 1);
            }
        }
        for cursor in &mut self.envelopes {
            cursor.retime(now, &self.clock, origin);
        }
        if self.edge > now && self.edge != NEVER {
            self.edge = self.find_edge(plan).map_or(NEVER, |edge| edge.max(now + 1));
        }
    }

    pub fn find_soonest(&mut self, plan: &Plan) {
        let clip = plan.clips.get(self.next_clip).map_or(NEVER, |clip| self.clock.frame_of(clip.start).max(self.now + 1));
        let due = &mut self.due;
        if due.ends <= self.now {
            let ends = self.strips.iter().map(|strip| strip.end).fold(NEVER, i64::min);
            due.ends = self.lines.iter().map(|line| line.end).fold(ends, i64::min);
        }
        if due.strips <= self.now {
            due.strips = self.strips.iter().map(|strip| strip.next).fold(NEVER, i64::min);
        }
        if due.lines <= self.now {
            due.lines = self.lines.iter().map(|line| line.cursor.next).fold(NEVER, i64::min);
        }
        if due.envelopes <= self.now {
            due.envelopes = self.envelopes.iter().map(|cursor| cursor.next).fold(NEVER, i64::min);
        }
        self.soonest = [due.ends, due.strips, due.lines, due.envelopes, self.edge].into_iter().fold(clip, i64::min);
    }

    /// The segment has to end before `frame`, because the time jumps there or the tempo may change.
    pub fn breaks_at(&self, plan: &Plan, frame: i64) -> bool {
        let moves_tempo = |slot: usize| plan.slots[slot].reaches_tempo;
        let clips = plan.clips.get(self.next_clip..).unwrap_or_default();
        let mut starting = clips.iter().take_while(|clip| self.clock.frame_of(clip.start) <= frame);
        let mut strips = self.strips.iter().filter(|strip| strip.next == frame);
        let mut lines = self.lines.iter().filter(|line| line.cursor.next == frame);
        let mut envelopes = self.envelopes.iter().zip(&plan.envelopes).filter(|(cursor, _)| cursor.next == frame);
        self.edge == frame
            || starting.any(|clip| plan.commands_reach_tempo || plan.patterns[clip.pattern].changes_tempo)
            || (self.due.strips == frame && strips.any(|strip| strip.may_change_tempo(plan)))
            || (self.due.lines == frame && lines.any(|line| moves_tempo(line.slot)))
            || (self.due.envelopes == frame
                && envelopes.any(|(_, envelope)| matches!(envelope.goal, Goal::Slot(slot) if moves_tempo(slot))))
    }
}

/// The note from the place of column `n` that sounds on in another column of its clip, if it still does.
fn call_back(strips: &mut [Strip], n: usize) -> Option<Voice> {
    let (clip, place) = (strips[n].run.clip, strips[n].place);
    let away = strips[n].away.take()?;
    let there = strips.iter_mut().find(|strip| strip.run.clip == clip && (strip.track, strip.column) == away)?;
    there.voice.take_if(|voice| voice.place == place && voice.origin.clip != clip)
}

pub(crate) fn ruler(run: &Run) -> Ruler {
    Ruler::rows(run.start, run.first_row, run.rows, run.rows_per_beat)
}

pub(crate) fn run(plan: &Plan, clip: &ClipPlan) -> Run {
    let pattern = &plan.patterns[clip.pattern];
    Run {
        clip: clip.id,
        lane: clip.lane,
        pattern: clip.pattern,
        start: clip.start,
        end: clip.end,
        first_row: clip.first_row,
        rows: pattern.score.source.rows,
        rows_per_beat: pattern.rows_per_beat,
    }
}

/// A pattern that plays by itself is a clip at beat 0.
pub(crate) fn audition(plan: &Plan, id: PatternId, looped: bool) -> Option<Run> {
    let index = plan.pattern(id)?;
    let end = if looped { f64::INFINITY } else { plan.pattern_length(id)? };
    let (clip, lane) = AUDITION;
    Some(run(plan, &ClipPlan { id: clip, lane, pattern: index, start: 0.0, end, first_row: 0 }))
}
