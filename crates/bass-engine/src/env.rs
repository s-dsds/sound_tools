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
