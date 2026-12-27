//! A new plan in the middle of the song.

use crate::clock::NEVER;
use crate::cursor::{Cursor, Ruler};
use crate::plan::{Goal, Plan};
use crate::score::Kind;
use crate::state::{audition, ruler, run, Due, Mode, State, AUDITION, MAX_ENVELOPES};
use crate::strip::{Origin, Run};
use crate::{cable_gain, CableId, ParamTarget};
use hum_song::Note;

/// What an envelope moves, in a form that means the same in two plans.
#[derive(PartialEq, Eq)]
enum Moves {
    Param(ParamTarget),
    Gain(CableId),
}

impl State {
    /// Puts the lists of `old` into the terms of `new`. Whatever the edit left alone goes on as if nothing had happened.
    pub fn follow(&mut self, old: &Plan, new: &Plan) {
        if old.loop_range != new.loop_range {
            self.loop_range = new.loop_range;
        }
        if old.master.tempo != new.master.tempo {
            self.first_tempo = new.master.tempo;
            self.owed_tempo = self.playing.then_some(new.master.tempo);
            if !self.playing {
                self.set_tempo(new, new.master.tempo);
            }
        }
        if old.master.volume != new.master.volume {
            self.first_volume = new.master.volume;
            self.owed_volume = self.playing.then_some(new.master.volume);
        }
        if !self.playing || self.start.is_some() {
            return;
        }
        std::mem::swap(&mut self.strips, &mut self.old_strips);
        std::mem::swap(&mut self.lines, &mut self.old_lines);
        std::mem::swap(&mut self.envelopes, &mut self.old_envelopes);
        self.strips.clear();
        self.lines.clear();
        self.envelopes.clear();

        // What happens at the present frame has not happened yet.
        let from = self.clock.due_before(self.now);
        match self.mode {
            Mode::Song => {
                self.next_clip = new.clips.partition_point(|clip| self.clock.frame_of(clip.start) < self.now);
                for clip in &new.clips[..self.next_clip] {
                    if self.clock.frame_of(clip.end) >= self.now {
                        self.go_on(old, new, run(new, clip), from);
                    }
                }
            }
            Mode::Pattern { id, looped } => {
                self.next_clip = new.clips.len();
                if let Some(run) = audition(new, id, looped) {
                    self.go_on(old, new, run, from);
                }
            }
        }
        if self.mode == Mode::Song {
            self.follow_envelopes(old, new, from);
        }
        for n in 0..self.old_strips.len() {
            let voice = self.old_strips[n].voice.take();
            self.leave(voice);
        }
        self.edge = self.find_edge(new).unwrap_or(NEVER);
        // Released notes and values owed are sent at once.
        self.soonest = self.now;
        self.due = Due::ALL;
    }

    /// The columns of a clip that was playing already, or of one that was put under the playhead just now.
    fn go_on(&mut self, old: &Plan, new: &Plan, run: Run, from: f64) {
        let (first_strip, first_line) = (self.strips.len(), self.lines.len());
        self.enter(new, run, from, false);
        let same_pattern = |before: &Run| old.patterns[before.pattern].id == new.patterns[run.pattern].id;

        // The columns of one clip lie behind each other.
        let begin = self.old_strips.iter().position(|strip| strip.run.clip == run.clip).unwrap_or(self.old_strips.len());
        for strip in &mut self.strips[first_strip..] {
            let mut before = self.old_strips[begin..].iter_mut().take_while(|before| before.run.clip == run.clip);
            let Some(before) = before.find(|b| (b.track, b.column) == (strip.track, strip.column)) else { continue };
            if same_pattern(&before.run) {
                strip.follow(before, new, self.now, &self.clock);
            }
            // Its cell may be gone, or the clip or track it is in.
            if let Some(gone) = strip.voice.take_if(|voice| !stands(new, &voice.origin)) {
                self.leaving.push(gone);
            }
        }

        let begin = self.old_lines.iter().position(|line| line.run.clip == run.clip).unwrap_or(self.old_lines.len());
        let ruler = ruler(&run);
        for line in &mut self.lines[first_line..] {
            let of_clip = self.old_lines[begin..].iter().take_while(|before| before.run.clip == run.clip);
            let score = &new.patterns[run.pattern].score.lines[line.line];
            let same = |before: &&crate::state::Moving| {
                let old = &old.patterns[before.run.pattern].score.lines[before.line];
                (old.kind, old.place, old.target) == (score.kind, score.place, score.target)
            };
            let Some(before) = { of_clip }.find(same) else { continue };
            line.cursor.follow(before.cursor.last, self.now, &score.spots, &ruler, &self.clock, self.origin);
            let rests = line.cursor.at_rest(&score.spots, score.kind, &ruler);
            // An edit of the value that holds is heard now, not at the next point.
            if rests.is_some_and(|value| new.slots[line.slot].plain(value) != before.cursor.last) {
                line.cursor.next = self.now;
            }
        }
    }

    fn follow_envelopes(&mut self, old: &Plan, new: &Plan, from: f64) {
        for (n, envelope) in new.envelopes.iter().enumerate().take(MAX_ENVELOPES) {
            let drawn = new.drawn(envelope);
            let mut cursor = Cursor::at(from, &drawn.spots, &Ruler::SONG);
            cursor.next = self.now;
            let same = |m: &usize| old.drawn(&old.envelopes[*m]).id == drawn.id;
            // Most often it has the place it had.
            let before = Some(n).filter(|n| *n < old.envelopes.len()).filter(same).or_else(|| (0..old.envelopes.len()).find(same));
            let before = before.filter(|m| moves(old, old.envelopes[*m].goal) == moves(new, envelope.goal));
            if let Some(last) = before.and_then(|m| self.old_envelopes.get(m)).map(|before| before.last) {
                cursor.follow(last, self.now, &drawn.spots, &Ruler::SONG, &self.clock, self.origin);
                let rests = cursor.at_rest(&drawn.spots, Kind::Curve, &Ruler::SONG).map(|value| match envelope.goal {
                    Goal::Slot(slot) => new.slots[slot].plain(value),
                    Goal::Cable(_) => cable_gain(value),
                });
                if rests.is_some_and(|value| value != last) {
                    cursor.next = self.now;
                }
            }
            self.envelopes.push(cursor);
        }
    }
}

fn moves(plan: &Plan, goal: Goal) -> Moves {
    match goal {
        Goal::Slot(slot) => Moves::Param(plan.slots[slot].target),
        Goal::Cable(cable) => Moves::Gain(cable),
    }
}

/// The cell is still in the song, with the same key, and can be heard.
fn stands(plan: &Plan, origin: &Origin) -> bool {
    let Some(pattern) = plan.pattern(origin.pattern) else { return false };
    let score = &plan.patterns[pattern].score;
    let heard = origin.clip == AUDITION.0 || plan.clips.iter().any(|clip| clip.id == origin.clip && clip.pattern == pattern);
    let cell = score.cell(origin.track, origin.column, origin.row);
    heard && !score.is_muted(origin.track) && cell.note == Note::Key(origin.key)
}
