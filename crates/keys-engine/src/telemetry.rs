//! What the editor shows of a running engine.

use crate::voice::STEP;

pub const SCOPE: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Telemetry {
    /// The key struck last, while it sounds.
    pub key: Option<u8>,
    /// How far its tine or reed swings (mm), or how loud its string is.
    pub swing: f32,
    /// Blows since the start: another number is another blow.
    pub strikes: u64,
    /// Bit k of word k / 64: key k sounds; its finger is down.
    pub sounding: [u64; 2],
    pub held: [u64; 2],
    pub voices: u8,
    /// Gain of the tremolo, left and right.
    pub sway: [f32; 2],
    /// Peak of the output since about the last 10 ms, left and right.
    pub peak: [f32; 2],
    /// The last tenth of a second or so of the output.
    pub scope: [f32; SCOPE],
}

impl Default for Telemetry {
    fn default() -> Self {
        Self {
            key: None,
            swing: 0.0,
            strikes: 0,
            sounding: [0; 2],
            held: [0; 2],
            voices: 0,
            sway: [1.0; 2],
            peak: [0.0; 2],
            scope: [0.0; SCOPE],
        }
    }
}

/// Keeps a coarse picture of the output.
pub(crate) struct Scope {
    ring: [f32; SCOPE],
    at: usize,
    every: usize,
    since: usize,
    furthest: f32,
}

impl Scope {
    pub fn new(rate: f64) -> Self {
        Self { ring: [0.0; SCOPE], at: 0, every: ((rate / 2560.0) as usize).max(1), since: 0, furthest: 0.0 }
    }
    pub fn clear(&mut self) {
        (self.ring, self.at, self.since, self.furthest) = ([0.0; SCOPE], 0, 0, 0.0);
    }
    /// Of each stretch, whatever went furthest.
    pub fn write(&mut self, out: &[[f32; STEP]; 2]) {
        for (l, r) in out[0].iter().zip(&out[1]) {
            let x = 0.5 * (l + r);
            if x.abs() > self.furthest.abs() {
                self.furthest = x;
            }
            self.since += 1;
            if self.since == self.every {
                self.ring[self.at] = self.furthest;
                self.at = (self.at + 1) % SCOPE;
                (self.since, self.furthest) = (0, 0.0);
            }
        }
    }
    /// Oldest first.
    pub fn copy(&self, to: &mut [f32; SCOPE]) {
        let (new, old) = self.ring.split_at(self.at);
        to[..old.len()].copy_from_slice(old);
        to[old.len()..].copy_from_slice(new);
    }
}
