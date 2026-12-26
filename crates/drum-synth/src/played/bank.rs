//! The ringing part of every played drum: a few hundred modes with their masses taken as one, so that
//! a mode's state is its speed (`re`) and its frequency times its displacement (`im`), both in the
//! square root of joules. Unlike the bank of the synthetic models it can be asked where it is
//! at the point that is struck, sample by sample, which is what a stick that bounces needs to know.

use crate::dsp::BLOCK;
use std::f64::consts::PI;
use std::ops::Range;

/// Modes are worked on this many at a time.
pub const LANES: usize = 8;
pub type Lanes = [f32; LANES];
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
#[repr(C, align(32))]
struct Group {
    re: Lanes,
    im: Lanes,
    /// The turn and the loss of one frame.
    cr: Lanes,
    ci: Lanes,
    at: Lanes,
    /// `at` over the angular frequency: state to displacement.
    dip: Lanes,
    /// One over the angular frequency.
    slow: Lanes,
    tap: Lanes,
    near: Lanes,
    left: Lanes,
    right: Lanes,
    /// State to slope at the lane's place, and a kick there to speed: see [`Bank::step_bent`].
    slope: Lanes,
    kick: Lanes,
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
    groups: Vec<Group>,
    /// Radians and loss factor per frame of each mode as it was added.
    w: Vec<f32>,
    r: Vec<f32>,
    len: usize,
    dt: f64,
}

#[inline]
fn sum(a: &Lanes) -> f32 {
    (a[0] + a[4]) + (a[1] + a[5]) + ((a[2] + a[6]) + (a[3] + a[7]))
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
            len: 0,
            dt: 1.0 / sample_rate,
        }
    }

    pub fn clear(&mut self) {
        let used = self.used();
        self.groups[..used].fill(Group::default());
        self.w[..used * LANES].fill(0.0);
        self.r[..used * LANES].fill(0.0);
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
        (g.re[l], g.im[l]) = (0.0, 0.0);
        (g.cr[l], g.ci[l]) = (r * c, r * s);
        g.at[l] = m.at;
        g.dip[l] = m.at / turn as f32;
        g.slow[l] = 1.0 / turn as f32;
        g.tap[l] = m.tap;
        (g.near[l], g.left[l], g.right[l]) = (m.near, m.left, m.right);
        self.len += 1;
        Some(k)
    }

    /// Lets mode `k` take part in [`Bank::step_bent`]: how steep the metal gets at its place per
    /// unit of its movement (over the root of the mass).
    pub fn bend(&mut self, k: usize, slope: f32) {
        let (g, l) = (&mut self.groups[k / LANES], k % LANES);
        g.slope[l] = slope * g.slow[l];
        g.kick[l] = slope * self.dt as f32;
    }

    /// The hardest pull of [`Bank::step_bent`] that is still safe to work out frame by frame.
    pub fn most_pull(&self, groups: Range<usize>) -> f32 {
        let mut a = [1e-12f32; LANES];
        for g in &self.groups[groups] {
            for l in 0..LANES {
                a[l] += g.slope[l] * g.kick[l];
            }
        }
        0.2 / a.iter().fold(0.0f32, |m, v| m.max(*v))
    }

    /// Takes the struck point off these groups: they are not what the stick lands on.
    pub fn deaf(&mut self, groups: Range<usize>) {
        for g in &mut self.groups[groups] {
            (g.at, g.dip) = ([0.0; LANES], [0.0; LANES]);
        }
    }

    /// Multiplies everything the microphones get.
    pub fn scale_heard(&mut self, near: f32, far: f32) {
        let used = self.used();
        for g in &mut self.groups[..used] {
            for l in 0..LANES {
                g.near[l] *= near;
                g.left[l] *= far;
                g.right[l] *= far;
            }
        }
    }

    /// How far the struck point gives way within one frame, per newton of a force held for it.
    pub fn give(&self, groups: Range<usize>) -> f32 {
        let dt = self.dt as f32;
        self.groups[groups].iter().map(|g| (0..LANES).map(|l| g.at[l] * g.dip[l] * g.ci[l]).sum::<f32>()).sum::<f32>() * dt
    }

    /// What a push at the struck point sends to the three microphones on the spot, per unit of
    /// force: a mode moves with the push before it swings, and without this part a slow push
    /// would be heard as if it were a sound.
    pub fn at_once(&self, groups: Range<usize>) -> [f32; 3] {
        let mut out = [0.0; 3];
        for g in &self.groups[groups] {
            for l in 0..LANES {
                for (o, w) in out.iter_mut().zip([&g.near, &g.left, &g.right]) {
                    *o -= w[l] * g.dip[l];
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
                for (o, w) in out.iter_mut().zip([&g.near, &g.left, &g.right]) {
                    o[l] -= w[l] * g.tap[l] * g.slow[l];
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
                for (o, h) in out.iter_mut().zip([&g.near, &g.left, &g.right]) {
                    for p in 0..LANES {
                        o[p] -= h[l] * w[l][p] * g.slow[l];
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
                (hz, -6.91 * self.dt as f32 / self.r[k].ln(), [g.at[l], g.tap[l], g.near[l], g.left[l], g.right[l]])
            })
            .collect()
    }

    /// Where the struck point will be a frame from now if nothing pushes it.
    #[inline]
    pub fn ahead(&self, groups: Range<usize>) -> f32 {
        let mut a = [0.0f32; LANES];
        for g in &self.groups[groups] {
            for l in 0..LANES {
                a[l] += g.dip[l] * (g.re[l] * g.ci[l] + g.im[l] * g.cr[l]);
            }
        }
        sum(&a)
    }

    /// One frame: `push` (force times the length of a frame) at the struck point, `taps` through
    /// the second input, lane by lane. Returns what the microphones get.
    #[inline]
    pub fn step(&mut self, groups: Range<usize>, push: f32, taps: &Lanes) -> [f32; 3] {
        let (mut n, mut a, mut b) = ([0.0f32; LANES], [0.0f32; LANES], [0.0f32; LANES]);
        for g in &mut self.groups[groups] {
            for l in 0..LANES {
                let v = g.re[l] + g.at[l] * push + g.tap[l] * taps[l];
                let re = v * g.cr[l] - g.im[l] * g.ci[l];
                let im = v * g.ci[l] + g.im[l] * g.cr[l];
                g.re[l] = re;
                g.im[l] = im;
                n[l] += im * g.near[l];
                a[l] += im * g.left[l];
                b[l] += im * g.right[l];
            }
        }
        [sum(&n), sum(&a), sum(&b)]
    }

    /// One frame of metal that is bent so far that it gets stretched. `slopes` is how steep it is at
    /// eight places, each seen by one lane of modes; the stretch pulls every place back with the
    /// slope there times the square of all of them, so that no energy is made or lost, only
    /// handed on: from the slow modes a blow sets off to those three times as fast, and on.
    #[inline]
    pub fn step_bent(&mut self, groups: Range<usize>, push: f32, taps: &Lanes, slopes: &mut Lanes, stiff: f32, most: f32) -> [f32; 3] {
        let square: f32 = slopes.iter().map(|v| v * v).sum();
        let pull = -(stiff * square).min(most);
        let pulls = slopes.map(|v| v * pull);
        let (mut n, mut a, mut b, mut s) = ([0.0f32; LANES], [0.0f32; LANES], [0.0f32; LANES], [0.0f32; LANES]);
        for g in &mut self.groups[groups] {
            for l in 0..LANES {
                let v = g.re[l] + g.at[l] * push + g.tap[l] * taps[l] + g.kick[l] * pulls[l];
                let re = v * g.cr[l] - g.im[l] * g.ci[l];
                let im = v * g.ci[l] + g.im[l] * g.cr[l];
                g.re[l] = re;
                g.im[l] = im;
                n[l] += im * g.near[l];
                a[l] += im * g.left[l];
                b[l] += im * g.right[l];
                s[l] += im * g.slope[l];
            }
        }
        *slopes = s;
        [sum(&n), sum(&a), sum(&b)]
    }

    /// Where the places of the second input will be a frame from now if nothing pushes them, each
    /// by the modes of its lane.
    #[inline]
    pub fn taps_ahead(&self, groups: Range<usize>) -> Lanes {
        let mut a = [0.0f32; LANES];
        for g in &self.groups[groups] {
            for l in 0..LANES {
                a[l] += g.tap[l] * g.slow[l] * (g.re[l] * g.ci[l] + g.im[l] * g.cr[l]);
            }
        }
        a
    }

    /// How far each of those places gives way within one frame, per newton.
    pub fn taps_give(&self, groups: Range<usize>) -> Lanes {
        let mut a = [0.0f32; LANES];
        for g in &self.groups[groups] {
            for l in 0..LANES {
                a[l] += g.tap[l] * g.tap[l] * g.slow[l] * g.ci[l];
            }
        }
        a.map(|v| v * self.dt as f32)
    }

    /// Many frames at once, for modes nobody needs to look at in between; adds to `heard`.
    pub fn run(&mut self, groups: Range<usize>, taps: Option<&[Lanes; BLOCK]>, from: usize, to: usize, heard: &mut Heard) {
        if from >= to {
            return;
        }
        let mut acc = [[[0.0f32; LANES]; 3]; BLOCK];
        for g in &mut self.groups[groups] {
            let (mut re, mut im) = (g.re, g.im);
            for i in from..to {
                if let Some(t) = taps {
                    for l in 0..LANES {
                        re[l] += g.tap[l] * t[i][l];
                    }
                }
                let a = &mut acc[i];
                for l in 0..LANES {
                    let r = re[l] * g.cr[l] - im[l] * g.ci[l];
                    let m = re[l] * g.ci[l] + im[l] * g.cr[l];
                    re[l] = r;
                    im[l] = m;
                    a[0][l] += m * g.near[l];
                    a[1][l] += m * g.left[l];
                    a[2][l] += m * g.right[l];
                }
            }
            (g.re, g.im) = (re, im);
        }
        for i in from..to {
            heard.near[i] += sum(&acc[i][0]);
            heard.left[i] += sum(&acc[i][1]);
            heard.right[i] += sum(&acc[i][2]);
        }
    }

    /// Displacements at eight places, given the shape of every mode of these groups there.
    #[inline]
    pub fn places(&self, groups: Range<usize>, weights: &[Lanes]) -> Lanes {
        let mut out = [0.0f32; LANES];
        for (g, w) in self.groups[groups].iter().zip(weights.chunks_exact(LANES)) {
            for l in 0..LANES {
                let x = g.im[l] * g.slow[l];
                for p in 0..LANES {
                    out[p] += x * w[l][p];
                }
            }
        }
        out
    }

    /// Pushes at eight places at once.
    #[inline]
    pub fn push_places(&mut self, groups: Range<usize>, weights: &[Lanes], forces: &Lanes) {
        for (g, w) in self.groups[groups].iter_mut().zip(weights.chunks_exact(LANES)) {
            for l in 0..LANES {
                let mut f = [0.0f32; LANES];
                for p in 0..LANES {
                    f[p] = w[l][p] * forces[p];
                }
                g.re[l] += sum(&f);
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
                g.cr[l] = r[l] * keep * c;
                g.ci[l] = r[l] * keep * s;
            }
        }
    }

    /// How much these groups are bent on average over a swing, in joules.
    pub fn strain(&self, groups: Range<usize>) -> f32 {
        let mut a = [0.0f32; LANES];
        for g in &self.groups[groups] {
            for l in 0..LANES {
                a[l] += g.im[l] * g.im[l] + g.re[l] * g.re[l];
            }
        }
        0.25 * sum(&a)
    }

    /// Like [`Bank::level`], from the movement alone: what is held bent, and still, is silent.
    pub fn moving(&mut self) -> f32 {
        let used = self.used();
        let mut total = 0.0f32;
        for g in &mut self.groups[..used] {
            for l in 0..LANES {
                if g.re[l] * g.re[l] + g.im[l] * g.im[l] < 1e-22 {
                    (g.re[l], g.im[l]) = (0.0, 0.0);
                }
                total += g.re[l] * g.re[l] * (g.near[l] * g.near[l]).max(g.left[l] * g.left[l]).max(g.right[l] * g.right[l]);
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
                let power = g.re[l] * g.re[l] + g.im[l] * g.im[l];
                if power < 1e-22 || !power.is_finite() {
                    g.re[l] = 0.0;
                    g.im[l] = 0.0;
                } else {
                    let gain = (g.near[l] * g.near[l]).max(g.left[l] * g.left[l]).max(g.right[l] * g.right[l]);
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
            bank.groups[0].tap = [1.0; LANES];
        }
        b.run(0..1, Some(&taps), 0, BLOCK, &mut heard);
        for (i, t) in taps.iter().enumerate() {
            let mut moved = a.groups[0];
            moved.re[0] += t[0];
            let next = Bank { groups: vec![moved], w: vec![], r: vec![], len: 1, dt: a.dt }.ahead(0..1);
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
