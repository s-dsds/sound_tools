//! The fingerboard: places the string cannot get past.
//!
//! Every fret beyond the stop (or, without frets, points spread along the board) is a stiff, lossy
//! spring that only pushes, and only when the string is on it. The buzz, growl, mwah and clack
//! come out of that. Solved for where the string will be, not for where it was, so a contact can
//! only take energy.
//!
//! The first fifth of a millimetre may be softer than what is under it, as every real contact is
//! soft at first (Hertz) and the string near the stop lies on the flesh of the finger too. That is
//! what makes a string sing on the board: a hard contact spends its energy in the first period, a
//! soft one hands a little of it to the upper partials every time, and they swell.

use crate::pair::Pair;
use crate::waves::{Waves, MASK};

/// Most places watched.
pub(crate) const PLACES: usize = 26;
/// Samples a contact is remembered after the string has left it: a buzzing string comes back.
const REMEMBER: u16 = 120;
/// Samples without a push after which it may be forgotten together with others.
const QUIET: u16 = 12;
/// How deep the soft part of a contact goes (m).
const SKIN: f64 = 0.0002;

/// What the board is made of, as the string feels it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Surface {
    /// N/m.
    pub stiffness: f64,
    /// Ns/m.
    pub loss: f64,
    /// Both of the first [`SKIN`], if that is softer.
    pub skin: (f64, f64),
}

#[derive(Clone, Debug)]
pub(crate) struct Board {
    count: usize,
    cell: [usize; PLACES],
    /// How far the resting string is above it (m).
    clear: [f64; PLACES],
    push: [f64; PLACES],
    /// Where the board is for a contact that goes on.
    floor: [f64; PLACES],
    was: [f64; PLACES],
    held: [u16; PLACES],
    /// Samples until the string can be here at the earliest: most places are far from it most of
    /// the time.
    due: [u8; PLACES],
    /// Samples until it can be anywhere at all; `due` counts from then.
    clear_for: u8,
    /// One over the distance (m) the string moves in a sample at the most.
    slowness: f64,
    touching: usize,
    /// Which way it faces, in the string's two directions of motion.
    pub faces: Pair,
    spring: f64,
    loss: f64,
    give: f64,
    /// What is under the skin, on top of it. No spring: there is no skin.
    under: (f64, f64),
    /// One over the depth (m) where the skin's loss is all there. The more like the board it is, the
    /// sooner.
    grow: f64,
}

impl Board {
    pub fn new() -> Self {
        Self {
            count: 0,
            cell: [0; PLACES],
            clear: [1.0; PLACES],
            push: [0.0; PLACES],
            floor: [0.0; PLACES],
            was: [0.0; PLACES],
            held: [0; PLACES],
            due: [0; PLACES],
            clear_for: 0,
            slowness: 0.0,
            touching: 0,
            faces: Pair([1.0, 0.0]),
            spring: 0.0,
            loss: 0.0,
            give: 1.0,
            under: (0.0, 0.0),
            grow: 0.0,
        }
    }

    /// `per_newton`: how far a force of 1 N for one sample moves the string.
    pub fn set_surface(&mut self, s: &Surface, per_newton: f64, dt: f64) {
        self.spring = s.stiffness.min(s.skin.0) * per_newton;
        self.loss = s.loss.min(s.skin.1) * per_newton / dt;
        self.give = 1.0 / (1.0 + self.spring + self.loss);
        self.under = (s.stiffness * per_newton - self.spring, s.loss * per_newton / dt - self.loss);
        self.grow = 1.0 / (SKIN * (1.0 - s.skin.0 / s.stiffness)).max(1e-9);
    }

    /// Where the places are, nearest the bridge first: (cell, clearance), and which way they face.
    /// Contacts that go on keep going; those that are gone let go.
    pub fn set_places(&mut self, waves: &mut Waves, faces: Pair, places: impl Iterator<Item = (usize, f64)>) {
        if self.faces != faces {
            self.let_go_all(waves);
            self.faces = faces;
        }
        let mut n = 0;
        for (cell, clear) in places.take(PLACES) {
            if n < self.count && self.cell[n] != cell {
                self.let_go(waves, n);
            }
            self.cell[n] = cell;
            self.clear[n] = clear;
            self.due[n] = 0;
            n += 1;
        }
        for i in n..self.count {
            self.let_go(waves, i);
        }
        self.count = n;
        self.clear_for = 0;
    }

    /// Nearest place to the bridge and its clearance; the lowest ratio of clearance to distance
    /// from the stop decides how far the string can be pressed.
    pub fn places(&self) -> impl Iterator<Item = (usize, f64)> + '_ {
        (0..self.count).map(|i| (self.cell[i], self.clear[i]))
    }

    fn let_go(&mut self, waves: &mut Waves, i: usize) {
        if self.held[i] > 0 {
            waves.shift_below(self.cell[i], self.faces * self.push[i]);
            self.held[i] = 0;
            self.push[i] = 0.0;
            self.touching -= 1;
        }
    }

    /// Ends every contact. The caller's own copies of the waves must follow: returns whether
    /// anything changed.
    pub fn let_go_all(&mut self, waves: &mut Waves) {
        for i in 0..self.count {
            self.let_go(waves, i);
        }
    }

    /// The string was moved, or will not move by more than `step` metres in a sample from now on.
    pub fn look_out(&mut self, step: f64) {
        self.slowness = 1.0 / step.max(1e-12);
    }
    pub fn look_everywhere(&mut self) {
        self.due = [0; PLACES];
        self.clear_for = 0;
    }

    /// What it has pushed so far at cell `k`.
    pub fn at(&self, k: usize) -> Pair {
        let here = (0..self.count).filter(|&i| self.held[i] > 0 && self.cell[i] == k);
        self.faces * here.map(|i| self.push[i]).sum::<f64>()
    }
    /// The string is too far from it to get there in this sample.
    #[inline(always)]
    pub fn away(&self) -> bool {
        self.clear_for > 0
    }
    pub fn touching(&self) -> bool {
        self.touching > 0
    }

    /// First of all contacts, before any of them moves the string further: see [`Waves::lay`].
    #[inline(always)]
    pub fn lay(&self, waves: &mut Waves) {
        if self.touching > 0 {
            for i in 0..self.count {
                if self.held[i] > 0 {
                    waves.lay(self.cell[i], self.faces * self.push[i]);
                }
            }
        }
    }
    #[inline(always)]
    pub fn pass(&self, waves: &mut Waves) {
        if self.touching > 0 {
            for i in 0..self.count {
                if self.held[i] > 0 {
                    waves.pass(self.cell[i], self.faces * self.push[i]);
                }
            }
        }
    }
    /// After the last of them: where the string is in the end.
    pub fn seen(&mut self, waves: &Waves) {
        for i in 0..self.count {
            if self.held[i] > 0 {
                self.was[i] = waves.shape(self.cell[i]).dot(self.faces);
            }
        }
    }

    /// One sample. Returns the push of the board on the string, as a displacement wave. `ALONE`:
    /// nothing else touches the string, so that `lay` and `pass` are done here too, place by place;
    /// no two of them share a cell.
    #[inline(always)]
    pub fn tick<const ALONE: bool>(&mut self, waves: &mut Waves) -> (f64, bool) {
        if self.clear_for > 0 {
            self.clear_for -= 1;
            return (0.0, false);
        }
        self.meet::<ALONE>(waves)
    }

    /// Apart, so that a string that is nowhere near the board does not carry it along.
    #[inline(never)]
    fn meet<const ALONE: bool>(&mut self, waves: &mut Waves) -> (f64, bool) {
        let t = waves.t;
        let mut total = 0.0;
        let mut done = false;
        for i in 0..self.count {
            if self.due[i] > 0 {
                self.due[i] -= 1;
                continue;
            }
            let (a, b) = (t.wrapping_sub(self.cell[i]) & MASK, t.wrapping_add(self.cell[i]) & MASK);
            if ALONE && self.held[i] > 0 {
                waves.lay(self.cell[i], self.faces * self.push[i]);
            }
            let free = (waves.cells[a] + waves.cells[b]).dot(self.faces);
            if self.held[i] == 0 {
                let above = free + self.clear[i];
                if above >= 0.0 {
                    self.due[i] = (above * self.slowness).min(30.0) as u8;
                    continue;
                }
                self.push[i] = 0.0;
                self.touching += 1;
                // Should it have come faster than expected, the board is where it was found: a push
                // from deeper inside would give it energy it never lost.
                self.floor[i] = -self.clear[i] + (above + 1.0 / self.slowness).min(0.0);
                self.was[i] = self.floor[i];
            }
            let floor = self.floor[i];
            let mut f = 0.0;
            if free < floor {
                let (deep, by) = (floor - free, free - self.was[i]);
                f = if self.under.0 > 0.0 {
                    self.press(deep, by)
                } else {
                    ((self.spring * deep - self.loss * by) * self.give).max(0.0)
                };
            }
            self.push[i] += f;
            self.was[i] = free + f;
            self.held[i] = if f > 0.0 { REMEMBER } else { self.held[i].saturating_sub(1) };
            if self.held[i] == 0 {
                // Let go for good after this sample; until then it still has to add its push.
                self.held[i] = 1;
                done = true;
            }
            waves.lay(self.cell[i], self.faces * f);
            if ALONE {
                waves.pass(self.cell[i], self.faces * self.push[i]);
            }
            total += f;
        }
        if self.touching == 0 {
            let first = self.due[..self.count].iter().fold(30, |a, d| a.min(*d));
            if first > 1 {
                self.due[..self.count].iter_mut().for_each(|d| *d -= first);
                self.clear_for = first;
            }
        }
        (total, done)
    }

    /// The push of a board with a skin on a string that would be `deep` in it and came `by` in this
    /// sample.
    #[inline(always)]
    fn press(&self, deep: f64, by: f64) -> f64 {
        // The loss grows with the depth (Hunt and Crossley 1975): were it there at once, the string
        // would feel a blow every time it touches, and ring with it.
        let loss = self.loss * (deep * self.grow).min(1.0);
        let soft = ((self.spring * deep - loss * by) / (1.0 + self.spring + loss)).max(0.0);
        if soft >= deep - SKIN {
            return soft;
        }
        // Through the skin. No further out than its bottom, or it is the skin's again.
        let (spring, loss) = (self.under.0, self.loss + self.under.1);
        let pull = self.spring * deep + spring * (deep - SKIN) - loss * by;
        (pull / (1.0 + self.spring + spring + loss)).clamp(0.0, deep - SKIN)
    }

    /// After the sample in which [`Board::tick`] said that contacts are over.
    #[cold]
    pub fn let_go_done(&mut self, waves: &mut Waves) {
        // All that have not pushed for a while, in one go along the string.
        let mut sum = 0.0;
        let mut below = usize::MAX;
        for i in (0..self.count).rev() {
            if self.held[i] == 0 || self.held[i] > REMEMBER - QUIET {
                continue;
            }
            if below != usize::MAX {
                waves.shift(self.cell[i], below, self.faces * sum);
            }
            sum += self.push[i];
            below = self.cell[i];
            self.held[i] = 0;
            self.push[i] = 0.0;
            self.touching -= 1;
        }
        if below != usize::MAX {
            waves.shift(0, below, self.faces * sum);
        }
    }

    pub fn clear(&mut self) {
        self.held = [0; PLACES];
        self.push = [0.0; PLACES];
        self.touching = 0;
    }
    /// The waves were made smaller by this factor.
    pub fn scale(&mut self, by: f64) {
        self.push.iter_mut().chain(&mut self.was).for_each(|v| *v *= by);
    }
}
