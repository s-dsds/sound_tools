//! All the strings nobody struck. Whatever sounds shakes the bridge, and every string without a damper on it
//! answers where it has a partial of its own. With the pedal down those are all of them; without it only
//! the short ones at the top, which have no dampers.
//!
//! Two modes for every semitone stand for them, a few cents off as the partials of stiff strings are.

use crate::keybed::{self, chance, UNDAMPED};
use crate::lanes::{Ring, LANES, V};
use crate::strings::STEP;
use std::f64::consts::TAU;

const GROUPS: usize = 23;
const MODES: usize = GROUPS * LANES;
const FIRST: usize = 21;

#[derive(Clone, Copy, Default)]
struct Group {
    ring: Ring,
    unit: [V; 2],
    /// What stays of a frame without dampers, and with.
    open: V,
    shut: V,
    /// How much comes in without the pedal, and how much more with it.
    always: V,
    pedal: V,
    left: V,
    right: V,
}

pub struct Halo {
    groups: [Group; GROUPS],
    set: f32,
    awake: bool,
}

/// Pitch of a mode, and the key it belongs to.
fn pitch(i: usize) -> (f64, f64) {
    let key = (FIRST + i / 2) as f64;
    let off = 2.5 * (if i % 2 == 0 { -1.0 } else { 1.0 }) + 1.5 * chance(i as u32, 90);
    (keybed::hz(key, 0.5) * (off / 1200.0).exp2(), key)
}

impl Halo {
    pub fn new(rate: f64) -> Self {
        let mut groups = [Group::default(); GROUPS];
        for i in 0..MODES {
            let (g, l, id) = (&mut groups[i / LANES], i % LANES, i as u32);
            let (hz, key) = pitch(i);
            let free = key >= f64::from(UNDAMPED);
            // The aftersound rings longest, but these also stand for the partials of lower strings.
            let t60 = (1.3 * keybed::ring(key, 0.5)).max(1.2);
            let keep = |t60: f64| (-6.907_755 / (t60 * rate)).exp() as f32;
            let (s, c) = (TAU * hz.min(0.45 * rate) / rate).sin_cos();
            (g.unit[0].0[l], g.unit[1].0[l]) = (c as f32, s as f32);
            g.open.0[l] = keep(t60);
            g.shut.0[l] = if free { keep(0.5 * t60) } else { keep(1.3 * keybed::damped(key)) };
            // A partial meets one of these for as long as it lasts: what it leaves goes with its length, not with
            // how sharply this one rings.
            let into = 9.0 / rate * (1.0 + 0.5 * chance(id, 91)) * if hz < 0.45 * rate { 1.0 } else { 0.0 };
            g.always.0[l] = if free { 0.3 * into as f32 } else { 0.0 };
            g.pedal.0[l] = into as f32 - g.always.0[l];
            let loud = 1.0 / (1.0 + (hz / 2500.0).powi(2));
            for (side, salt) in [(&mut g.left, 92), (&mut g.right, 93)] {
                side.0[l] = (loud * (0.4 * chance(id, 94) + chance(id, salt))) as f32;
            }
        }
        Self { groups, set: -1.0, awake: false }
    }

    pub fn clear(&mut self) {
        self.groups.iter_mut().for_each(|g| g.ring.still());
        self.awake = false;
    }

    pub fn is_silent(&self) -> bool {
        !self.awake
    }

    /// Adds what they answer to `pull`. `open` is how far the dampers are up, `loud` how much of it is heard.
    pub fn render(&mut self, pull: &[f32; STEP], open: f32, loud: f32, left: &mut [f32; STEP], right: &mut [f32; STEP]) {
        let pulled = pull.iter().any(|x| x.abs() > 1e-9);
        if !pulled && !self.awake {
            return;
        }
        if self.set != open {
            self.set = open;
            for g in &mut self.groups {
                let keep = g.shut + V::all(open) * (g.open - g.shut);
                (g.ring.cos, g.ring.sin) = (g.unit[0] * keep, g.unit[1] * keep);
            }
        }
        let mut sum = [[V::ZERO; 2]; STEP];
        let mut most = 0.0f32;
        for g in &mut self.groups {
            let mut ring = g.ring;
            let into = g.always + V::all(open) * g.pedal;
            for (s, x) in sum.iter_mut().zip(pull) {
                ring.re = ring.re + into * V::all(*x);
                ring.turn();
                s[0] = s[0] + ring.re * g.left;
                s[1] = s[1] + ring.re * g.right;
            }
            g.ring = ring;
            most = most.max(ring.most(&V::all(1.0)));
        }
        for (i, s) in sum.iter().enumerate() {
            left[i] += loud * s[0].sum();
            right[i] += loud * s[1].sum();
        }
        self.awake = pulled || most > 1e-14;
        if !self.awake {
            self.clear();
        }
    }
}
