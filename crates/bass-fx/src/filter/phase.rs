//! The phaser core: a chain of allpasses with feedback around it, solved without a delay so the
//! peaks stay sharp and in place however fast it sweeps.

use super::{drive_gains, Tuned};
use crate::average::Push;
use crate::tools::{out, round, warp, Geo, Lin, Pair};
use std::array::from_fn;

/// `STAGES` one-pole allpasses. They are tuned in twos; see [`AllpassChain::tick`].
pub(crate) struct AllpassChain<const STAGES: usize> {
    sr: f64,
    s: [Pair; STAGES],
    /// Low end of what is fed back, taken out so feedback sharpens peaks and not the bass.
    low: Pair,
    last: Option<Sound>,
    push: Push,
}

/// Groups of stages with a tuning of their own.
pub(crate) const GROUPS: usize = 4;

#[derive(Clone, Copy)]
struct Sound {
    g: [f64; GROUPS],
    feedback: f64,
    pre: f64,
    post: f64,
}

/// Highest feedback; at 1 it would sing.
const MAX_FEEDBACK: f64 = 0.95;
const CEILING: f64 = 1.6;

impl<const STAGES: usize> AllpassChain<STAGES> {
    pub fn new(sr: f64) -> Self {
        Self { sr, s: [Pair::ZERO; STAGES], low: Pair::ZERO, last: None, push: Default::default() }
    }

    pub fn reset(&mut self) {
        self.s = [Pair::ZERO; STAGES];
        self.low = Pair::ZERO;
        self.last = None;
        self.push = self.push.cleared();
    }

    pub fn average(&mut self, on: bool) {
        self.push = Push::new(on);
    }

    pub fn flush(&mut self) {
        self.s.iter_mut().chain([&mut self.low]).for_each(Pair::flush);
    }

    /// One sample. `g` are the tunings (see [`warp`]) of the groups, stage `i` is in group
    /// `i / 2 % GROUPS`; `feedback` is within ±1. Returns (what entered the chain, what came out).
    #[inline(always)]
    pub fn tick(&mut self, x: Pair, g: &[Pair; GROUPS], feedback: f64) -> (Pair, Pair) {
        let a: [Pair; GROUPS] = from_fn(|i| Pair::of(2.0) / (g[i] + 1.0));
        // What enters each stage: what the states before it hold, and a share of this sample.
        let mut held = [Pair::ZERO; STAGES];
        let mut share = [Pair::ZERO; STAGES];
        let (mut h, mut c) = (Pair::ZERO, Pair::of(1.0));
        for i in 0..STAGES {
            (held[i], share[i]) = (h, c);
            let a = a[i / 2 % GROUPS];
            let through = Pair::of(1.0) - a;
            h = h * through + self.s[i] * a;
            c = c * through;
        }
        let u = (x + (h - self.low) * feedback) * (Pair::of(1.0) / (Pair::of(1.0) - c * feedback));
        let u = round(u, CEILING);
        // Knowing what enters all of them, no stage has to wait for the one before.
        let y = u * c + h;
        for i in 0..STAGES {
            let after = if i + 1 < STAGES { u * share[i + 1] + held[i + 1] } else { y };
            self.s[i] = u * share[i] + held[i] + after - self.s[i];
        }
        // An eighth of the lowest group's frequency.
        self.low += (y - self.low) * (g[0] * 0.25);
        (u, y)
    }

    /// The voice filter: chain and input in equal parts, so the notches go all the way down.
    pub fn run_filter(&mut self, s: &Tuned, l: &mut [f32], r: &mut [f32]) {
        let (pre, post) = drive_gains(s.drive);
        let to = Sound {
            // At morph 0 the notches huddle, at 1 they spread over the whole range.
            g: from_fn(|i| warp((s.cutoff * ((i as f64 - 1.5) * 1.5 * s.morph).exp2()).max(10.0), self.sr)),
            feedback: MAX_FEEDBACK * (1.0 - (1.0 - s.reso).powf(1.5)),
            pre,
            post: post * (1.0 - 0.35 * s.reso),
        };
        let from = self.last.replace(to).unwrap_or(to);
        let n = l.len();
        let mut g: [Geo; GROUPS] = from_fn(|i| Geo::new(from.g[i], to.g[i], n));
        let mut feedback = Lin::new(from.feedback, to.feedback, n);
        let (mut pre, mut post) = (Lin::new(from.pre, to.pre, n), Lin::new(from.post, to.post, n));
        for (l, r) in l.iter_mut().zip(r.iter_mut()) {
            let x = self.push.take(Pair::new(*l, *r) * pre.next(), 1.0, 1.0);
            let now: [Pair; GROUPS] = from_fn(|i| Pair::of(g[i].next()));
            let (u, y) = self.tick(x, &now, feedback.next());
            let y = (u + y) * (0.5 * post.next());
            *l = out(y.0[0]);
            *r = out(y.0[1]);
        }
        self.flush();
    }
}
