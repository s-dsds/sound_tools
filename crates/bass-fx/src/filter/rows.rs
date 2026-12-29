//! Two filters made of many small ones in a row: "Zap", which only turns phases, so that every
//! attack becomes a short falling chirp, and "Notch row", six gaps that move together.

use super::{drive_gains, Tuned};
use crate::average::Push;
use crate::tools::{out, warp, Geo, Lin, Pair};
use std::array::from_fn;

/// Fewest and most sections of a Zap.
const SECTIONS: [usize; 2] = [4, 40];
/// How long another number of sections takes to fade in, in seconds.
const COUNT_FADE: f64 = 0.004;

/// What both have in common: unlike the other kinds they leave the sound alone until Drive is
/// turned up, or a row of allpasses would not be flat.
#[derive(Clone, Copy)]
struct Driven {
    pre: f64,
    post: f64,
    share: f64,
}

impl Driven {
    fn new(drive: f64) -> Self {
        let (pre, post) = drive_gains(drive);
        Self { pre, post, share: (8.0 * drive).min(1.0) }
    }
}

struct Input {
    push: Push,
    last: Option<Driven>,
}

/// The driven input of a block, made sample by sample.
struct Flow<'a> {
    push: &'a mut Push,
    glide: [Lin; 3],
    still: bool,
}

impl Input {
    fn flow(&mut self, to: Driven, n: usize) -> Flow<'_> {
        let from = self.last.replace(to).unwrap_or(to);
        let glide = [Lin::new(from.pre, to.pre, n), Lin::new(from.post, to.post, n), Lin::new(from.share, to.share, n)];
        Flow { push: &mut self.push, glide, still: from.share == 0.0 && to.share == 0.0 }
    }
}

impl Flow<'_> {
    #[inline(always)]
    fn next(&mut self, x: Pair) -> Pair {
        if self.still {
            return x;
        }
        let [pre, post, share] = &mut self.glide;
        let hot = self.push.take(x * pre.next(), 1.0, 1.0) * post.next();
        x + (hot - x) * share.next()
    }
}

/// Second-order allpasses, all tuned alike.
pub(super) struct Zap {
    sr: f64,
    s: [[Pair; 2]; SECTIONS[1]],
    input: Input,
    last: Option<(f64, f64)>,
    count: usize,
    /// The number of sections before, and how far the new one has taken over.
    leaving: Option<(usize, f64)>,
    /// Sections kept running: those needed since the start, so that a number that comes back finds
    /// them in tune with the sound.
    top: usize,
    /// How long its lowest notes take to come out, in frames.
    pub late: usize,
}

impl Zap {
    pub fn new(sr: f64) -> Self {
        Self {
            sr,
            s: [[Pair::ZERO; 2]; SECTIONS[1]],
            input: Input { push: Push::default(), last: None },
            last: None,
            count: 0,
            leaving: None,
            top: 0,
            late: 0,
        }
    }

    pub fn reset(&mut self) {
        let push = self.input.push.cleared();
        *self = Self { input: Input { push, last: None }, ..Self::new(self.sr) };
    }

    pub fn average(&mut self, on: bool) {
        self.input.push = Push::new(on);
    }

    pub fn run(&mut self, s: &Tuned, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let q = 0.35 * (6.0f64 / 0.35).powf(s.reso);
        let to = (warp(s.cutoff, self.sr), 1.0 / q);
        let wanted = SECTIONS[0] + ((SECTIONS[1] - SECTIONS[0]) as f64 * s.morph).round() as usize;
        let from = self.last.replace(to).unwrap_or_else(|| {
            self.count = wanted;
            to
        });
        if wanted != self.count && self.leaving.is_none() {
            self.leaving = Some((self.count, 0.0));
            self.count = wanted;
        }
        self.top = self.top.max(self.count);
        self.late = (self.count as f64 * 4.0 * q * self.sr / (std::f64::consts::TAU * s.cutoff)) as usize;
        let mut flow = self.input.flow(Driven::new(s.drive), n);
        let (mut g, mut k) = (Geo::new(from.0, to.0, n), Lin::new(from.1, to.1, n));
        let (old, x0) = self.leaving.unwrap_or((self.count, 1.0));
        let step = 1.0 / (COUNT_FADE * self.sr);
        for (i, (l, r)) in l.iter_mut().zip(r.iter_mut()).enumerate() {
            let (g, k) = (g.next(), k.next());
            let a = 1.0 / (1.0 + g * (g + k));
            let mut x = flow.next(Pair::new(*l, *r));
            let mut was = x;
            let mut now = x;
            for (j, s) in self.s[..self.top].iter_mut().enumerate() {
                let band = (s[0] + (x - s[1]) * g) * a;
                let low = s[1] + band * g;
                *s = [band * 2.0 - s[0], low * 2.0 - s[1]];
                x = x - band * (2.0 * k);
                if j + 1 == old {
                    was = x;
                }
                if j + 1 == self.count {
                    now = x;
                }
            }
            let share = (x0 + (i + 1) as f64 * step).min(1.0);
            let y = was + (now - was) * (share * share * (3.0 - 2.0 * share));
            *l = out(y.0[0]);
            *r = out(y.0[1]);
        }
        let x = x0 + n as f64 * step;
        self.leaving = self.leaving.filter(|_| x < 1.0).map(|(old, _)| (old, x));
        self.s.iter_mut().flatten().for_each(Pair::flush);
    }
}

const NOTCHES: usize = 6;

/// Six notches an even number of octaves apart, the third one at the cutoff.
pub(super) struct NotchRow {
    sr: f64,
    s: [[Pair; 2]; NOTCHES],
    input: Input,
    last: Option<Row>,
}

#[derive(Clone, Copy)]
struct Row {
    g: [f64; NOTCHES],
    k: f64,
    depth: [f64; NOTCHES],
}

impl NotchRow {
    pub fn new(sr: f64) -> Self {
        Self { sr, s: [[Pair::ZERO; 2]; NOTCHES], input: Input { push: Push::default(), last: None }, last: None }
    }

    pub fn reset(&mut self) {
        let push = self.input.push.cleared();
        *self = Self { input: Input { push, last: None }, ..Self::new(self.sr) };
    }

    pub fn average(&mut self, on: bool) {
        self.input.push = Push::new(on);
    }

    pub fn run(&mut self, s: &Tuned, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let octaves = 0.25 + 1.25 * s.morph;
        let hz: [f64; NOTCHES] = from_fn(|i| s.cutoff * (octaves * (i as f64 - 2.0)).exp2());
        let to = Row {
            g: hz.map(|hz| warp(hz.clamp(10.0, 20_000.0), self.sr)),
            k: 1.0 / (1.5 * 8f64.powf(s.reso)),
            // What would lie over the top of hearing bows out on the way there.
            depth: hz.map(|hz| (0.75 + 0.25 * s.reso) * ((20_000.0 - hz) / 4000.0).clamp(0.0, 1.0)),
        };
        let from = self.last.replace(to).unwrap_or(to);
        let mut flow = self.input.flow(Driven::new(s.drive), n);
        let mut g: [Geo; NOTCHES] = from_fn(|i| Geo::new(from.g[i], to.g[i], n));
        let mut depth: [Lin; NOTCHES] = from_fn(|i| Lin::new(from.depth[i], to.depth[i], n));
        let mut k = Lin::new(from.k, to.k, n);
        for (l, r) in l.iter_mut().zip(r.iter_mut()) {
            let mut x = flow.next(Pair::new(*l, *r));
            let k = k.next();
            for ((s, g), depth) in self.s.iter_mut().zip(&mut g).zip(&mut depth) {
                let g = g.next();
                let band = (s[0] + (x - s[1]) * g) * (1.0 / (1.0 + g * (g + k)));
                let low = s[1] + band * g;
                *s = [band * 2.0 - s[0], low * 2.0 - s[1]];
                x = x - band * (k * depth.next());
            }
            *l = out(x.0[0]);
            *r = out(x.0[1]);
        }
        self.s.iter_mut().flatten().for_each(Pair::flush);
    }
}
