//! A wire brush on a coated head: some sixty thin wires that do not land together, or that are
//! drawn over the grain of the coating and snap from bump to bump. Every touch is a tiny knock;
//! what is heard is the head they knock on, and the snares it wakes.

use super::bank::{Lanes, LANES};
use crate::dsp::Rng;

/// Wires in a brush.
const ENDS: f32 = 60.0;

#[derive(Clone, Copy)]
pub struct Brush {
    /// Seconds since the first wire touched, and how long the stroke takes.
    t: f32,
    length: f32,
    swept: bool,
    /// Newton seconds of one touch, and how fast the push of a touch dies away per frame.
    knock: f32,
    keep: f32,
    /// Two stages, so that a touch rises as well as falls.
    rise: Lanes,
    force: Lanes,
    dt: f32,
    rng: Rng,
}

impl Brush {
    /// The wires falling on the head within some milliseconds, `speed` metres per second fast.
    pub fn tapped(speed: f32, soft: f32, dt: f32, rng: &mut Rng) -> Self {
        // The faster, the more at once.
        Self::new(0.007 + 0.010 / (0.5 + speed), false, 6.0e-5 * speed, soft, dt, rng)
    }

    /// Drawn across for `length` seconds, `speed` metres per second at its fastest.
    pub fn drawn(speed: f32, length: f32, soft: f32, dt: f32, rng: &mut Rng) -> Self {
        Self::new(length, true, 4.0e-6 * speed, soft, dt, rng)
    }

    fn new(length: f32, swept: bool, knock: f32, soft: f32, dt: f32, rng: &mut Rng) -> Self {
        let keep = (-dt / (2.0e-5 + 6.0e-5 * soft)).exp();
        Self { t: 0.0, length, swept, knock, keep, rise: [0.0; LANES], force: [0.0; LANES], dt, rng: Rng::new(rng.next()) }
    }

    pub fn over(&self) -> bool {
        self.t > self.length + 0.002
    }

    /// The pushes of the next frame at the eight places.
    pub fn step(&mut self) -> Lanes {
        let x = (self.t / self.length).min(1.0);
        let inside = if x < 1.0 { 1.0 } else { 0.0 };
        self.t += self.dt;
        // How many wires touch in this frame at one place, on average, and how hard.
        let (many, hard) = if self.swept {
            // The hand speeds up and slows down again; each wire snaps every third of a millimetre.
            let hand = (x * std::f32::consts::PI).sin() * (1.0 - 0.35 * x) * inside;
            (ENDS / LANES as f32 * 1800.0 * hand * self.dt, hand)
        } else {
            // Most in the middle; each wire springs up and falls again once or twice.
            let share = 6.0 * x * (1.0 - x) / self.length * inside;
            (1.8 * ENDS / LANES as f32 * share * self.dt, 1.0 - 0.5 * x)
        };
        let gain = (1.0 - self.keep) * (1.0 - self.keep) / self.dt;
        let mut out = [0.0; LANES];
        for l in 0..LANES {
            // Few: whether one comes. Many: how far their sum is off, for the steady part is silent.
            let hit = if many < 0.3 {
                if self.rng.unit() < many { 0.4 + 1.2 * self.rng.unit() } else { 0.0 }
            } else {
                many.sqrt() * self.rng.noise() * 1.7
            };
            self.rise[l] = self.rise[l] * self.keep + hit * hard * self.knock;
            self.force[l] = self.force[l] * self.keep + self.rise[l];
            out[l] = self.force[l] * gain;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sum(mut b: Brush, rate: f32) -> (f32, f32) {
        let (mut all, mut square) = (0.0, 0.0);
        while !b.over() {
            for f in b.step() {
                all += f / rate;
                square += f * f / rate;
            }
        }
        (all, square)
    }

    #[test]
    fn a_tap_hands_over_the_same_at_any_sample_rate() {
        let at = |rate: f32| (0..40).map(|k| sum(Brush::tapped(3.0, 0.5, 1.0 / rate, &mut Rng::new(k)), rate).0).sum::<f32>() / 40.0;
        let (a, b) = (at(44_100.0), at(192_000.0));
        assert!((a / b - 1.0).abs() < 0.1, "{a} {b}");
    }

    #[test]
    fn a_faster_stroke_is_louder() {
        let at = |speed: f32| sum(Brush::drawn(speed, 0.3, 0.5, 1.0 / 48_000.0, &mut Rng::new(1)), 48_000.0).1;
        assert!(at(1.0) > 3.0 * at(0.4), "{} {}", at(1.0), at(0.4));
    }
}
