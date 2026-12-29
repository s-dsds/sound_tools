//! The wires under a snare drum. Every strand lies pressed against the lower head at a few places;
//! each place is a small mass that the strainer pulls up and that the head can only push away.
//! When the head swings harder than the pull, the wires are thrown off, come back when they come back,
//! and hit it: that is the buzz. It starts late, chatters in time with the head, and stops when the
//! head no longer swings hard enough, soft strokes included, without anybody drawing an envelope.

use super::lanes::{Lanes, LANES, V};
use crate::dsp::Rng;

/// Rows of eight places.
const ROWS: usize = 5;

/// Places along the wires (as parts of the radius) at which the head is felt.
pub const ALONG: Lanes = [-0.8, 0.13, -0.34, 0.57, -0.11, 0.36, -0.59, 0.83];

#[derive(Clone, Copy, Default)]
struct Row {
    y: V,
    v: V,
    /// Newtons per metre of the touch, and what the touch swallows.
    spring: V,
    drag: V,
    /// Pull of the strainer in newtons.
    pull: V,
    /// One over the mass.
    light: V,
    /// The wire's own spring over its mass.
    own: V,
    /// The push on the head while nothing moves.
    rest: V,
}

pub struct Wires {
    rows: [Row; ROWS],
    used: usize,
    last: Lanes,
    dt: f32,
    /// What they were laid on with.
    made: (f32, f32, f32),
}

impl Wires {
    pub fn new(sample_rate: f64) -> Self {
        Self { rows: [Row::default(); ROWS], used: 0, last: [0.0; LANES], dt: (1.0 / sample_rate) as f32, made: (0.0, 0.0, 0.0) }
    }

    /// Lays them on the head. `amount` is how many strands, `strainer` how firmly they are pulled,
    /// `pitch` how the drum is tuned against its usual pitch.
    pub fn start(&mut self, amount: f32, strainer: f32, pitch: f32, rng: &mut Rng) {
        self.used = if amount < 0.02 { 0 } else { ROWS };
        self.last = [0.0; LANES];
        self.made = (amount, strainer, pitch);
        // All strands together weigh some 7 g; fewer strands, less weight.
        let mass = 0.0079 * amount / (ROWS * LANES) as f32;
        // Metres per second squared with which a strand is pulled back.
        let pull = 42.0 * (16.0f32).powf(strainer) * pitch * pitch;
        for row in &mut self.rows[..self.used] {
            for l in 0..LANES {
                let vary = |rng: &mut Rng, by: f32| (rng.noise() * by).exp();
                let m = mass * vary(rng, 0.35);
                // How long a strand touches when it hits: a tenth of a millisecond or so.
                let touch = 1.15e-4 * vary(rng, 0.5);
                // No quicker than the frames can follow.
                let w = (std::f32::consts::PI / touch).min(1.05 / self.dt);
                let own = 2.0 * std::f32::consts::PI * 57.0 * vary(rng, 0.6);
                row.light.0[l] = 1.0 / m;
                row.spring.0[l] = m * w * w;
                row.drag.0[l] = 2.0 * 0.022 * m * w;
                row.own.0[l] = own * own;
                row.pull.0[l] = m * pull * vary(rng, 0.9);
                row.y.0[l] = -row.pull.0[l] / (row.spring.0[l] + own * own * m);
                row.rest.0[l] = -row.spring.0[l] * row.y.0[l];
                row.v.0[l] = 0.0;
            }
        }
    }

    pub fn on(&self) -> bool {
        self.used > 0
    }

    /// Whether these are the same wires, pulled up as firmly.
    pub fn same(&self, other: &Self) -> bool {
        self.made == other.made
    }

    /// Lays them on a head that is somewhere else than at rest.
    pub fn follow(&mut self, head: &Lanes) {
        self.last = *head;
        for row in &mut self.rows[..self.used] {
            row.y = row.y + V(*head);
        }
    }

    /// One frame. `head` is where the lower head is at the eight places (down is positive); what
    /// comes back is the force on it there beyond the one it is used to.
    #[inline]
    pub fn step(&mut self, head: &Lanes) -> Lanes {
        let dt = V::all(self.dt);
        let place = V(*head);
        let speed = (place - V(self.last)) * V::all(1.0 / self.dt);
        self.last = *head;
        let (many, air) = (V::all(1.0e9), V::all(6.0));
        let mut out = V::ZERO;
        for r in &mut self.rows[..self.used] {
            let deep = place - r.y;
            // Nothing where they do not touch, and never a pull.
            let push = (r.spring * deep + r.drag * (speed - r.v)).min(deep * many).max(V::ZERO);
            r.v = r.v + dt * ((push - r.pull) * r.light - r.own * r.y - air * r.v);
            r.y = r.y + dt * r.v;
            out = out - (push - r.rest);
        }
        out.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A head that swings at 200 Hz with this many metres either way for 0.2 s; the forces at one
    /// place.
    fn swing(amplitude: f32) -> Vec<f32> {
        let mut w = Wires::new(48_000.0);
        w.start(1.0, 0.5, 1.0, &mut Rng::new(1));
        (0..9600)
            .map(|i| {
                let t = i as f32 / 48_000.0;
                let x = amplitude * (2.0 * std::f32::consts::PI * 200.0 * t).sin() * (t * 100.0).min(1.0);
                w.step(&[x; LANES])[2]
            })
            .collect()
    }

    #[test]
    fn a_still_head_leaves_the_wires_still() {
        let f = swing(0.0);
        assert!(f.iter().all(|v| v.abs() < 1e-3), "{:?}", f.iter().fold(0.0f32, |m, v| m.max(v.abs())));
    }

    #[test]
    fn a_small_swing_carries_them_and_a_large_one_throws_them_off_to_come_back_in_blows() {
        let small = swing(2.0e-6);
        let large = swing(3.0e-4);
        let sharp = |f: &[f32]| {
            let top = f.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            top / (f.iter().map(|v| v * v).sum::<f32>() / f.len() as f32).sqrt()
        };
        assert!(sharp(&small[2400..]) < 3.0, "carried: {}", sharp(&small[2400..]));
        assert!(sharp(&large[2400..]) > 4.0, "thrown: {}", sharp(&large[2400..]));
    }
}
