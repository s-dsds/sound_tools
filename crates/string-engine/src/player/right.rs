//! The right hand's keys, and strokes that go on by themselves.

use super::fingering::Wish;
use super::gesture::{Gesture, Holder};
use super::left::Holds;
use super::random::Dice;
use super::settings::{KeyMode, RightMode};
use super::styles::{self, Again, Manner, RightKey};
use super::walk::key_of;
use super::{cx, Player, Slot};
use crate::kind::RIGHT_KEY;
use crate::patch::{Part, Stroke, GROOVES};

/// A stroke that goes on by itself.
#[derive(Clone, Copy, Debug)]
pub(super) struct Repeat {
    pub(super) first: Gesture,
    /// Frames from one to the next.
    pub(super) every: f64,
    pub(super) count: u32,
    /// Its last strokes came while the left hand held nothing.
    pub(super) rests: bool,
}

impl Repeat {
    pub(super) fn next(&self) -> u64 {
        self.first.at + (f64::from(self.count + 1) * self.every).round() as u64
    }
    /// The pulse goes on after a rest, however long: from a stroke that was missed by no more than
    /// `late` frames, or else from the next one.
    pub(super) fn resume(&mut self, now: u64, late: u64) {
        if std::mem::take(&mut self.rests) {
            self.count = (now.saturating_sub(self.first.at) as f64 / self.every) as u32;
            let missed = Self { count: self.count.saturating_sub(1), ..*self };
            if self.count > 0 && missed.next() + late >= now {
                self.count -= 1;
            }
        }
    }
}

impl Player {
    pub(super) fn press_right(&mut self, key: u8, velocity: f32) {
        let i = key - RIGHT_KEY;
        if self.s.right == RightMode::Patterns {
            match i {
                i if (i as usize) < GROOVES => {
                    self.slot = Slot::Picked(i);
                    // One key may mean a whole chord now.
                    self.regrasp();
                }
                11 => {
                    self.slot = Slot::Stopped;
                    self.drop_unheld();
                    self.regrasp();
                }
                _ => {}
            }
            return;
        }
        let Some(r) = self.s.right_key(self.kind, i) else {
            // This one only stops the strings. The next key of the left hand strikes as ever.
            self.repeat = None;
            let cx = cx!(self);
            for s in 0..self.kind.tuning().len() {
                self.hands.stop(&cx, s, 0.04);
            }
            return;
        };
        self.right.press(key, velocity, self.frame);
        self.right_used = true;
        let (style, mut manner) = match (r.manner, r.style) {
            (Some(m), Some(style)) => (style, m),
            _ => self.manner(velocity),
        };
        if r.stroke != Stroke::Auto {
            manner.stroke = r.stroke;
        }
        if self.kind.is_guitar() {
            self.stroke_chord(key, velocity, r, style, manner);
        } else {
            self.stroke_bass(key, velocity, r, style, manner);
        }
    }

    fn stroke_bass(&mut self, key: u8, velocity: f32, r: &RightKey, style: u8, manner: Manner) {
        if self.grasp.holds == Holds::Nothing {
            // Fingers lie on the strings and press none.
            let ghost = styles::ghost(self.kind);
            let g = self.live(ghost, *self.s.manner(self.kind, ghost), velocity, Holder::Right(key));
            let (s, fret) = self.hand.last.unwrap_or((1, 0));
            self.strike_at(g, s, fret, key);
            return;
        }
        let low = self.kind.range().0.max(self.grasp.root.min(self.kind.tuning()[0]));
        let note = key_of(&self.grasp.chord, self.grasp.root, r.degree, 0, (low, self.kind.range().1));
        let g = self.live(style, manner, velocity, Holder::Right(key));
        if let Some((s, fret)) = self.hand.find(self.kind, note, self.wish(&manner)) {
            self.strike_at(g, s, fret, note);
        }
    }

    fn stroke_chord(&mut self, key: u8, velocity: f32, r: &RightKey, style: u8, manner: Manner) {
        let holder = match (manner.again, self.left.last()) {
            (Again::Once, Some(k)) if self.s.keys != KeyMode::AsPlayed || self.grasp.holds != Holds::Chord => Holder::Key(k.key),
            (Again::Once, _) => Holder::Chord,
            _ => Holder::Right(key),
        };
        let g = self.live(style, manner, velocity, holder);
        match self.grasp.holds {
            Holds::Nothing => {
                // The hand lies on the strings: whatever is struck goes chk.
                let scratch = styles::ghost(self.kind);
                let manner = Manner { stroke: manner.stroke, ..*styles::manner(self.kind, scratch) };
                self.play(Gesture { over: self.s.strings, ..self.live(scratch, manner, velocity, Holder::Right(key)) });
            }
            Holds::Note(note) => {
                if let Some((s, fret)) = self.hand.find(self.kind, note, self.wish(&manner)) {
                    self.strike_at(g, s, fret, note);
                }
            }
            Holds::Chord if r.part == Part::Note || manner.line && manner.into == styles::Into::Straight => {
                let note = key_of(&self.grasp.chord, self.grasp.root, r.degree, 0, self.kind.range());
                self.strike_line(g, note);
            }
            Holds::Chord => {
                self.line = None;
                let g = self.over_shape(Gesture { shape: self.grasp.shape, ..g });
                self.play(self.part_of(g, r.part));
            }
        }
    }

    /// A single note while a chord is held: the hand reaches for it from there.
    pub(super) fn strike_line(&mut self, g: Gesture, note: u8) {
        let wish = Wish { neck: self.hand.position, ..self.wish(&g.manner) };
        if let Some((s, fret)) = self.hand.find(self.kind, note, wish) {
            self.strike_at(g, s, fret, note);
            // It comes back to the chord.
            self.hand.holds(&self.grasp.shape);
        }
    }

    /// Only the upper or the lower half of a chord.
    pub(super) fn part_of(&self, mut g: Gesture, part: Part) -> Gesture {
        let count = g.shape.count();
        if g.manner.line || count < 2 {
            return g;
        }
        let half = g.shape.played().nth(count / 2).map_or(0, |(s, _)| s);
        match part {
            Part::High => g.over.0 = half,
            Part::Low => g.over.1 = half,
            Part::All | Part::Note => {}
        }
        g
    }

    /// Frames between two strokes of a tremolo, a roll or a shake: the note length of the song
    /// that is closest to how fast a wrist goes.
    pub(super) fn pulse(&self, again: Again) -> f64 {
        let best = match again {
            Again::Shake(_) => 0.105,
            _ if self.kind.is_guitar() => 0.08,
            _ => 0.115,
        } * self.sample_rate;
        const LENGTHS: [f64; 10] = [1.0, 0.5, 1.0 / 3.0, 0.25, 1.0 / 6.0, 0.125, 1.0 / 12.0, 0.0625, 1.0 / 24.0, 0.03125];
        let off = |beats: &f64| (self.clock.frames(*beats) / best).ln().abs();
        let beats = LENGTHS.into_iter().min_by(|a, b| off(a).total_cmp(&off(b))).unwrap_or(0.125);
        self.clock.frames(beats).max(1.0)
    }

    /// The next stroke of one that goes on by itself.
    pub(super) fn again(&mut self) {
        let Some(mut repeat) = self.repeat else { return };
        let at = repeat.next();
        let first = repeat.first;
        if self.left.last().is_none() {
            // Between two chords the wrist goes on, over nothing.
            (repeat.count, repeat.rests) = (repeat.count + 1, true);
            self.repeat = Some(repeat);
            return;
        }
        if first.until.is_some_and(|u| u <= at + self.frames(0.02)) {
            self.repeat = None;
            return;
        }
        repeat.count += 1;
        let back = repeat.count % 2 == 1;
        let mut g = Gesture {
            at,
            known: true,
            up: first.up != back && self.kind.is_guitar(),
            level: first.level * if back { 0.88 } else { 1.0 },
            dice: Dice::new(self.s.seed, !(i64::from(self.strokes) << 20 | i64::from(repeat.count))),
            ..first
        };
        if let Again::Shake(frets) = first.manner.again {
            let up = first.shape.moved(frets as i8, self.kind.frets() as i8);
            if let Some(shape) = up {
                g.shape = if back { shape } else { first.shape };
                g.slides = Some((0.45 * repeat.every / self.sample_rate) as f32);
            }
        }
        if !self.kind.is_guitar() {
            g.manner = self.finger(first.manner, back);
        }
        self.play(g);
        self.repeat = Some(repeat);
    }
}
