//! Metal that is bent so far that it gets stretched: the stretch pulls every place back with the slope
//! there times the square of all of them, which hands energy on from the slow modes a blow sets off to
//! those three times as fast, and on. That is how a crash opens up after it was hit.
//!
//! What the stretch holds is carried along as one number, the root of its energy, and is given and
//! taken against the speed of the metal so that the two always add up: however hard the blow and
//! however low the sample rate, nothing can feed itself.

use super::bank::{Bank, Lanes};
use super::lanes::V;
use std::ops::Range;

pub struct Stretch {
    stiff: f32,
    /// The root of twice the energy it holds.
    held: f32,
    /// How steep the metal is at eight places, each seen by one lane of modes, and how much steeper it
    /// gets within a frame.
    slopes: V,
    rates: V,
    /// What a pull at each place, a push at the struck point and one at each second input do to those
    /// rates.
    own: V,
    push: V,
    taps: V,
    /// How steep it must be for the stretch to matter.
    least: f32,
}

impl Stretch {
    pub fn new(bank: &Bank, groups: Range<usize>, stiff: f32) -> Self {
        let (mut own, mut push, mut taps, mut soft) = (V::ZERO, V::ZERO, V::ZERO, V::ZERO);
        for g in &bank.groups[groups] {
            own = own + g.kick * g.kick;
            push = push + g.kick * g.at;
            taps = taps + g.kick * g.tap;
            soft = soft + g.kick * g.slope;
        }
        let softest = soft.0.iter().fold(1e-12f32, |m, v| m.max(*v));
        Self { stiff, held: 0.0, slopes: V::ZERO, rates: V::ZERO, own, push, taps, least: 5e-5 / softest }
    }

    /// Goes on from what the metal does already, and from what `old`, the stretch of the same metal, holds.
    pub fn take_over(&mut self, bank: &Bank, groups: Range<usize>, old: Option<&Stretch>) {
        (self.slopes, self.rates) = (V::ZERO, V::ZERO);
        for g in &bank.groups[groups] {
            self.slopes = self.slopes + g.im * g.slope;
            self.rates = self.rates + g.re * g.kick;
        }
        let real = (0.5 * self.stiff).sqrt() * (self.slopes * self.slopes).sum();
        self.held = old.map_or(real, |o| o.held.clamp(-real, real));
    }

    /// Whether there is still enough of it to be worth the work.
    pub fn matters(&self) -> bool {
        self.stiff * (self.slopes * self.slopes).sum() > self.least
    }

    /// One frame, like [`Bank::step`].
    #[inline]
    pub fn step(&mut self, bank: &mut Bank, groups: Range<usize>, push: f32, taps: &Lanes) -> [f32; 3] {
        let (push, taps) = (V::all(push), V(*taps));
        // Which way the energy it holds grows, place by place.
        let grows = self.slopes * V::all((2.0 * self.stiff).sqrt());
        let rates = self.rates + self.push * push + self.taps * taps;
        // The middle of this frame, solved for with the metal giving way at the same time.
        let middle = (self.held + 0.5 * (grows * rates).sum()) / (1.0 + 0.25 * (grows * grows * self.own).sum());
        self.held = 2.0 * middle - self.held;
        let pulls = grows * V::all(-middle);
        let (mut n, mut a, mut b, mut s, mut r) = (V::ZERO, V::ZERO, V::ZERO, V::ZERO, V::ZERO);
        for g in &mut bank.groups[groups] {
            let v = g.re + g.at * push + g.tap * taps + g.kick * pulls;
            let im = v * g.ci + g.im * g.cr;
            g.re = v * g.cr - g.im * g.ci;
            g.im = im;
            n = n + im * g.near;
            a = a + im * g.left;
            b = b + im * g.right;
            s = s + im * g.slope;
            r = r + g.re * g.kick;
        }
        (self.slopes, self.rates) = (s, r);
        // It may not hold more than there is by the shape of the metal; what is over is lost.
        let real = (0.5 * self.stiff).sqrt() * (s * s).sum();
        if self.held.abs() > real {
            self.held += (real.copysign(self.held) - self.held) * EASE;
        }
        [n.sum(), a.sum(), b.sum()]
    }

    /// Twice the energy it holds, joules.
    #[cfg(test)]
    pub fn energy(&self) -> f32 {
        self.held * self.held
    }
}

/// How fast it goes back to what the shape says, per frame.
const EASE: f32 = 0.05;
