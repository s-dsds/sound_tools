//! The shape of a duck: down in a smooth step, held, and back along a bent line.
//!
//! What moves here is how far a band is *closed*: 0 lets everything through, 1 is all the way down at the
//! band's depth.

use std::f64::consts::TAU;

/// Part of the way back, at either end, on which it gathers speed and loses it again. A corner in the gain is
/// heard on a held bass note; this rounds it off.
const EASE: f64 = 0.12;

/// The way down, 0 to 1 in place and value: the integral of a raised cosine. It has no corners in its slope
/// either, and is almost there early: 40 dB down after 88 % of its time.
#[inline]
pub fn fall(u: f64) -> f64 {
    let u = u.clamp(0.0, 1.0);
    u - (TAU * u).sin() / TAU
}

/// The way back for a bend from -1 to 1. Half way through it is where `t` to the power of 4^bend would be, but
/// it leaves the bottom at a finite speed: with the power alone, a bend under zero begins with a step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Back {
    k: f64,
    whole: f64,
}

impl Back {
    pub fn new(bend: f64) -> Self {
        let power = (2.0 * bend.clamp(-1.0, 1.0)).exp2();
        let k = -2.0 * (power.exp2() - 1.0).ln();
        Self { k, whole: 1.0 - (-k).exp() }
    }

    /// 0 at the bottom, 1 when all is as before.
    #[inline]
    pub fn at(&self, u: f64) -> f64 {
        let u = eased(u.clamp(0.0, 1.0));
        if self.k.abs() < 1e-6 {
            u
        } else {
            (1.0 - (-self.k * u).exp()) / self.whole
        }
    }
}

/// Time that starts and stops gently.
#[inline]
fn eased(u: f64) -> f64 {
    let speed = 1.0 / (1.0 - EASE);
    if u < EASE {
        speed * u * u / (2.0 * EASE)
    } else if u > 1.0 - EASE {
        1.0 - speed * (1.0 - u) * (1.0 - u) / (2.0 * EASE)
    } else {
        speed * (u - 0.5 * EASE)
    }
}

/// How closed a band is `t` after the fall began, for drawing. All lengths in the same unit.
pub fn closed_at(t: f64, fall_time: f64, stay: f64, back_time: f64, bend: f64) -> f64 {
    let down = t - fall_time;
    if down < 0.0 {
        fall(t / fall_time)
    } else if down <= stay {
        1.0
    } else {
        1.0 - Back::new(bend).at((down - stay) / back_time)
    }
}

/// How far each phase moves in one frame, as a part of its length. Infinite for one without a length.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Speeds {
    pub fall: f64,
    pub stay: f64,
    pub back: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    Open,
    Fall,
    Stay,
    Back,
}

/// One band going through its ducks.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Runner {
    phase: Phase,
    /// 0 to 1 through the phase.
    at: f64,
    /// Where the fall began, and how far it goes.
    from: f64,
    to: f64,
    back: Back,
    closed: f64,
}

impl Runner {
    pub fn new() -> Self {
        Self { phase: Phase::Open, at: 0.0, from: 0.0, to: 0.0, back: Back::new(0.0), closed: 0.0 }
    }

    /// A duck begins with the next frame, from wherever the last one is; it never opens a band.
    pub fn start(&mut self, to: f64) {
        (self.phase, self.at, self.from, self.to) = (Phase::Fall, 0.0, self.closed, to.max(self.closed));
    }

    #[inline]
    pub fn is_open(&self) -> bool {
        self.phase == Phase::Open
    }

    /// The next frame: how closed the band is there.
    #[inline]
    pub fn step(&mut self, speeds: &Speeds, bend: f64) -> f64 {
        match self.phase {
            Phase::Open => {}
            Phase::Fall => {
                self.at += speeds.fall;
                if self.at >= 1.0 - 1e-9 {
                    (self.phase, self.at, self.closed) = (Phase::Stay, 0.0, self.to);
                    if speeds.stay == f64::INFINITY {
                        (self.phase, self.back) = (Phase::Back, Back::new(bend));
                    }
                } else {
                    self.closed = self.from + (self.to - self.from) * fall(self.at);
                }
            }
            Phase::Stay => {
                self.at += speeds.stay;
                if self.at >= 1.0 - 1e-9 {
                    (self.phase, self.at, self.back) = (Phase::Back, 0.0, Back::new(bend));
                }
            }
            Phase::Back => {
                self.at += speeds.back;
                if self.at >= 1.0 - 1e-9 {
                    (self.phase, self.closed) = (Phase::Open, 0.0);
                } else {
                    self.closed = self.to * (1.0 - self.back.at(self.at));
                }
            }
        }
        self.closed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_way_down_is_almost_there_after_nine_tenths() {
        assert_eq!((fall(0.0), fall(0.5), fall(2.0)), (0.0, 0.5, 1.0));
        assert!(1.0 - fall(0.89) < 0.01, "{}", 1.0 - fall(0.89));
    }

    #[test]
    fn a_bend_says_where_the_middle_of_the_way_back_lies_and_no_bend_starts_with_a_step() {
        for bend in [-1.0, -0.5, 0.0, 0.3, 1.0] {
            let back = Back::new(bend);
            assert!((back.at(0.5) - 0.5f64.powf(4f64.powf(bend))).abs() < 1e-9, "{bend}: {}", back.at(0.5));
            assert!(back.at(0.0) == 0.0 && (back.at(1.0) - 1.0).abs() < 1e-12);
            let mut last = 0.0;
            for i in 1..=1000 {
                let now = back.at(f64::from(i) / 1000.0);
                assert!(now >= last && now - last < 0.005, "{bend} at {i}: {}", now - last);
                last = now;
            }
            assert!(back.at(0.001) < 0.0001, "it leaves the bottom gently");
        }
    }

    #[test]
    fn a_runner_draws_the_curve_that_is_shown_and_starts_again_from_where_it_is() {
        let speeds = Speeds { fall: 1.0 / 100.0, stay: 1.0 / 50.0, back: 1.0 / 1000.0 };
        let mut r = Runner::new();
        assert_eq!(r.step(&speeds, 0.3), 0.0);
        r.start(1.0);
        for i in 1..=1150 {
            let (now, drawn) = (r.step(&speeds, 0.3), closed_at(f64::from(i), 100.0, 50.0, 1000.0, 0.3));
            assert!((now - drawn).abs() < 1e-9, "{i}: {now} {drawn}");
        }
        assert!(r.is_open() && r.step(&speeds, 0.3) == 0.0);

        r.start(1.0);
        let mut last = (0..600).map(|_| r.step(&speeds, 0.0)).last().unwrap();
        assert!(last > 0.4 && last < 0.7);
        r.start(1.0);
        for _ in 0..100 {
            let now = r.step(&speeds, 0.0);
            assert!(now >= last && now - last < 0.03);
            last = now;
        }
        assert_eq!(last, 1.0);
        // A softer hit does not open what is closed.
        r.start(0.3);
        assert_eq!(r.step(&speeds, 0.0), 1.0);
    }
}
