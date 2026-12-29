//! The ringing part of every played drum: a few hundred modes with their masses taken as one, so that
//! a mode's state is its speed (`re`) and its frequency times its displacement (`im`), both in the
//! square root of joules. Unlike the bank of the synthetic models it can be asked where it is
//! at the point that is struck, sample by sample, which is what a stick that bounces needs to know.

use super::lanes::V;
pub use super::lanes::{Lanes, LANES};
use crate::dsp::BLOCK;
use std::f64::consts::PI;
use std::ops::Range;

/// Most modes: 400.
pub const GROUPS: usize = 50;
/// Highest mode, Hz, at any sample rate.
const TOP_HZ: f64 = 19_000.0;

/// How one mode rings, what sets it off and who hears it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Mode {
    pub hz: f64,
    /// How fast it dies: the amplitude falls by e in 1 / `loss` seconds.
    pub loss: f64,
    /// Its shape where the stick lands, over the root of its mass: a force there times the length
    /// of a frame is the speed it gains, its own speed there is `at` times its state.
    pub at: f32,
    /// The same for a second input: the hoop, or one of eight places along the wires.
    pub tap: f32,
    /// What each microphone gets of its acceleration.
    pub near: f32,
    pub left: f32,
    pub right: f32,
}

#[derive(Clone, Copy, Default)]
pub struct Group {
    pub(super) re: V,
    pub(super) im: V,
    /// The turn and the loss of one frame.
    pub(super) cr: V,
    pub(super) ci: V,
    pub(super) at: V,
    /// `at` over the angular frequency: state to displacement.
    dip: V,
    /// One over the angular frequency.
    slow: V,
    pub(super) tap: V,
    pub(super) near: V,
    pub(super) left: V,
    pub(super) right: V,
    /// Of its own for a drum that stays, so that it wanders the same way whoever sleeps beside it.
    pub(super) dice: [u32; LANES],
    /// State to slope at the lane's place, and a kick there to speed: see [`super::stretch::Stretch`].
    pub(super) slope: V,
    pub(super) kick: V,
}

impl Group {
    fn gain(&self, l: usize) -> f32 {
        self.near.0[l].abs().max(self.left.0[l].abs()).max(self.right.0[l].abs())
    }

    fn power(&self, l: usize) -> f32 {
        self.re.0[l] * self.re.0[l] + self.im.0[l] * self.im.0[l]
    }

    /// The loudest it can get in any microphone.
    pub fn loud(&self) -> f32 {
        (0..LANES).map(|l| self.power(l).sqrt() * self.gain(l)).sum()
    }

    /// The sum of the squares of all that will be heard of it if it is left alone, with the loss factors `r` and `keep`
    /// on top of them.
    pub fn to_give(&self, r: &[f32], keep: f32) -> f32 {
        (0..LANES).zip(r).map(|(l, r)| 0.25 * self.power(l) * self.gain(l).powi(2) / (1.0 - r * keep).max(1e-7)).sum()
    }
}

/// What the three microphones get, frame by frame.
#[derive(Clone, Copy)]
pub struct Heard {
    pub near: [f32; BLOCK],
    pub left: [f32; BLOCK],
    pub right: [f32; BLOCK],
}

impl Heard {
    pub const SILENT: Self = Self { near: [0.0; BLOCK], left: [0.0; BLOCK], right: [0.0; BLOCK] };

    #[inline]
    pub fn add(&mut self, i: usize, x: [f32; 3]) {
        self.near[i] += x[0];
        self.left[i] += x[1];
        self.right[i] += x[2];
    }
}

pub struct Bank {
    pub(super) groups: Vec<Group>,
    /// Radians and loss factor per frame of each mode as it was added.
    pub(super) w: Vec<f32>,
    r: Vec<f32>,
    /// How far each mode strays from its pitch, radians per frame, and where it is now.
    stray: Vec<f32>,
    pub(super) astray: Vec<f32>,
    pub(super) dice: [u32; LANES],
    /// Which quarter of the groups wanders next.
    pub(super) quarter: usize,
    /// Which of the groups as they were added is where now: [`Bank::shed`] moves them.
    pub(super) order: [u8; GROUPS],
    len: usize,
    dt: f64,
}

/// Sine and cosine for 0 to pi, close enough for a mode's turn (1e-6), without a branch.
#[inline]
fn sin_cos(x: f32) -> (f32, f32) {
    let y = x - std::f32::consts::FRAC_PI_2;
    let q = y * y;
    let c = y * (1.0 + q * (-1.0 / 6.0 + q * (1.0 / 120.0 + q * (-1.0 / 5040.0 + q * (1.0 / 362_880.0 - q / 39_916_800.0)))));
    let s = 1.0 + q * (-0.5 + q * (1.0 / 24.0 + q * (-1.0 / 720.0 + q * (1.0 / 40_320.0 - q / 3_628_800.0))));
    (s, -c)
}

impl Bank {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            groups: vec![Group::default(); GROUPS],
            w: vec![0.0; GROUPS * LANES],
            r: vec![0.0; GROUPS * LANES],
            stray: vec![0.0; GROUPS * LANES],
            astray: vec![0.0; GROUPS * LANES],
            dice: [1; LANES],
            quarter: 0,
            order: std::array::from_fn(|j| j as u8),
            len: 0,
            dt: 1.0 / sample_rate,
        }
    }

    pub fn clear(&mut self) {
        // All of it, not what is in use: modes that died were moved past the end with what they were made of.
        self.groups.fill(Group::default());
        self.w.fill(0.0);
        self.r.fill(0.0);
        self.stray.fill(0.0);
        self.astray.fill(0.0);
        self.dice = std::array::from_fn(|l| crate::dsp::hash(l as u32 + 1));
        for (j, g) in self.groups.iter_mut().enumerate() {
            g.dice = std::array::from_fn(|l| crate::dsp::hash((8 * j + l) as u32 + 101));
        }
        self.quarter = 0;
        self.order = std::array::from_fn(|j| j as u8);
        self.len = 0;
    }

    /// Groups in use.
    pub fn used(&self) -> usize {
        self.len.div_ceil(LANES)
    }

    /// Modes there is still room for.
    pub fn room(&self) -> usize {
        GROUPS * LANES - self.len
    }

    /// Goes on in a fresh group, so that what is added next can be run on its own; its number.
    pub fn cut(&mut self) -> usize {
        self.len = self.used() * LANES;
        self.len / LANES
    }

    /// Adds a mode and says where it is; none if it is beyond hearing or the bank is full.
    pub fn add(&mut self, m: &Mode) -> Option<usize> {
        if self.len >= GROUPS * LANES || !(m.hz > 1.0 && m.hz < TOP_HZ.min(0.45 / self.dt)) {
            return None;
        }
        let k = self.len;
        let turn = 2.0 * PI * m.hz;
        let r = (-m.loss.max(0.0) * self.dt).exp() as f32;
        let w = (turn * self.dt) as f32;
        let (s, c) = sin_cos(w);
        self.w[k] = w;
        self.r[k] = r;
        let g = &mut self.groups[k / LANES];
        let l = k % LANES;
        (g.re.0[l], g.im.0[l]) = (0.0, 0.0);
        (g.cr.0[l], g.ci.0[l]) = (r * c, r * s);
        g.at.0[l] = m.at;
        g.dip.0[l] = m.at / turn as f32;
        g.slow.0[l] = 1.0 / turn as f32;
        g.tap.0[l] = m.tap;
        (g.near.0[l], g.left.0[l], g.right.0[l]) = (m.near, m.left, m.right);
        self.len += 1;
        Some(k)
    }

    /// Lets mode `k` take part in [`super::stretch::Stretch`]: how steep the metal gets at its place per
    /// unit of its movement (over the root of the mass).
    pub fn bend(&mut self, k: usize, slope: f32) {
        let (g, l) = (&mut self.groups[k / LANES], k % LANES);
        g.slope.0[l] = slope * g.slow.0[l];
        g.kick.0[l] = slope * self.dt as f32;
    }

    /// Lets mode `k` stand for all those within `hz` around it: its pitch wanders among theirs.
    pub fn stand_for(&mut self, k: usize, hz: f32) {
        self.stray[k] = (2.0 * PI * f64::from(hz) * self.dt) as f32;
    }

    /// Lets them wander on, a quarter of them at a time; once per control block. A few neighbours beat with one another; one
    /// alone, steady, is a whistle.
    pub fn wander(&mut self, groups: Range<usize>) {
        self.wander_held(groups, 1.0);
    }

    /// The same while something takes all but `keep` of every mode's swing per frame.
    pub fn wander_held(&mut self, groups: Range<usize>, keep: f32) {
        self.wander_by(groups, keep, false);
    }

    /// The same with dice of each group's own.
    pub fn wander_own(&mut self, groups: Range<usize>, keep: f32) {
        self.wander_by(groups, keep, true);
    }

    fn wander_by(&mut self, groups: Range<usize>, keep: f32, own: bool) {
        // New ground within some hundredths of a second.
        let old = (-4.0 * BLOCK as f64 * self.dt / 0.01).exp() as f32;
        let new = (1.0 - old * old).sqrt() * 1.7 / 2_147_483_648.0;
        self.quarter = (self.quarter + 1) % 4;
        for j in groups.filter(|j| if own { self.order[*j] as usize % 4 == self.quarter } else { j % 4 == self.quarter }) {
            let at = j * LANES;
            let (w, r) = (&self.w[at..at + LANES], &self.r[at..at + LANES]);
            let (stray, astray) = (&self.stray[at..at + LANES], &mut self.astray[at..at + LANES]);
            let g = &mut self.groups[j];
            let mut dice = if own { g.dice } else { self.dice };
            for l in 0..LANES {
                dice[l] = dice[l].wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                astray[l] = astray[l] * old + stray[l] * new * dice[l] as i32 as f32;
                let (s, c) = sin_cos((w[l] + astray[l]).clamp(0.0, 3.0));
                g.cr.0[l] = r[l] * keep * c;
                g.ci.0[l] = r[l] * keep * s;
            }
            if own { g.dice = dice } else { self.dice = dice }
        }
    }

    /// Takes the struck point off these groups: they are not what the stick lands on.
    pub fn deaf(&mut self, groups: Range<usize>) {
        for g in &mut self.groups[groups] {
            (g.at, g.dip) = (V::ZERO, V::ZERO);
        }
    }

    /// Multiplies everything the microphones get.
    pub fn scale_heard(&mut self, near: f32, far: f32) {
        let used = self.used();
        for g in &mut self.groups[..used] {
            for l in 0..LANES {
                g.near.0[l] *= near;
                g.left.0[l] *= far;
                g.right.0[l] *= far;
            }
        }
    }

    /// How far the struck point gives way within one frame, per newton of a force held for it.
    pub fn give(&self, groups: Range<usize>) -> f32 {
        let dt = self.dt as f32;
        self.groups[groups].iter().map(|g| (0..LANES).map(|l| g.at.0[l] * g.dip.0[l] * g.ci.0[l]).sum::<f32>()).sum::<f32>() * dt
    }

    /// What a push at the struck point sends to the three microphones on the spot, per unit of
    /// force: a mode moves with the push before it swings, and without this part a slow push
    /// would be heard as if it were a sound.
    pub fn at_once(&self, groups: Range<usize>) -> [f32; 3] {
        let mut out = [0.0; 3];
        for g in &self.groups[groups] {
            for l in 0..LANES {
                for (o, w) in out.iter_mut().zip([&g.near.0, &g.left.0, &g.right.0]) {
                    *o -= w[l] * g.dip.0[l];
                }
            }
        }
        out
    }

    /// The same for pushes through the second input, lane by lane.
    pub fn taps_at_once(&self, groups: Range<usize>) -> [Lanes; 3] {
        let mut out = [[0.0; LANES]; 3];
        for g in &self.groups[groups] {
            for l in 0..LANES {
                for (o, w) in out.iter_mut().zip([&g.near.0, &g.left.0, &g.right.0]) {
                    o[l] -= w[l] * g.tap.0[l] * g.slow.0[l];
                }
            }
        }
        out
    }

    /// The same for pushes at eight places.
    pub fn places_at_once(&self, groups: Range<usize>, weights: &[Lanes]) -> [Lanes; 3] {
        let mut out = [[0.0; LANES]; 3];
        for (g, w) in self.groups[groups].iter().zip(weights.chunks_exact(LANES)) {
            for l in 0..LANES {
                for (o, h) in out.iter_mut().zip([&g.near.0, &g.left.0, &g.right.0]) {
                    for p in 0..LANES {
                        o[p] -= h[l] * w[l][p] * g.slow.0[l];
                    }
                }
            }
        }
        out
    }

    /// Pitch, seconds to fall by 60 dB and weights of every mode, for looking at.
    #[cfg(test)]
    pub fn list(&self) -> Vec<(f32, f32, [f32; 5])> {
        (0..self.len)
            .filter(|&k| self.w[k] > 0.0)
            .map(|k| {
                let (g, l) = (&self.groups[k / LANES], k % LANES);
                let hz = self.w[k] / (2.0 * std::f32::consts::PI * self.dt as f32);
                (hz, -6.91 * self.dt as f32 / self.r[k].ln(), [g.at.0[l], g.tap.0[l], g.near.0[l], g.left.0[l], g.right.0[l]])
            })
            .collect()
    }

    /// Where the struck point will be a frame from now if nothing pushes it.
    #[inline]
    pub fn ahead(&self, groups: Range<usize>) -> f32 {
        let mut a = V::ZERO;
        for g in &self.groups[groups] {
            a = a + g.dip * (g.re * g.ci + g.im * g.cr);
        }
        a.sum()
    }

    /// One frame: `push` (force times the length of a frame) at the struck point, `taps` through
    /// the second input, lane by lane. Returns what the microphones get.
    #[inline]
    pub fn step(&mut self, groups: Range<usize>, push: f32, taps: &Lanes) -> [f32; 3] {
        let (push, taps) = (V::all(push), V(*taps));
        let (mut n, mut a, mut b) = (V::ZERO, V::ZERO, V::ZERO);
        for g in &mut self.groups[groups] {
            let v = g.re + g.at * push + g.tap * taps;
            let im = v * g.ci + g.im * g.cr;
            g.re = v * g.cr - g.im * g.ci;
            g.im = im;
            n = n + im * g.near;
            a = a + im * g.left;
            b = b + im * g.right;
        }
        [n.sum(), a.sum(), b.sum()]
    }

    /// Where the places of the second input will be a frame from now if nothing pushes them, each
    /// by the modes of its lane.
    #[inline]
    pub fn taps_ahead(&self, groups: Range<usize>) -> Lanes {
        let mut a = V::ZERO;
        for g in &self.groups[groups] {
            a = a + g.tap * g.slow * (g.re * g.ci + g.im * g.cr);
        }
        a.0
    }

    /// How far each of those places gives way within one frame, per newton.
    pub fn taps_give(&self, groups: Range<usize>) -> Lanes {
        let mut a = [0.0f32; LANES];
        for g in &self.groups[groups] {
            for l in 0..LANES {
                a[l] += g.tap.0[l] * g.tap.0[l] * g.slow.0[l] * g.ci.0[l];
            }
        }
        a.map(|v| v * self.dt as f32)
    }

    /// Many frames at once, for modes nobody needs to look at in between; adds to `heard`.
    pub fn run(&mut self, groups: Range<usize>, taps: Option<&[Lanes; BLOCK]>, from: usize, to: usize, heard: &mut Heard) {
        if from >= to {
            return;
        }
        let mut acc = [[V::ZERO; 3]; BLOCK];
        for g in &mut self.groups[groups] {
            let (mut re, mut im) = (g.re, g.im);
            let (cr, ci, near, left, right) = (g.cr, g.ci, g.near, g.left, g.right);
            for (i, a) in acc[from..to].iter_mut().enumerate() {
                if let Some(t) = taps {
                    re = re + g.tap * V(t[from + i]);
                }
                let r = re * cr - im * ci;
                im = re * ci + im * cr;
                re = r;
                a[0] = a[0] + im * near;
                a[1] = a[1] + im * left;
                a[2] = a[2] + im * right;
            }
            (g.re, g.im) = (re, im);
        }
        for i in from..to {
            heard.add(i, acc[i].map(V::sum));
        }
    }

    /// Displacements at eight places, given the shape of every mode of these groups there.
    #[inline]
    pub fn places(&self, groups: Range<usize>, weights: &[Lanes]) -> Lanes {
        let mut out = V::ZERO;
        for (g, w) in self.groups[groups].iter().zip(weights.chunks_exact(LANES)) {
            let x = (g.im * g.slow).0;
            for (x, w) in x.iter().zip(w) {
                out = out + V::all(*x) * V(*w);
            }
        }
        out.0
    }

    /// Pushes at eight places at once.
    #[inline]
    pub fn push_places(&mut self, groups: Range<usize>, weights: &[Lanes], forces: &Lanes) {
        let forces = V(*forces);
        for (g, w) in self.groups[groups].iter_mut().zip(weights.chunks_exact(LANES)) {
            for (re, w) in g.re.0.iter_mut().zip(w) {
                *re += (V(*w) * forces).sum();
            }
        }
    }

    /// From now on every mode of these groups turns `ratio` times as fast as it was made to, and
    /// loses `keep` of its amplitude per frame on top of its own loss.
    pub fn turn(&mut self, groups: Range<usize>, ratio: f32, keep: f32) {
        for j in groups {
            let g = &mut self.groups[j];
            let at = j * LANES;
            let (w, r) = (&self.w[at..at + LANES], &self.r[at..at + LANES]);
            for l in 0..LANES {
                let (s, c) = sin_cos((w[l] * ratio).min(3.0));
                g.cr.0[l] = r[l] * keep * c;
                g.ci.0[l] = r[l] * keep * s;
            }
        }
    }

    /// How much these groups are bent on average over a swing, in joules.
    pub fn strain(&self, groups: Range<usize>) -> f32 {
        let mut a = V::ZERO;
        for g in &self.groups[groups] {
            a = a + g.im * g.im + g.re * g.re;
        }
        0.25 * a.sum()
    }

    /// Leaves out of `groups` those for which `done` says so, given the loss factors of their modes: they change places
    /// with the last ones still sounding. Only for modes that nothing pushes any longer.
    pub fn shed(&mut self, groups: &mut Range<usize>, done: impl Fn(&Group, &[f32]) -> bool) {
        let last = groups.end == self.used();
        let mut j = groups.start;
        while j < groups.end {
            if !done(&self.groups[j], &self.r[j * LANES..(j + 1) * LANES]) {
                j += 1;
                continue;
            }
            groups.end -= 1;
            let end = groups.end;
            (self.groups[j].re, self.groups[j].im) = (V::ZERO, V::ZERO);
            self.groups.swap(j, end);
            self.order.swap(j, end);
            for l in 0..LANES {
                for x in [&mut self.w, &mut self.r, &mut self.stray, &mut self.astray] {
                    x.swap(j * LANES + l, end * LANES + l);
                }
            }
        }
        if last {
            self.len = groups.end * LANES;
        }
    }

    /// Has all groups of `whole` worked out again, after [`Bank::shed`]; those it took away start still.
    pub fn rouse(&mut self, whole: &Range<usize>) {
        self.len = self.len.max(whole.end * LANES);
    }

    /// The loudest any of these groups can get by a unit of push through the second input, lane by lane alike.
    pub fn taps_reach(&self, groups: Range<usize>) -> f32 {
        self.groups[groups].iter().map(|g| (0..LANES).map(|l| g.tap.0[l].abs() * g.gain(l)).sum::<f32>()).fold(0.0, f32::max)
    }

    /// The farthest each of the eight places can still swing out.
    pub fn taps_swing(&self, groups: Range<usize>) -> Lanes {
        let mut a = [0.0f32; LANES];
        for g in &self.groups[groups] {
            for l in 0..LANES {
                a[l] += (g.tap.0[l] * g.slow.0[l]).abs() * (g.re.0[l] * g.re.0[l] + g.im.0[l] * g.im.0[l]).sqrt();
            }
        }
        a
    }

    /// Like [`Bank::level`], from the movement alone: what is held bent, and still, is silent.
    pub fn moving(&mut self) -> f32 {
        let used = self.used();
        let mut total = 0.0f32;
        for g in &mut self.groups[..used] {
            for l in 0..LANES {
                if g.re.0[l] * g.re.0[l] + g.im.0[l] * g.im.0[l] < 1e-22 {
                    (g.re.0[l], g.im.0[l]) = (0.0, 0.0);
                }
                total += g.re.0[l] * g.re.0[l] * (g.near.0[l] * g.near.0[l]).max(g.left.0[l] * g.left.0[l]).max(g.right.0[l] * g.right.0[l]);
            }
        }
        if total.is_finite() { 4.2 * total.sqrt() } else { 0.0 }
    }

    /// About how loud the bank can still get. Modes that have died away are set to nothing, before
    /// they turn into numbers that are slow to work with.
    pub fn level(&mut self) -> f32 {
        let used = self.used();
        let mut total = 0.0f32;
        for g in &mut self.groups[..used] {
            for l in 0..LANES {
                let power = g.re.0[l] * g.re.0[l] + g.im.0[l] * g.im.0[l];
                if power < 1e-22 || !power.is_finite() {
                    g.re.0[l] = 0.0;
                    g.im.0[l] = 0.0;
                } else {
                    let gain = (g.near.0[l] * g.near.0[l]).max(g.left.0[l] * g.left.0[l]).max(g.right.0[l] * g.right.0[l]);
                    total += power * gain;
                }
            }
        }
        // Modes are in step only for an instant: three times the root of the summed squares.
        3.0 * total.sqrt()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(hz: f64, loss: f64) -> Bank {
        let mut b = Bank::new(48_000.0);
        b.add(&Mode { hz, loss, at: 1.0, near: 1.0, ..Mode::default() });
        b
    }

    #[test]
    fn a_struck_mode_turns_at_its_frequency_and_loses_what_it_should() {
        let mut b = one(1000.0, 10.0);
        let mut out = vec![b.step(0..1, 1.0, &[0.0; LANES])[0]];
        out.extend((1..9600).map(|_| b.step(0..1, 0.0, &[0.0; LANES])[0]));
        let crossings = out.windows(2).filter(|w| (w[0] <= 0.0) != (w[1] <= 0.0)).count();
        assert!((398..=401).contains(&crossings), "{crossings}");
        let peak = |a: usize| out[a..a + 480].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let fall = (peak(0) / peak(4800)).ln();
        assert!((fall - 1.0).abs() < 0.02, "fell by e^{fall}");
    }

    #[test]
    fn stepping_and_running_give_the_same_and_looking_ahead_is_right() {
        let (mut a, mut b) = (one(700.0, 5.0), one(700.0, 5.0));
        let mut heard = Heard::SILENT;
        let mut taps = [[0.0f32; LANES]; BLOCK];
        taps[3] = [0.5; LANES];
        for bank in [&mut a, &mut b] {
            bank.groups[0].tap = V::all(1.0);
        }
        b.run(0..1, Some(&taps), 0, BLOCK, &mut heard);
        for (i, t) in taps.iter().enumerate() {
            let mut moved = a.groups[0];
            moved.re.0[0] += t[0];
            let next = Bank { groups: vec![moved], len: 1, ..Bank::new(48_000.0) }.ahead(0..1);
            let got = a.step(0..1, 0.0, t)[0];
            assert!((got - heard.near[i]).abs() < 1e-6);
            assert!((next - got / (2.0 * std::f32::consts::PI * 700.0)).abs() < 1e-9);
        }
    }

    #[test]
    fn the_quick_sine_is_good_enough_over_half_a_turn() {
        for i in 0..=300 {
            let x = i as f32 * 0.01;
            let (s, c) = sin_cos(x);
            assert!((s - x.sin()).abs() < 2e-5 && (c - x.cos()).abs() < 2e-5, "{x}: {s} {c}");
        }
    }
}
