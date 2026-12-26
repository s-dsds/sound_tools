//! Steps of a pattern, played on what the left hand holds.

use super::chords::Chord;
use super::fingering::on_string;
use super::gesture::{direction, Gesture, Holder};
use super::groove::{goes_up, Due};
use super::left::Holds;
use super::random::Dice;
use super::settings::USUAL;
use super::styles::{self, Grip, Into, Manner, Means};
use super::voicing::{voice, Shape};
use super::walk::{beat_of, key_of, Ground};
use super::{cx, Player, LATE, TOGETHER};
use crate::kind::MAX_STRINGS;
use crate::patch::{Degree, Part, Step, Stroke, GROOVES};
use crate::player::settings::target;

/// Ghosts at this sound as written.
const GHOSTS: f32 = 0.3;
/// Where walking lines and roots stop going up.
const WALK_TOP: u8 = 55;

/// So many frets a finger goes to put a bass note right that was struck a moment ago.
const REACH: u8 = 7;

/// The notes a gesture strikes, to compare two of them.
type Notes = [u8; MAX_STRINGS];

impl Player {
    /// A step is due.
    pub(super) fn play_step(&mut self, due: &Due) {
        self.seen.groove = self.pattern().map(|slot| (slot, due.place));
        if self.left.last().is_none() {
            return;
        }
        let (cx, wheel) = (cx!(self), self.target(target::WAH));
        self.foot.step(&cx, &mut self.hands, wheel, due.at, due.step.wah);
        if due.step.on {
            self.sounds = None;
            self.strike_step(due, due.at, None);
        }
    }

    /// Keys changed. If a step went by a moment ago, it was meant for them.
    pub(super) fn catch_up(&mut self) {
        let since = self.frame.saturating_sub(self.frames(LATE));
        let Some(due) = self.stepper.recent(since) else { return };
        // It may have been struck already: by the first key of this chord, or on the chord before it,
        // as a pattern that runs ahead does. Two strokes for one beat are a mess, so it stays the one
        // it is, and the left hand goes to the new notes.
        let still = |began: u64| self.frame <= due.written.max(due.at).max(began) + self.frames(TOGETHER);
        let struck = self.step.filter(|(i, g)| *i == due.index && g.joins.is_some_and(still));
        self.strike_step(&due, due.at.max(self.frame), struck.map(|s| s.1));
    }

    /// `struck`: the stroke this step has had, which is not to be another one.
    fn strike_step(&mut self, due: &Due, at: u64, struck: Option<Gesture>) {
        if let Some(g) = struck {
            self.step_goes_on(due, g);
            return;
        }
        (self.stroke, self.step) = (None, None);
        let step = &due.step;
        let (style, manner) = (step.style, *styles::manner(self.kind, step.style));
        let Some(level) = self.level_of(step, &manner) else { return };
        let up = match (step.stroke, manner.stroke) {
            (Stroke::Down, _) | (Stroke::Auto, Stroke::Down) => false,
            (Stroke::Up, _) | (Stroke::Auto, Stroke::Up) => true,
            _ => self.kind.is_guitar() && direction(&self.s, self.up, goes_up(due.grid, due.index)),
        };
        let swung = 1.0 + self.s.swing / 3.0;
        let g = Gesture {
            at,
            known: true,
            manner,
            style,
            level,
            up,
            shape: Shape::NONE,
            over: (0, 0),
            until: Some(due.at + (f64::from(step.length) * due.length).round() as u64),
            holder: Holder::Pattern,
            keep: false,
            joins: None,
            slides: None,
            sixteenth: self.clock.frames(0.25) * swung,
            dice: Dice::new(self.s.seed ^ 0x5EED, due.index),
        };
        self.step_on(due, g);
        let began = Some(self.frame);
        self.step = self.stroke.map(|g| (due.index, Gesture { joins: began, ..g }));
    }

    fn step_on(&mut self, due: &Due, g: Gesture) {
        if self.kind.is_guitar() {
            self.step_on_guitar(due, g);
        } else {
            self.step_on_bass(due, g);
        }
    }

    /// The stroke of a step stays, its notes are others now. What it struck goes to them; strings it
    /// has not struck yet are, and those that have no place in them go quiet.
    fn step_goes_on(&mut self, due: &Due, g: Gesture) {
        // Nothing of a dead stroke is of any chord.
        self.stroke = None;
        if !matches!(g.manner.grip, Grip::Dead(_)) && g.manner.means != Means::Knock {
            self.step_on(due, g);
        }
        let g = *self.stroke.get_or_insert(g);
        self.step = Some((due.index, g));
    }

    /// How hard a step is struck; None if ghosts are turned off and it is one.
    fn level_of(&self, step: &Step, manner: &Manner) -> Option<f32> {
        let ghosts = match (manner.ghost, self.s.ghosts) {
            (true, g) if g <= 0.0 => return None,
            (true, g) => (g / GHOSTS).powf(0.6),
            _ => 1.0,
        };
        // The keys still say how hard the whole of it is played.
        let keys = self.left.last().map_or(USUAL, |k| k.velocity);
        let touch = 1.0 + 0.6 * self.s.velocity * (keys - USUAL);
        Some((step.velocity * ghosts * touch).clamp(0.0, 1.0))
    }

    /// Whether the notes are those this step already sounds with. If not, now they are.
    fn sounds_already(&mut self, index: i64, notes: Notes) -> bool {
        let same = self.sounds == Some((index, notes));
        self.sounds = Some((index, notes));
        same
    }

    fn step_on_bass(&mut self, due: &Due, mut g: Gesture) {
        let step = &due.step;
        let (chord, root) = (self.grasp.chord, self.grasp.root);
        // Below its open string a bass only goes if the root itself is there.
        let low = root.min(self.kind.tuning()[0]);
        let key = if step.degree == Degree::Walk {
            let ground = Ground { chord, root, range: (low, WALK_TOP.max(root)), seed: self.s.seed };
            (i16::from(self.walk_on(&ground, beat_of(due.beat))) + i16::from(step.shift)).clamp(low.into(), self.kind.range().1.into()) as u8
        } else {
            key_of(&chord, root, step.degree, step.shift, (low, self.kind.range().1))
        };
        if self.sounds_already(due.index, [key; MAX_STRINGS]) {
            return;
        }
        let mut wish = self.wish(&g.manner);
        let at_root = step.degree == Degree::Root && step.shift == 0;
        if at_root {
            // It is known what comes: an octave over the root needs two strings above it.
            wish.above = wish.above.max(self.reach_of_pattern());
        }
        // The string that was struck for this step is the one to stay on, if its finger gets there.
        let on = g.joins.and_then(|_| {
            let (s, was) = g.shape.played().next()?;
            on_string(self.kind, s as u8, key).filter(|f| f.abs_diff(was) <= REACH).map(|f| (s as u8, f))
        });
        let Some((s, fret)) = on.or_else(|| self.hand.find(self.kind, key, wish)) else { return };
        if g.joins.is_none() {
            g.manner = self.finger(g.manner, due.index.rem_euclid(2) == 1);
        }
        self.strike_at(g, s, fret, key);
        if at_root {
            self.hand.settle(self.kind);
        }
    }

    /// The next note of a walk. What it comes from is the note of the beat before, whatever the chord
    /// was then; when keys change the note of a beat, still that of the beat before it.
    fn walk_on(&mut self, ground: &Ground, beat: i64) -> u8 {
        let before = match self.walked {
            Some((at, key, _)) if at == beat - 1 => Some(key),
            Some((at, _, before)) if at == beat => before,
            _ => None,
        };
        let key = before.map_or_else(|| ground.note(beat), |before| ground.note_after(beat, before));
        self.walked = Some((beat, key, before));
        key
    }

    /// Strings the pattern needs above its root.
    fn reach_of_pattern(&self) -> u8 {
        let Some(slot) = self.pattern() else { return 0 };
        let steps = self.grooves[slot as usize % GROOVES].active().iter().filter(|s| s.on);
        let reach = steps.map(|s| match s.degree {
            Degree::Octave | Degree::Tenth => 2,
            Degree::Fifth | Degree::Sixth | Degree::Seventh => 1,
            _ => 0,
        });
        reach.max().unwrap_or(0)
    }

    fn step_on_guitar(&mut self, due: &Due, g: Gesture) {
        let step = &due.step;
        if self.grasp.holds != Holds::Chord {
            // Held since before the pattern came on.
            self.regrasp();
        }
        if step.part == Part::Note || g.manner.line && g.manner.into == Into::Straight {
            let key = key_of(&self.grasp.chord, self.grasp.root, step.degree, step.shift, self.kind.range());
            if !self.sounds_already(due.index, [key; MAX_STRINGS]) {
                self.strike_line(g, key);
            }
            return;
        }
        let shape = self.shifted_shape(step.shift);
        let notes = std::array::from_fn(|s| shape.fret(s).map_or(0, |f| (self.kind.tuning()[s] as i8 + f) as u8));
        if self.sounds_already(due.index, notes) {
            return;
        }
        self.line = None;
        let g = self.part_of(self.over_shape(Gesture { shape, ..g }), step.part);
        self.stroke = Some(g);
        self.play(g);
    }

    /// The shape in the hand, moved by frets, or found anew where it cannot be moved.
    fn shifted_shape(&self, shift: i8) -> Shape {
        let shape = self.grasp.shape;
        if shift == 0 {
            return shape;
        }
        let moved = shape.moved(shift, self.kind.frets() as i8);
        let anew = || {
            let chord: Chord = self.grasp.chord.shifted(shift);
            voice(&chord, &self.ask(None, None))
        };
        moved.or_else(anew).unwrap_or(shape)
    }
}
