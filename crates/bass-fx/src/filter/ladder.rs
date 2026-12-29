//! The filters with a voice of their own: transistor ladder, diode ladder, and the screamer.
//!
//! All three solve their feedback without a delay (trapezoidal integrators), so they stay in tune
//! and survive any sweep. What saturates in the loop has no memory of its own and therefore turns
//! no phases: they sing at the cutoff however hard they are driven.

use super::{drive_gains, Tuned};
use crate::average::Push;
use crate::tools::{out, round, warp, Geo, Lin, Pair};
use crate::FilterKind;
use dsp_kit::filter::DcBlocker;

/// Everything a ladder glides between blocks.
#[derive(Clone, Copy)]
struct Sound {
    g: f64,
    k: f64,
    /// How much of the input is kept out of the feedback, and so survives resonance.
    keep: f64,
    pre: f64,
    post: f64,
    /// Share of the shallow output (two poles) against the steep one.
    shallow: f64,
}

struct Glide {
    g: Geo,
    k: Lin,
    keep: Lin,
    pre: Lin,
    post: Lin,
    shallow: Lin,
}

impl Sound {
    fn to(self, to: &Self, n: usize) -> Glide {
        Glide {
            g: Geo::new(self.g, to.g, n),
            k: Lin::new(self.k, to.k, n),
            keep: Lin::new(self.keep, to.keep, n),
            pre: Lin::new(self.pre, to.pre, n),
            post: Lin::new(self.post, to.post, n),
            shallow: Lin::new(self.shallow, to.shallow, n),
        }
    }
}

/// Holds the last settings with what was worked out from them.
struct Memo {
    sr: f64,
    last: Option<(Tuned, Sound)>,
}

impl Memo {
    /// Where the block starts and ends.
    fn glide(&mut self, s: &Tuned, n: usize, sound: fn(&Tuned, f64) -> Sound) -> Glide {
        let to = match &self.last {
            Some((was, sound)) if was == s => *sound,
            _ => sound(s, self.sr),
        };
        let from = self.last.replace((*s, to)).map_or(to, |(_, sound)| sound);
        from.to(&to, n)
    }
}

/// Four poles, feedback around all of them, saturation at the input, halfway down and in the
/// feedback.
pub(super) struct Ladder {
    s: [Pair; 4],
    memo: Memo,
    /// Into it and out of it.
    push: [Push; 2],
}

/// Ceilings of the feedback and of the middle of the ladder. The resonance can grow to about the
/// first, loud enough to lead the sound.
const FEEDBACK_CEILING: f64 = 1.1;
const MIDDLE_CEILING: f64 = 1.6;

fn ladder_sound(s: &Tuned, sr: f64) -> Sound {
    let (pre, post) = drive_gains(s.drive);
    Sound {
        g: warp(s.cutoff, sr),
        // 4 is where it starts to sing.
        k: 4.35 * s.reso,
        keep: 0.12 + 0.88 * s.morph,
        pre,
        post,
        shallow: if s.kind == FilterKind::Ladder12 { 1.0 } else { 0.0 },
    }
}

impl Ladder {
    pub fn new(sr: f64) -> Self {
        Self { s: [Pair::ZERO; 4], memo: Memo { sr, last: None }, push: Default::default() }
    }

    pub fn reset(&mut self) {
        self.s = [Pair::ZERO; 4];
        self.memo.last = None;
        self.push = self.push.map(|p| p.cleared());
    }

    pub fn average(&mut self, on: bool) {
        self.push = [Push::new(on); 2];
    }

    pub fn run(&mut self, settings: &Tuned, l: &mut [f32], r: &mut [f32]) {
        let mut p = self.memo.glide(settings, l.len(), ladder_sound);
        let [mut s1, mut s2, mut s3, mut s4] = self.s;
        for (l, r) in l.iter_mut().zip(r.iter_mut()) {
            let g = p.g.next();
            let k = p.k.next();
            let a = 1.0 / (1.0 + g);
            let big = g * a;
            let x = self.push[0].take(Pair::new(*l, *r) * p.pre.next(), 1.0, 1.0);
            // Each pole's output is a share of what enters plus what its state holds. Both are
            // worked out up front, so the poles need not wait for each other.
            let big2 = big * big;
            let direct = big2 * big2;
            let h1 = s1 * a;
            let h2 = h1 * big + s2 * a;
            let h3 = s3 * a;
            let h4 = h3 * big + s4 * a;
            let kept = x * p.keep.next();
            // The last pole with this very sample's input, and from it the feedback.
            let y4 = (round(h2, MIDDLE_CEILING) * big2 + h4 + (x + kept * k) * direct) * (1.0 / (1.0 + k * direct));
            let u = x - round(y4 - kept, FEEDBACK_CEILING) * k;

            let y1 = u * big + h1;
            let y2 = u * big2 + h2;
            let m = round(y2, MIDDLE_CEILING);
            let y3 = m * big + h3;
            let y4 = m * big2 + h4;
            s1 = y1 * 2.0 - s1;
            s2 = y2 * 2.0 - s2;
            s3 = y3 * 2.0 - s3;
            s4 = y4 * 2.0 - s4;

            let y = (y4 + (m - y4) * p.shallow.next()) * p.post.next();
            *l = out(y.0[0]);
            *r = out(y.0[1]);
        }
        self.s = [s1, s2, s3, s4];
        self.s.iter_mut().for_each(Pair::flush);
    }
}

/// A diode ladder: its poles load each other, which rounds the knee, and the lopsided diodes in
/// the feedback add even harmonics. Resonance eats the body and squelches.
pub(super) struct Acid {
    s: [Pair; 4],
    dc: [DcBlocker; 2],
    memo: Memo,
    /// Into it and out of it.
    push: [Push; 2],
}

/// How far off centre the feedback diodes sit, and what that does to their rest position and
/// slope.
const LEAN: f64 = 0.35;

fn acid_sound(s: &Tuned, sr: f64) -> Sound {
    let (pre, post) = drive_gains(s.drive);
    // The loop turns by half a cycle at 1/√2 of the poles' frequency, with a gain of 1/17.
    let g = warp(s.cutoff, sr) * std::f64::consts::SQRT_2;
    let k = 18.6 * s.reso.powf(1.3);
    Sound { g, k, keep: 0.2 + 0.8 * s.morph, pre, post: post * (1.0 + 0.8 * s.reso * (1.0 - s.morph)), shallow: 0.0 }
}

impl Acid {
    pub fn new(sr: f64) -> Self {
        Self { s: [Pair::ZERO; 4], dc: [DcBlocker::new(5.0, sr); 2], memo: Memo { sr, last: None }, push: Default::default() }
    }

    pub fn reset(&mut self) {
        self.s = [Pair::ZERO; 4];
        self.dc.iter_mut().for_each(DcBlocker::reset);
        self.memo.last = None;
        self.push = self.push.map(|p| p.cleared());
    }

    pub fn average(&mut self, on: bool) {
        self.push = [Push::new(on); 2];
    }

    pub fn run(&mut self, settings: &Tuned, l: &mut [f32], r: &mut [f32]) {
        let mut p = self.memo.glide(settings, l.len(), acid_sound);
        let [mut s1, mut s2, mut s3, mut s4] = self.s;
        let rest = LEAN - 4.0 / 27.0 * LEAN.powi(3);
        let slope = 1.0 / (1.0 - 4.0 / 9.0 * LEAN * LEAN);
        let mut solved = [0.0; 6];
        for (i, (l, r)) in l.iter_mut().zip(r.iter_mut()).enumerate() {
            let g = p.g.next();
            let k = p.k.next();
            let x = self.push[0].take(Pair::new(*l, *r) * p.pre.next(), 1.0, 1.0);
            // Each pole leans on the next one, so they are solved together, from the last up.
            // Four divisions: every fourth sample is often enough for a cutoff to move.
            if i % 4 == 0 {
                let h = 0.5 * g;
                let d4 = 1.0 / (1.0 + g);
                let d3 = 1.0 / (1.0 + g - h * h * d4);
                let d2 = 1.0 / (1.0 + g - h * h * d3);
                let d1 = 1.0 / (1.0 + g - g * h * d2);
                solved = [g, h, d1, d2, d3, d4];
            }
            let [g, h, d1, d2, d3, d4] = solved;
            let e3 = s3 + s4 * (h * d4);
            let e2 = s2 + e3 * (h * d3);
            let e1 = s1 + e2 * (g * d2);
            // A share `c` of what enters, plus what the states hold.
            let c1 = g * d1;
            let c2 = c1 * h * d2;
            let c3 = c2 * h * d3;
            let direct = c3 * h * d4;
            let h1 = e1 * d1;
            let h2 = (h1 * h + e2) * d2;
            let h3 = (h2 * h + e3) * d3;
            let h4 = (h3 * h + s4) * d4;
            let kept = x * p.keep.next();
            let y4 = (h4 + (x + kept * k) * direct) * (1.0 / (1.0 + k * direct));
            let back = (round((y4 - kept) + LEAN, 1.0) - rest) * slope;
            let u = x - back * k;

            let y1 = u * c1 + h1;
            let y2 = u * c2 + h2;
            let y3 = u * c3 + h3;
            let y4 = u * direct + h4;
            s1 = y1 * 2.0 - s1;
            s2 = y2 * 2.0 - s2;
            s3 = y3 * 2.0 - s3;
            s4 = y4 * 2.0 - s4;

            let y = self.push[1].take(y4, 1.5, 1.0 / 1.5) * p.post.next();
            *l = self.dc[0].tick(out(y.0[0]));
            *r = self.dc[1].tick(out(y.0[1]));
        }
        self.s = [s1, s2, s3, s4];
        self.s.iter_mut().for_each(Pair::flush);
        self.dc.iter_mut().for_each(DcBlocker::flush);
    }
}

/// Two poles with a band-pass feedback that runs through a folding distortion: polite at low
/// resonance, howling and tearing at high.
pub(super) struct Scream {
    s: [Pair; 2],
    dc: [DcBlocker; 2],
    memo: Memo,
    /// Into it and out of it.
    push: [Push; 2],
}

fn scream_sound(s: &Tuned, sr: f64) -> Sound {
    let (pre, post) = drive_gains(s.drive);
    // It starts to sing at 2; the rest is excess for the distortion to chew on.
    // Overdriven like that it sings flat, by a good semitone at the end: tuned up to match.
    let excess = ((s.reso - 0.606) / 0.394).max(0.0);
    let g = warp(s.cutoff * (0.098 * excess.powf(1.3)).exp2(), sr);
    Sound { g, k: 3.3 * s.reso, keep: s.morph, pre, post: post * (1.0 - 0.25 * s.reso), shallow: 0.0 }
}

/// Lopsided and folding back: past its top, more in gives less out, which breaks the howl up.
#[inline(always)]
fn tear(x: Pair) -> Pair {
    let y = x + x * x * 0.22;
    y / (y * y * 0.35 + 1.0)
}

impl Scream {
    pub fn new(sr: f64) -> Self {
        Self { s: [Pair::ZERO; 2], dc: [DcBlocker::new(5.0, sr); 2], memo: Memo { sr, last: None }, push: Default::default() }
    }

    pub fn reset(&mut self) {
        self.s = [Pair::ZERO; 2];
        self.dc.iter_mut().for_each(DcBlocker::reset);
        self.memo.last = None;
        self.push = self.push.map(|p| p.cleared());
    }

    pub fn average(&mut self, on: bool) {
        self.push = [Push::new(on); 2];
    }

    pub fn run(&mut self, settings: &Tuned, l: &mut [f32], r: &mut [f32]) {
        let mut p = self.memo.glide(settings, l.len(), scream_sound);
        let [mut s1, mut s2] = self.s;
        for (l, r) in l.iter_mut().zip(r.iter_mut()) {
            let g = p.g.next();
            let k = p.k.next();
            let a = 1.0 / (1.0 + g);
            let big = g * a;
            let x = self.push[0].take(Pair::new(*l, *r) * p.pre.next(), 1.0, 1.0);
            // The band between the poles, solved for this very sample.
            let direct = big * (1.0 - big);
            let held = s1 * (a * (1.0 - big)) - s2 * a;
            let band = (held + x * direct) * (1.0 / (1.0 - k * direct).max(0.1));
            let u = x + tear(band) * k;
            let y1 = (u * g + s1) * a;
            s1 = y1 * 2.0 - s1;
            let y2 = (y1 * g + s2) * a;
            s2 = y2 * 2.0 - s2;
            let fat = p.keep.next();
            let y = self.push[1].take(y2 * (1.0 + 0.6 * fat), 1.8, 1.0 / 1.8) * p.post.next();
            *l = self.dc[0].tick(out(y.0[0]));
            *r = self.dc[1].tick(out(y.0[1]));
        }
        self.s = [s1, s2];
        self.s.iter_mut().for_each(Pair::flush);
        self.dc.iter_mut().for_each(DcBlocker::flush);
    }
}
