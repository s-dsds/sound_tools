//! What the engine reports to an editor: small enough to copy, whole or not at all.

use crate::params::{ENVS, LFOS};

/// Points of the scope.
pub const SCOPE: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Telemetry {
    /// Notes sounding, chord notes counted one by one.
    pub voices: u8,
    /// Keys whose notes sound: bit `key % 64` of word `key / 64`.
    pub keys: [u64; 2],
    /// Of the latest note: milliseconds since it began.
    pub ms: Option<f32>,
    /// Of the latest note: where each envelope is, in milliseconds since its key went down, or up.
    pub envs: [(f32, bool); ENVS],
    /// Of the latest note: how far each LFO is into its turn, 0..1.
    pub lfos: [f32; LFOS],
    /// Of the latest note, in Hz, with everything that moves it.
    pub cutoff: f32,
    /// Highest output since the last report.
    pub peak: [f32; 2],
    /// The latest output, both sides together, beginning where it rises through nothing.
    pub scope: [f32; SCOPE],
}

impl Default for Telemetry {
    fn default() -> Self {
        Self {
            voices: 0,
            keys: [0; 2],
            ms: None,
            envs: [(0.0, false); ENVS],
            lfos: [0.0; LFOS],
            cutoff: 0.0,
            peak: [0.0; 2],
            scope: [0.0; SCOPE],
        }
    }
}

impl Telemetry {
    pub fn key_sounds(&self, key: u8) -> bool {
        self.keys.get(usize::from(key / 64)).is_some_and(|word| word >> (key % 64) & 1 == 1)
    }
}

/// The last moments of the output.
pub(crate) struct Tape {
    past: [f32; Self::LEN],
    at: usize,
}

impl Tape {
    const LEN: usize = 4096;
    /// Frames per point of the scope.
    const EVERY: usize = 4;

    pub fn new() -> Self {
        Self { past: [0.0; Self::LEN], at: 0 }
    }

    pub fn write(&mut self, left: &[f32], right: &[f32]) {
        for (l, r) in left.iter().zip(right) {
            self.past[self.at] = 0.5 * (l + r);
            self.at = (self.at + 1) % Self::LEN;
        }
    }

    pub fn clear(&mut self) {
        self.past = [0.0; Self::LEN];
    }

    pub fn scope(&self) -> [f32; SCOPE] {
        let get = |i: usize| self.past[(self.at + i) % Self::LEN];
        let room = Self::LEN - SCOPE * Self::EVERY;
        // The steepest way up, so that a rich wave stands still too.
        let mut best = (0.0, room);
        for i in 1..room {
            let (a, b) = (get(i - 1), get(i));
            if a < 0.0 && b >= 0.0 && b - a > best.0 {
                best = (b - a, i);
            }
        }
        std::array::from_fn(|i| get(best.1 + i * Self::EVERY))
    }
}
