//! The fingerboard: places the string cannot get past.
//!
//! Every fret beyond the stop (or, without frets, points spread along the board) is a stiff, lossy
//! spring that only pushes, and only when the string is on it. The buzz, growl, mwah and clack
//! come out of that. Solved for where the string will be, not for where it was, so a contact can
//! only take energy.

use crate::pair::Pair;
use crate::waves::{Waves, MASK};

/// Most places watched.
pub(crate) const PLACES: usize = 26;
/// Samples a contact is remembered after the string has left it: a buzzing string comes back.
const REMEMBER: u16 = 120;

/// What the board is made of, as the string feels it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Surface {
    /// N/m.
    pub stiffness: f64,
    /// Ns/m.
    pub loss: f64,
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
    spring: f64,
    loss: f64,
    give: f64,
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
            spring: 0.0,
            loss: 0.0,
            give: 1.0,
        }
    }

    /// `per_newton`: how far a force of 1 N for one sample moves the string.
    pub fn set_surface(&mut self, s: &Surface, per_newton: f64, dt: f64) {
        self.spring = s.stiffness * per_newton;
        self.loss = s.loss * per_newton / dt;
        self.give = 1.0 / (1.0 + self.spring + self.loss);
    }

    /// Where the places are, nearest the bridge first: (cell, clearance). Contacts that go on keep
    /// going; those that are gone let go.
    pub fn set_places(&mut self, waves: &mut Waves, places: impl Iterator<Item = (usize, f64)>) {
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
            waves.shift_below(self.cell[i], Pair([self.push[i], 0.0]));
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
        Pair([here.map(|i| self.push[i]).sum(), 0.0])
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
                    waves.lay(self.cell[i], Pair([self.push[i], 0.0]));
                }
            }
        }
    }
    #[inline(always)]
    pub fn pass(&self, waves: &mut Waves) {
        if self.touching > 0 {
            for i in 0..self.count {
                if self.held[i] > 0 {
                    waves.pass(self.cell[i], Pair([self.push[i], 0.0]));
                }
            }
        }
    }
    /// After the last of them: where the string is in the end.
    pub fn seen(&mut self, waves: &Waves) {
        for i in 0..self.count {
            if self.held[i] > 0 {
                self.was[i] = waves.shape(self.cell[i]).0[0];
            }
        }
    }

    /// One sample. Returns the push of the board on the string, as a displacement wave.
    #[inline(always)]
    pub fn tick(&mut self, waves: &mut Waves) -> (f64, bool) {
        if self.clear_for > 0 {
            self.clear_for -= 1;
            return (0.0, false);
        }
        let t = waves.t;
        let mut total = 0.0;
        let mut done = false;
        for i in 0..self.count {
            if self.due[i] > 0 {
                self.due[i] -= 1;
                continue;
            }
            let (a, b) = (t.wrapping_sub(self.cell[i]) & MASK, t.wrapping_add(self.cell[i]) & MASK);
            let free = waves.cells[a].0[0] + waves.cells[b].0[0];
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
                f = ((self.spring * (floor - free) - self.loss * (free - self.was[i])) * self.give).max(0.0);
            }
            self.push[i] += f;
            self.was[i] = free + f;
            self.held[i] = if f > 0.0 { REMEMBER } else { self.held[i].saturating_sub(1) };
            if self.held[i] == 0 {
                // Let go for good after this sample; until then it still has to add its push.
                self.held[i] = 1;
                done = true;
            }
            waves.lay(self.cell[i], Pair([f, 0.0]));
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

    /// After the sample in which [`Board::tick`] said that contacts are over.
    #[cold]
    pub fn let_go_done(&mut self, waves: &mut Waves) {
        for i in 0..self.count {
            if self.held[i] == 1 {
                self.let_go(waves, i);
            }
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
