//! What a gesture means for every string: which are struck, which only go quiet, and when.

use super::action::Tool;
use super::gesture::{Cx, Gesture};
use super::hands::Course;
use super::styles::{Grip, Into, Length, Manner, Means, With};
use super::voicing::Shape;
use crate::kind::MAX_STRINGS;

/// Shortest gap of a grace that had to hurry, in seconds.
pub const HURRIED: f32 = 0.012;

/// A gesture, and what it means for every string.
pub struct Plan<'a> {
    pub g: &'a Gesture,
    pub shape: Shape,
    pub over: (usize, usize),
    /// Strings the right hand hits.
    pub struck: [bool; MAX_STRINGS],
    /// Strings this very stroke struck a moment ago, before more of its keys came. They ring on;
    /// a finger that has to be somewhere else is so without another strike.
    pub rings: [bool; MAX_STRINGS],
    /// When it begins, and when the first string of the note is struck.
    pub start: u64,
    pub at: u64,
}


impl<'a> Plan<'a> {
    pub fn new(cx: &Cx, g: &'a Gesture, courses: &[Course; MAX_STRINGS]) -> Self {
        let m = &g.manner;
        let shape = with_octave(cx, g);
        let over = strings_over(g, &shape, cx.kind.tuning().len());
        let (start, at) = times(cx, g);
        let hit = |s: usize| (over.0..over.1).contains(&s) && (shape.fret(s).is_some() || sweeps(m));
        let rings = |s: usize| {
            let this = courses[s].wire.rings && g.joins.is_some_and(|began| courses[s].wire.struck >= Some(began));
            this && shape.fret(s).is_some() && !matches!(m.grip, Grip::Dead(_))
        };
        Self { g, shape, over, struck: std::array::from_fn(hit), rings: std::array::from_fn(rings), start, at }
    }
}

fn times(cx: &Cx, g: &Gesture) -> (u64, u64) {
    match g.manner.into {
        // Its graces are over.
        _ if g.known && g.joins.is_some() => (g.at, g.at),
        Into::Rake { strings, gap } => {
            let grace = cx.frames(f32::from(strings) * gap);
            if g.known {
                let start = g.at.saturating_sub(grace).max(cx.now);
                (start, g.at.max(start + u64::from(strings) * cx.frames(HURRIED)))
            } else {
                (g.at, g.at + grace)
            }
        }
        Into::Slide(_) if g.known => {
            let start = g.at.saturating_sub(cx.frames(cx.s.slide)).max(cx.now);
            (start, start)
        }
        _ => (g.at, g.at),
    }
}

/// Whether the hand hits what is between the strings of the chord too.
pub fn sweeps(m: &Manner) -> bool {
    matches!(m.means, Means::Pluck(Tool::Pick | Tool::Felt)) && !m.line
}

/// The shape, with the octave on top if the manner has one and the neck too.
fn with_octave(cx: &Cx, g: &Gesture) -> Shape {
    let mut shape = g.shape;
    if let (With::Octave, Some((s, f))) = (g.manner.with, g.shape.played().next()) {
        // In fourths an octave is always two strings and two frets up.
        if s + 2 < cx.kind.tuning().len() && f >= 0 && f + 2 <= cx.kind.frets() as i8 {
            shape.frets[s + 2] = f + 2;
        }
    }
    shape
}

fn strings_over(g: &Gesture, shape: &Shape, strings: usize) -> (usize, usize) {
    let (mut first, mut last) = (g.over.0.min(strings), g.over.1.min(strings));
    if g.manner.with == With::Octave {
        last = last.max(shape.played().last().map_or(0, |(s, _)| s + 1));
    }
    let m = &g.manner;
    if m.grip == Grip::Press && m.length == Length::Held {
        // A chord that is left to ring starts on its first string, not on dead ones beside it.
        first = first.max(shape.played().next().map_or(0, |(s, _)| s));
        last = last.min(shape.played().last().map_or(strings, |(s, _)| s + 1));
    }
    let count = shape.played().filter(|(s, _)| (first..last).contains(s)).count();
    // On the way up the hand has left before it gets to the lowest strings of a large chord.
    if g.up && count >= 4 {
        let mut skip = count / 3;
        while skip > 0 {
            skip -= usize::from(shape.fret(first).is_some());
            first += 1;
        }
    }
    (first, last)
}

/// The scratch that goes before a chord in the same manner.
pub fn scratch(m: &Manner) -> Manner {
    Manner { grip: Grip::Dead(0.03), strength: 0.55 * m.strength, into: Into::Straight, ..*m }
}


/// If a style bends its notes and there is a fret for it: how many frets below its place a finger
/// starts, and the semitones it pushes. `room`: frets the whole hand has below it.
pub fn bent(g: &Gesture, fret: i8, room: i8) -> Option<(f32, f32)> {
    let Into::Push { frets, short } = g.manner.into else { return None };
    if fret < 1 || room < 1 {
        return None;
    }
    // One finger pushes a whole tone with the others behind it; a chord goes half of that.
    let frets = if g.shape.count() == 1 { frets.min(f32::from(room)) } else { 1.0 };
    Some((frets, frets - short * frets * 0.5))
}
