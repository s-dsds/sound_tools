//! The wires under a snare drum. Every strand lies pressed against the lower head at a few places;
//! each place is a small mass that the strainer pulls up and that the head can only push away.
//! When the head swings harder than the pull, the wires are thrown off, come back when they come back,
//! and hit it: that is the buzz. It starts late, chatters in time with the head, and stops when the
//! head no longer swings hard enough, soft strokes included, without anybody drawing an envelope.

use super::bank::{Lanes, LANES};
use crate::dsp::Rng;

/// Rows of eight places.
const ROWS: usize = 5;

/// Places along the wires (as parts of the radius) at which the head is felt.
pub const ALONG: Lanes = [-0.8, 0.13, -0.34, 0.57, -0.11, 0.36, -0.59, 0.83];

#[derive(Clone, Copy, Default)]
struct Row {
    y: Lanes,
    v: Lanes,
    /// Newtons per metre of the touch, and what the touch swallows.
    spring: Lanes,
    drag: Lanes,
    /// Pull of the strainer in newtons.
    pull: Lanes,
    /// One over the mass.
    light: Lanes,
    /// The wire's own spring over its mass.
    own: Lanes,
}

pub struct Wires {
    rows: [Row; ROWS],
    used: usize,
    last: Lanes,
    dt: f32,
    /// The largest change of force on the head since the last look.
    busy: f32,
}

impl Wires {
    pub fn new(sample_rate: f64) -> Self {
        Self { rows: [Row::default(); ROWS], used: 0, last: [0.0; LANES], dt: (1.0 / sample_rate) as f32, busy: 0.0 }
    }

    /// Lays them on the head. `amount` is how many strands, `strainer` how firmly they are pulled,
    /// `pitch` how the drum is tuned against its usual pitch.
    pub fn start(&mut self, amount: f32, strainer: f32, pitch: f32, rng: &mut Rng) {
        self.used = if amount < 0.02 { 0 } else { ROWS };
        self.last = [0.0; LANES];
        self.busy = 0.0;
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
                let w = std::f32::consts::PI / touch;
                let own = 2.0 * std::f32::consts::PI * 57.0 * vary(rng, 0.6);
                row.light[l] = 1.0 / m;
                row.spring[l] = m * w * w;
                row.drag[l] = 2.0 * 0.022 * m * w;
                row.own[l] = own * own;
                row.pull[l] = m * pull * vary(rng, 0.9);
                row.y[l] = -row.pull[l] / row.spring[l];
                row.v[l] = 0.0;
            }
        }
    }

    pub fn on(&self) -> bool {
        self.used > 0
    }

    /// One frame. `head` is where the lower head is at the eight places (down is positive); what
    /// comes back is the force on it there beyond the one it is used to.
    #[inline]
    pub fn step(&mut self, head: &Lanes) -> Lanes {
        let dt = self.dt;
        let mut out = [0.0f32; LANES];
        let mut speed = [0.0f32; LANES];
        for l in 0..LANES {
            speed[l] = (head[l] - self.last[l]) / dt;
        }
        self.last = *head;
        for r in &mut self.rows[..self.used] {
            for l in 0..LANES {
                let deep = head[l] - r.y[l];
                let f = (r.spring[l] * deep + r.drag[l] * (speed[l] - r.v[l])).max(0.0);
                let f = if deep > 0.0 { f } else { 0.0 };
                let net = f - r.pull[l];
                r.v[l] += dt * (net * r.light[l] - r.own[l] * r.y[l] - 6.0 * r.v[l]);
                r.y[l] += dt * r.v[l];
                out[l] -= net;
            }
        }
        out
    }

    /// Notes how much is going on.
    pub fn watch(&mut self, forces: &[Lanes]) {
        for f in forces {
            for v in f {
                self.busy = self.busy.max(v.abs());
            }
        }
    }

    /// The most the force on the head has moved since the last look, in newtons.
    pub fn busy(&mut self) -> f32 {
        std::mem::take(&mut self.busy)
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
