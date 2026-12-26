//! Something soft resting on the string: a palm by the bridge, the fingers of the left hand on a
//! dead string, one finger on a node, a piece of foam.
//!
//! It takes speed from the string where it touches and a little of its freedom, nothing else. A
//! wide one is three points: one alone, pressed hard, would not deaden the string but cut it in
//! two that both ring. Fingers laid on a string to deaden it are eight, and none of them holds it: a
//! wave that comes along meets a little more flesh at each, and is swallowed rather than sent back.

use crate::pair::Pair;
use crate::waves::{Waves, MASK};

const POINTS: usize = 8;
/// Where they are across its width. Not evenly: a partial with a node under every one of them would
/// ring on through a dead string as a whistle, and evenly spaced points share the nodes of many.
const HEEL: [f64; 3] = [-0.5, -0.2, 0.5];
/// The same for fingers, and how much of the weight each has: lightly where the waves come from. They
/// lie mostly in front of the fret they were at, where a hand does not sit in the middle of a node.
const FLAT: [(f64, f64); POINTS] =
    [(-0.8, 0.05), (-0.69, 0.08), (-0.57, 0.10), (-0.4, 0.13), (-0.27, 0.14), (-0.11, 0.16), (0.03, 0.17), (0.2, 0.17)];

/// A soft thing on the string. All lengths in metres, from the bridge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touch {
    pub place: f64,
    pub width: f64,
    /// 0 not there, 0.1 a finger that brushes a node, 0.5 a palm, 1 a hand that means it.
    pub weight: f64,
    /// How springy it is, 0..=1: flesh gives way (0), foam and a heavy palm hold the string (1)
    /// and make what is left of the note a little sharper and more wooden.
    pub spring: f64,
    /// Fingers laid flat, that swallow what comes along; otherwise it is one thing that holds the string.
    pub flat: bool,
}

impl Touch {
    pub const NONE: Touch = Touch { place: 0.1, width: 0.0, weight: 0.0, spring: 0.0, flat: false };

    /// The heel of the hand by the bridge.
    pub fn palm(weight: f64) -> Self {
        Self { place: 0.022, width: 0.018, weight, spring: 0.3, flat: false }
    }
    /// Foam under the strings at the bridge.
    pub fn foam(weight: f64) -> Self {
        Self { place: 0.03, width: 0.022, weight, spring: 0.8, flat: false }
    }
    /// A fingertip that only brushes the string at `place`: harmonics, if there is a node.
    pub fn brush(place: f64) -> Self {
        Self { place, width: 0.004, weight: 0.12, spring: 0.0, flat: false }
    }
    /// Fingers of the left hand laid on the string at `place`: a dead string.
    pub fn fingers(place: f64, weight: f64) -> Self {
        Self { place, width: 0.09, weight, spring: 0.0, flat: true }
    }

    pub(crate) fn clean(self) -> Self {
        let c = crate::clean;
        Self {
            place: c(self.place, 0.001, 2.0, 0.1),
            width: c(self.width, 0.0, 0.3, 0.0),
            weight: c(self.weight, 0.0, 1.0, 0.0),
            spring: c(self.spring, 0.0, 1.0, 0.0),
            flat: self.flat,
        }
    }
}

/// Drag of flat fingers that lie on the string with all their weight, against the string's own
/// resistance: one that has as much sends back a half and lets a quarter of the energy through.
const SWALLOW: f64 = 2.6;

#[derive(Clone, Copy, Debug)]
struct Point {
    cell: usize,
    /// Share of the drag and spring, against one of three alike.
    part: f64,
    /// Its drag and spring now, and one over one and both.
    drag: f64,
    spring: f64,
    give: f64,
    push: Pair,
    was: Pair,
    /// Where its spring is at rest: something soft goes along when the string is pulled aside,
    /// and is back within a few milliseconds.
    rest: Pair,
    /// Just laid down: where the string is has still to be looked up.
    fresh: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct Damper {
    points: [Point; POINTS],
    count: usize,
    pub on: bool,
    /// Drag and spring now, as fractions of the string's own resistance.
    drag: f64,
    spring: f64,
    pub want: Touch,
    /// Metres it lies beside where it is meant to: no hand comes down in the same place twice.
    pub beside: f64,
}

impl Damper {
    pub fn new() -> Self {
        let none = Pair::ZERO;
        let p = Point { cell: 0, part: 1.0, drag: 0.0, spring: 0.0, give: 1.0, push: none, was: none, rest: none, fresh: false };
        Self { points: [p; POINTS], count: 0, on: false, drag: 0.0, spring: 0.0, want: Touch::NONE, beside: 0.0 }
    }

    /// Moves towards what is wanted; every few samples. `cells` per metre, `free`: cells that can
    /// be touched, `per_newton` as for the board.
    pub fn glide(&mut self, waves: &mut Waves, cells: f64, free: usize, per_newton: f64, quick: f64) {
        let w = self.want;
        let on = w.weight > 0.0;
        if !on && !self.on {
            return;
        }
        if on {
            // Where the points are now to be; two never share a cell.
            let mut at = [(0usize, 1.0); POINTS];
            let mut n = 0;
            for i in 0..if w.flat { POINTS } else { HEEL.len() } {
                let (x, part) = if w.flat { FLAT[i] } else { (HEEL[i], 1.0) };
                let x = w.place + w.width * x + if w.flat { self.beside } else { 0.0 };
                let k = ((x * cells).round().max(1.0) as usize).max(if n > 0 { at[n - 1].0 + 1 } else { 1 });
                if k < free {
                    at[n] = (k, part);
                    n += 1;
                }
            }
            for i in 0..self.count.max(n) {
                let here = i < self.count;
                if here && (i >= n || self.points[i].cell != at[i].0) {
                    waves.shift_below(self.points[i].cell, self.points[i].push);
                }
                if i < n && (!here || self.points[i].cell != at[i].0) {
                    let (cell, part) = at[i];
                    let none = Pair::ZERO;
                    self.points[i] = Point { cell, part, push: none, was: none, rest: none, fresh: true, ..self.points[i] };
                }
            }
            self.count = n;
            self.on = n > 0;
        }
        // Most of what a player does is in the light touches; a hand that means it weighs many times
        // what the string can move.
        let soft = w.weight * w.weight;
        let soft = if on { soft } else { 0.0 };
        // All flat fingers together: about what takes most from a wave without sending it back.
        let drag = if w.flat { SWALLOW * w.weight } else { 4.0 * soft * (1.0 + 14.0 * soft) };
        let drag = if on { drag } else { 0.0 };
        let spring = 40_000.0 * w.spring * soft * per_newton;
        for p in &mut self.points[..self.count] {
            p.rest = p.rest * (1.0 - 0.3 * quick);
        }
        self.drag += (drag - self.drag) * quick;
        self.spring += (spring - self.spring) * quick;
        for p in &mut self.points[..self.count] {
            (p.drag, p.spring) = (self.drag * p.part, self.spring * p.part);
            p.give = 1.0 / (1.0 + p.drag + p.spring);
        }
        if !on && self.drag < 1e-3 {
            self.lift(waves);
        }
    }

    pub fn lift(&mut self, waves: &mut Waves) {
        for p in &self.points[..self.count] {
            waves.shift_below(p.cell, p.push);
        }
        self.forget();
    }

    /// Lets go of the points at `free` and beyond: the string there is about to be cut off.
    pub fn lift_beyond(&mut self, waves: &mut Waves, free: usize) {
        while self.count > 0 && self.points[self.count - 1].cell >= free {
            self.count -= 1;
            let p = self.points[self.count];
            waves.shift_below(p.cell, p.push);
        }
        self.on = self.count > 0;
    }

    pub fn drag(&self) -> f64 {
        self.points[..self.count].iter().map(|p| p.part).sum::<f64>() * self.drag / 3.0
    }
    /// What it has pushed so far at cell `k`.
    pub fn at(&self, k: usize) -> Pair {
        self.points[..self.count].iter().filter(|p| p.cell == k).fold(Pair::ZERO, |a, p| a + p.push)
    }
    /// The next point just laid down, until [`Damper::found`] tells where the string was there.
    pub fn fresh(&self) -> Option<usize> {
        self.points[..self.count].iter().find(|p| p.fresh).map(|p| p.cell)
    }
    pub fn found(&mut self, was: Pair) {
        if let Some(p) = self.points[..self.count].iter_mut().find(|p| p.fresh) {
            (p.was, p.rest, p.fresh) = (was, was, false);
        }
    }
    pub fn forget(&mut self) {
        self.count = 0;
        self.on = false;
        self.drag = 0.0;
        self.spring = 0.0;
    }

    /// Before (`sign` -1) and after (1) the string is put somewhere else in no time: that is not
    /// a speed.
    pub fn follow(&mut self, waves: &Waves, sign: f64) {
        for p in &mut self.points[..self.count] {
            let y = waves.shape(p.cell) * sign;
            p.was += y;
            p.rest += y;
        }
    }

    pub fn scale(&mut self, by: f64) {
        for p in &mut self.points {
            p.push = p.push * by;
            p.was = p.was * by;
            p.rest = p.rest * by;
        }
    }

    #[inline(always)]
    pub fn lay(&self, waves: &mut Waves) {
        for p in &self.points[..self.count] {
            waves.lay(p.cell, p.push);
        }
    }
    #[inline(always)]
    pub fn pass(&self, waves: &mut Waves) {
        for p in &self.points[..self.count] {
            waves.pass(p.cell, p.push);
        }
    }
    pub fn seen(&mut self, waves: &Waves) {
        for p in &mut self.points[..self.count] {
            p.was = waves.shape(p.cell);
        }
    }
    /// One sample. `ALONE`: nothing else touches the string, so that `lay` and `pass` are done here too,
    /// place by place; no two of them share a cell.
    #[inline(always)]
    pub fn tick<const ALONE: bool>(&mut self, waves: &mut Waves) {
        let t = waves.t;
        for p in &mut self.points[..self.count] {
            let (a, b) = (t.wrapping_sub(p.cell) & MASK, t.wrapping_add(p.cell) & MASK);
            let mut free = waves.cells[a] + waves.cells[b];
            if ALONE {
                free += p.push;
            }
            let f = ((free - p.was) * p.drag + (free - p.rest) * p.spring) * -p.give;
            p.push += f;
            p.was = free + f;
            if ALONE {
                waves.lay(p.cell, p.push);
                waves.pass(p.cell, p.push);
            } else {
                waves.lay(p.cell, f);
            }
        }
    }
}
