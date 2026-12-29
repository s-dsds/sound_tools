//! The strings of one key.
//!
//! A key has one, two or three strings that end on the same bridge. Each partial is worked out for a pair and
//! a single string (or one against one) that feel each other through it: together they lose their
//! sound to the board quickly, against each other they hardly move the bridge and ring on. A small mistuning turns
//! the one into the other, so a note falls fast at first and slowly later; a large one makes them beat.
//! That gives two modes for each partial, with their own pitch, loss and share of the blow. (After
//! Weinreich, "Coupled piano strings", 1977.)

use crate::hammer::Hammer;
use crate::keybed::{self, chance};
use crate::lanes::{Ring, LANES, V};
use crate::board;
use std::f64::consts::{PI, TAU};

/// Frames made at once.
pub const STEP: usize = 16;
pub const BLOCKS: usize = 10;
/// Most partials of a key.
pub const PARTIALS: usize = BLOCKS * LANES;
/// Nothing is made above this, Hz.
const TOP: f64 = 15_000.0;
/// What this part of the voice sends out is nothing any more: 120 dB under full scale.
const SILENT: f32 = 1e-6;
/// Salts for [`chance`].
const PULL: u32 = 100;
const LOSS: u32 = 300;
const SIDEWAYS: u32 = 500;
const FELT: u32 = 700;

/// How the strings are made and set up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Setup {
    pub key: u8,
    pub size: f64,
    /// Cents.
    pub detune: f64,
}

type C = (f64, f64);
fn mul(a: C, b: C) -> C {
    (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0)
}
fn add(a: C, b: C) -> C {
    (a.0 + b.0, a.1 + b.1)
}
fn less(a: C, b: C) -> C {
    (a.0 - b.0, a.1 - b.1)
}
fn times(a: C, by: f64) -> C {
    (a.0 * by, a.1 * by)
}
fn over(a: C, b: C) -> C {
    times(mul(a, (b.0, -b.1)), 1.0 / (b.0 * b.0 + b.1 * b.1).max(1e-30))
}
fn root(a: C) -> C {
    let r = a.0.hypot(a.1);
    let re = (0.5 * (r + a.0)).max(0.0).sqrt();
    (re, (0.5 * (r - a.0)).max(0.0).sqrt().copysign(a.1))
}

/// One of the two modes of a partial: loss and shift in 1/s, and its complex share of a blow.
#[derive(Clone, Copy, Debug, Default)]
pub struct Share {
    pub loss: f64,
    pub shift: f64,
    pub part: (f64, f64),
}

/// Two groups of `many` strings that are `apart` rad/s from each other, lose `alone` by themselves and
/// `bridge` in all to the bridge when they move together. The one that dies first comes first.
pub fn pair(many: [f64; 2], apart: f64, alone: f64, bridge: f64) -> [Share; 2] {
    let all = many[0] + many[1];
    if many[1] == 0.0 {
        return [Share { loss: alone + bridge, shift: 0.0, part: (1.0, 0.0) }, Share { loss: alone, shift: 0.0, part: (0.0, 0.0) }];
    }
    let g = bridge / all;
    let solve = |apart: f64| {
        // Symmetric in the roots of the numbers of strings.
        let w = [many[0].sqrt(), many[1].sqrt()];
        let p = (-g * many[0], apart * many[1] / all);
        let r = (-g * many[1], -apart * many[0] / all);
        let q = -g * w[0] * w[1];
        let half = times(less(p, r), 0.5);
        let s = root(add(mul(half, half), (q * q, 0.0)));
        (w, p, q, times(add(p, r), 0.5), s)
    };
    let mut at = solve(apart);
    // Where the two become one mode the shares grow without bound, against each other: stay a little off.
    if at.4.0.hypot(at.4.1) < 0.04 * bridge {
        at = solve(apart * 1.02 + 0.02 * bridge);
    }
    let (w, p, q, middle, s) = at;
    [-1.0, 1.0].map(|way| {
        let root = add(middle, times(s, way));
        let v = [(q, 0.0), less(root, p)];
        let with = add(times(v[0], w[0]), times(v[1], w[1]));
        let part = times(over(mul(with, with), add(mul(v[0], v[0]), mul(v[1], v[1]))), 1.0 / all);
        Share { loss: alone - root.0, shift: root.1, part }
    })
}

#[derive(Clone, Copy, Default)]
struct Block {
    /// The two modes of eight partials.
    rings: [Ring; 2],
    /// Where they would turn without loss.
    unit: [[V; 2]; 2],
    /// What a newton over a frame gives them.
    into: [[V; 2]; 2],
    /// Speed of the string where the hammer is, for theirs.
    at: V,
    left: V,
    right: V,
}

pub struct Strings {
    dt: f64,
    setup: Option<Setup>,
    blocks: [Block; BLOCKS],
    used: usize,
    /// Blocks that still sound, from the lowest.
    awake: usize,
    /// Of each partial's two modes: loss (1/s) and turn (rad/s); what the damper adds to the loss.
    loss: [[f32; 2]; PARTIALS],
    turn: [[f64; 2]; PARTIALS],
    share: [[(f64, f64); 2]; PARTIALS],
    felt: [f32; PARTIALS],
    /// Pitch, decay and damping the modes are set to.
    set: [f64; 3],
    hammer: Hammer,
    give: f64,
}

impl Strings {
    pub fn new(rate: f64) -> Self {
        Self {
            dt: 1.0 / rate,
            setup: None,
            blocks: [Block::default(); BLOCKS],
            used: 0,
            awake: 0,
            loss: [[0.0; 2]; PARTIALS],
            turn: [[0.0; 2]; PARTIALS],
            share: [[(0.0, 0.0); 2]; PARTIALS],
            felt: [0.0; PARTIALS],
            set: [0.0; 3],
            hammer: Hammer::default(),
            give: 0.0,
        }
    }

    /// Partials that are made for this key, and those still sounding.
    pub fn partials(&self) -> usize {
        self.used
    }
    pub fn awake(&self) -> usize {
        (self.awake * LANES).min(self.used)
    }

    /// Seconds of a frame.
    pub fn dt(&self) -> f64 {
        self.dt
    }

    pub fn is_silent(&self) -> bool {
        self.awake == 0 && !self.hammer.flying
    }

    /// Stops at once.
    pub fn clear(&mut self) {
        self.blocks.iter_mut().flat_map(|b| &mut b.rings).for_each(Ring::still);
        self.awake = 0;
        self.hammer.flying = false;
    }

    /// Strings these up. What rings goes on ringing if the key is the same.
    pub fn string(&mut self, setup: Setup, level: f64) {
        if self.setup == Some(setup) {
            return;
        }
        if self.setup.is_none_or(|s| s.key != setup.key) {
            self.clear();
        }
        self.setup = Some(setup);
        self.set = [0.0; 3];
        let (key, size, id) = (f64::from(setup.key), setup.size, u32::from(setup.key));
        let stiff = keybed::stiffness(key, size);
        // The key's pitch is that of its first partial.
        let base = keybed::hz(key, size) / (1.0 + stiff).sqrt();
        let first = 6.907_755 / keybed::ring(key, size);
        let many = match keybed::strings(key) {
            1 => [1.0, 0.0],
            2 => [1.0, 1.0],
            _ => [2.0, 1.0],
        };
        let apart = 2.0 * setup.detune * (1.0 + 0.4 * chance(id, PULL));
        let top = TOP.min(0.45 / self.dt);
        let under = 6.907_755 / keybed::damped(key);
        self.used = 0;
        for i in 0..PARTIALS {
            let n = (i + 1) as f64;
            let hz = n * base * (1.0 + stiff * n * n).sqrt();
            let lane = i % LANES;
            let block = &mut self.blocks[i / LANES];
            if hz > top {
                (block.left.0[lane], block.right.0[lane], block.at.0[lane]) = (0.0, 0.0, 0.0);
                (self.loss[i], self.turn[i], self.share[i], self.felt[i]) = ([1e3; 2], [0.0; 2], [(0.0, 0.0); 2], 0.0);
                continue;
            }
            self.used = i + 1;
            let salt = i as u32;
            // No two partials of a real one fall alike: the board takes one gladly and the next one not.
            let uneven = 2f64.powf(if i == 0 { 0.12 } else { 0.4 } * chance(id, LOSS + salt));
            let loss = first * keybed::sooner(n) * uneven;
            let differ = TAU * hz * ((apart * (1.0 + 0.3 * chance(id, PULL + 1 + salt)) / 1200.0).exp2() - 1.0);
            let mut shares = pair(many, differ, loss / 3.0, loss * 2.0 / 3.0);
            // A blow also sends the string a little along the board, which hardly takes that up.
            let sideways = 0.2 * (1.0 + 0.4 * chance(id, SIDEWAYS + salt));
            // With or against the rest; partial 1 always with it, or some keys would stick out and others be missing.
            let way = if i == 0 { 1.0 } else { chance(id, SIDEWAYS + 100 + salt) };
            shares[1].part.0 += sideways.copysign(way);
            for (j, s) in shares.iter().enumerate() {
                self.loss[i][j] = s.loss as f32;
                self.turn[i][j] = TAU * hz + s.shift;
                self.share[i][j] = s.part;
            }
            // The felt lies near the hammer: partials with a node there it hardly holds.
            let held = 0.5 + (n * PI * (0.14 + 0.01 * chance(id, FELT))).sin().powi(2);
            self.felt[i] = (under * (1.0 + 0.14 * (n - 1.0)) * held) as f32;
            // Every other partial pulls at the bridge the other way.
            let way = if i % 2 == 0 { level } else { -level };
            let [left, right] = board::heard(hz, key, size);
            (block.left.0[lane], block.right.0[lane]) = ((way * left) as f32, (way * right) as f32);
        }
    }

    /// Sends the hammer off to meet them at `place` of their length.
    pub fn strike(&mut self, hammer: Hammer, place: f64) {
        let Some(setup) = self.setup else { return };
        let key = f64::from(setup.key);
        let push = 2.0 / keybed::string_mass(key, setup.size) * self.dt;
        let wide = keybed::felt_width(key);
        self.give = 0.0;
        for i in 0..self.used {
            let n = (i + 1) as f64;
            // A felt as wide as half a wave does not push that wave.
            let x = 0.5 * PI * n * wide;
            let shape = (n * PI * place).sin() * if x > 1e-6 { (x.sin() / x).max(0.0) } else { 1.0 };
            let (block, lane) = (&mut self.blocks[i / LANES], i % LANES);
            block.at.0[lane] = shape as f32;
            for j in 0..2 {
                let (re, im) = self.share[i][j];
                block.into[j][0].0[lane] = (push * shape * re) as f32;
                block.into[j][1].0[lane] = (push * shape * im) as f32;
            }
            self.give += push * shape * shape;
        }
        self.hammer = hammer;
        self.awake = self.used.div_ceil(LANES);
    }

    /// Sets the modes for a pitch and decay (both factors) and a damper (0 off, 1 on).
    fn tune(&mut self, set: [f64; 3]) {
        let turned = self.set[0] != set[0];
        self.set = set;
        let dt = self.dt as f32;
        let slower = (1.0 / set[1]) as f32;
        let felt = set[2] as f32;
        for (b, block) in self.blocks[..self.used.div_ceil(LANES)].iter_mut().enumerate() {
            for j in 0..2 {
                let mut keep = V::ZERO;
                for l in 0..LANES {
                    let i = b * LANES + l;
                    if turned {
                        // Bent over the top it folds nowhere: it only stops where it is.
                        let (s, c) = (self.turn[i][j] * set[0] * self.dt).min(0.9 * PI).sin_cos();
                        (block.unit[j][0].0[l], block.unit[j][1].0[l]) = (c as f32, s as f32);
                    }
                    let x = ((self.loss[i][j] * slower + felt * self.felt[i]) * dt).min(1.0);
                    keep.0[l] = 1.0 - x * (1.0 - x * (0.5 - x * (1.0 / 6.0 - x / 24.0)));
                }
                let ring = &mut block.rings[j];
                (ring.cos, ring.sin) = (block.unit[j][0] * keep, block.unit[j][1] * keep);
            }
        }
    }

    /// Adds the next frames to both sides, and the force of the hammer to `blow`. `pitch` and `decay` are
    /// factors, `damper` is how far it is down.
    pub fn render(&mut self, left: &mut [f32; STEP], right: &mut [f32; STEP], blow: &mut [f32; STEP], [pitch, decay, damper]: [f64; 3]) {
        if self.is_silent() {
            return;
        }
        if self.set != [pitch, decay, damper] {
            self.tune([pitch, decay, damper]);
        }
        let mut from = 0;
        while self.hammer.flying && from < STEP {
            let (l, r, f) = self.frame();
            left[from] += l;
            right[from] += r;
            blow[from] += f;
            from += 1;
        }
        if from < STEP {
            let mut sum = [[V::ZERO; 2]; STEP];
            for block in &mut self.blocks[..self.awake] {
                let (mut a, mut b) = (block.rings[0], block.rings[1]);
                let (l, r) = (block.left, block.right);
                for s in &mut sum[from..] {
                    a.turn();
                    b.turn();
                    let both = a.re + b.re;
                    s[0] = s[0] + both * l;
                    s[1] = s[1] + both * r;
                }
                block.rings = [a, b];
            }
            for i in from..STEP {
                left[i] += sum[i][0].sum();
                right[i] += sum[i][1].sum();
            }
        }
        while !self.hammer.flying && self.awake > 0 {
            let top = &mut self.blocks[self.awake - 1];
            if top.rings.iter().any(|ring| ring.most(&top.left).max(ring.most(&top.right)) > SILENT * SILENT) {
                break;
            }
            top.rings.iter_mut().for_each(Ring::still);
            self.awake -= 1;
        }
    }

    /// One frame with the hammer on the strings or near them.
    fn frame(&mut self) -> (f32, f32, f32) {
        let mut speed = V::ZERO;
        for block in &mut self.blocks[..self.awake] {
            block.rings[0].turn();
            block.rings[1].turn();
            speed = speed + (block.rings[0].re + block.rings[1].re) * block.at;
        }
        let force = self.hammer.push(f64::from(speed.sum()), self.give, self.dt) as f32;
        let push = V::all(force);
        let mut out = [V::ZERO; 2];
        for block in &mut self.blocks[..self.awake] {
            for (ring, into) in block.rings.iter_mut().zip(&block.into) {
                ring.re = ring.re + into[0] * push;
                ring.im = ring.im + into[1] * push;
            }
            let both = block.rings[0].re + block.rings[1].re;
            out[0] = out[0] + both * block.left;
            out[1] = out[1] + both * block.right;
        }
        (out[0].sum(), out[1].sum(), force)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the bridge gets from both modes after `t` seconds.
    fn after(s: &[Share; 2], t: f64) -> f64 {
        let sum = s.iter().fold((0.0, 0.0), |sum, s| {
            let e = (-s.loss * t).exp();
            add(sum, mul(s.part, (e * (s.shift * t).cos(), e * (s.shift * t).sin())))
        });
        sum.0.hypot(sum.1)
    }

    #[test]
    fn strings_in_tune_move_as_one_and_slightly_apart_they_ring_on() {
        for many in [[1.0, 1.0], [2.0, 1.0]] {
            let one = pair(many, 0.0, 0.5, 1.0);
            assert!((one[0].loss - 1.5).abs() < 1e-9 && (one[1].loss - 0.5).abs() < 1e-9);
            assert!(one[1].part.0.hypot(one[1].part.1) < 1e-9, "nothing sets off the one against the other");
            let apart = pair(many, 0.6, 0.5, 1.0);
            assert!(apart[1].loss > 0.5 && apart[1].loss < 0.8 * apart[0].loss);
            assert!(after(&apart, 6.0) > 3.0 * after(&one, 6.0));
        }
    }

    #[test]
    fn a_blow_starts_with_all_of_it_however_they_are_tuned() {
        for apart in [0.0, 0.3, 0.9, 1.0, 1.05, 3.0, 40.0] {
            for many in [[1.0, 0.0], [1.0, 1.0], [2.0, 1.0]] {
                let s = pair(many, apart, 0.4, 1.0);
                assert!((after(&s, 0.0) - 1.0).abs() < 1e-6, "{apart} {many:?}: {s:?}");
                assert!(s.iter().all(|s| s.part.0.hypot(s.part.1) < 20.0 && s.loss > 0.39));
            }
        }
    }

    #[test]
    fn far_apart_they_beat() {
        let s = pair([2.0, 1.0], 40.0, 0.4, 1.0);
        let beat = TAU / 40.0;
        assert!(after(&s, 0.5 * beat) < 0.5 * after(&s, beat));
    }

    #[test]
    fn the_strings_answer_the_same_solver_as_the_formula() {
        // Two strings by small steps against the two modes.
        let (many, apart, alone, bridge) = ([2.0, 1.0], 1.7, 0.4, 1.2);
        let (g, dt) = (bridge / 3.0, 1e-5);
        let mut a = [(1.0f64, 0.0f64); 2];
        for _ in 0..100_000 {
            let force = times(add(times(a[0], many[0]), times(a[1], many[1])), g);
            for (a, off) in a.iter_mut().zip([apart / 3.0, -apart * 2.0 / 3.0]) {
                let change = less(mul((-alone, off), *a), force);
                *a = add(*a, times(change, dt));
            }
        }
        let bridge_force = times(add(times(a[0], 2.0), a[1]), 1.0 / 3.0);
        let want = after(&pair(many, apart, alone, bridge), 1.0);
        assert!((bridge_force.0.hypot(bridge_force.1) - want).abs() < 1e-4, "{bridge_force:?} {want}");
    }
}
