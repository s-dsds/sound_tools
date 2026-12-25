//! The envelopes.

use crate::curve::bend;
use crate::params::env::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase { Delay, Attack, Hold, Decay, Sustain, Release, Done }

/// Delay, attack, hold, decay, sustain, release. The time of a stage may be moved while it runs:
/// what counts is how far along it is.
#[derive(Clone, Copy, Debug)]
pub struct Env {
    phase: Phase,
    /// 0..=1 through the phase.
    x: f32,
    level: f32,
    /// Level when the key was let go.
    from: f32,
}

impl Default for Env {
    fn default() -> Self {
        Self { phase: Phase::Done, x: 0.0, level: 0.0, from: 0.0 }
    }
}

impl Env {
    pub fn start(&mut self) {
        *self = Self { phase: Phase::Delay, ..Self::default() };
    }

    pub fn release(&mut self) {
        if self.phase != Phase::Done && self.phase != Phase::Release {
            self.from = self.level;
            self.x = 0.0;
            self.phase = if self.level > 0.0 { Phase::Release } else { Phase::Done };
        }
    }

    pub fn done(&self) -> bool {
        self.phase == Phase::Done
    }

    /// Goes on by `ms`; `p` are the envelope's values, in table order. Returns the level then.
    pub fn advance(&mut self, mut ms: f32, p: &[f32]) -> f32 {
        loop {
            let (time, next) = match self.phase {
                Phase::Delay => (p[DELAY], Phase::Attack),
                Phase::Attack => (p[ATTACK], Phase::Hold),
                Phase::Hold => (p[HOLD], Phase::Decay),
                Phase::Decay => (p[DECAY], Phase::Sustain),
                Phase::Release => (p[RELEASE], Phase::Done),
                Phase::Sustain | Phase::Done => break,
            };
            let left = (1.0 - self.x) * time;
            if ms < left {
                self.x += ms / time;
                break;
            }
            ms -= left;
            self.x = 0.0;
            self.phase = next;
        }
        let curve = p[CURVE];
        self.level = match self.phase {
            Phase::Delay | Phase::Done => 0.0,
            Phase::Attack => bend(self.x, curve),
            Phase::Hold => 1.0,
            Phase::Decay => 1.0 + (p[SUSTAIN] - 1.0) * bend(self.x, curve),
            Phase::Sustain => p[SUSTAIN],
            Phase::Release => self.from * (1.0 - bend(self.x, curve)),
        };
        self.level
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const P: [f32; COUNT] = [5.0, 10.0, 20.0, 40.0, 0.5, 30.0, 0.0];

    #[test]
    fn the_stages_take_their_times() {
        let mut e = Env::default();
        assert!(e.done());
        e.start();
        // To each corner in uneven steps.
        for (ms, level) in [(5.0, 0.0), (5.0, 0.5), (5.0, 1.0), (15.0, 1.0), (5.0, 1.0), (20.0, 0.75), (20.0, 0.5), (500.0, 0.5)] {
            let mut last = 0.0;
            for part in [0.3, 0.45, 0.25] {
                last = e.advance(ms * part, &P);
            }
            assert!((last - level).abs() < 1e-3, "{last} instead of {level}");
        }
        e.release();
        assert!((e.advance(15.0, &P) - 0.25).abs() < 1e-3);
        assert!(!e.done());
        assert_eq!(e.advance(15.1, &P), 0.0);
        assert!(e.done());
    }

    #[test]
    fn one_long_step_equals_many_short_ones() {
        let (mut a, mut b) = (Env::default(), Env::default());
        a.start();
        b.start();
        let long = a.advance(60.0, &P);
        let short = (0..600).map(|_| b.advance(0.1, &P)).last().unwrap();
        assert!((long - short).abs() < 1e-3);
    }

    #[test]
    fn letting_go_in_the_attack_falls_from_there() {
        let mut e = Env::default();
        e.start();
        assert!((e.advance(10.0, &P) - 0.5).abs() < 1e-3);
        e.release();
        assert!((e.advance(0.0, &P) - 0.5).abs() < 1e-3);
        // Before anything was heard there is nothing to let go of.
        e.start();
        e.advance(1.0, &P);
        e.release();
        assert!(e.done());
    }
}
